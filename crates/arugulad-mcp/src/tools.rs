//! The tools (M16): about twenty, shaped for agents rather than mirroring
//! every endpoint; the ones that do several jobs (list, show, draft) take a
//! `kind`, and history's `kind` takes `output` for what panes printed, so a
//! client's list stays short (#349). Each answers with a JSON object that has a `summary`
//! sentence in it (the text block is the same JSON), or fails with a
//! sentence an agent can act on (`isError`), never a protocol error.
//!
//! Here: the table (`tools/list`) and the calls. What the operations and
//! the feature crates share of a call (`Call`, a tool's row, `done`) is the
//! base's `mcp::tools`: a call here is a [`ToolCall`] on one.

use std::{ops::Deref, sync::Arc, time::Duration};

use futures_util::future::BoxFuture;

use arugula_control_wire::{boards::IssueRef, sessions::AgentCharacter};
use arugula_proto::{
    Attention, BlockType, PaneId, Policy,
    api::{ActRequest, HistoryEntry, HistoryKind, OpenRequest, RunRequest, WaitResult},
    flags::{self, On},
    forge::{ForgeState, ItemKind, LineComment, ReviewEvent, Side, Write},
    op::ops::{ClosePane, FeedbackSend, ListPanes},
};
use rmcp::{
    handler::server::common::schema_for_type,
    model::{CallToolResult, ContentBlock, Tool, ToolAnnotations},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::{
    history::{self, Filter},
    mcp::{
        Scope,
        registry::{self, Open, Opening, ShowSpec},
        tools::{
            Args, Call, Def, DelegateArgs, Human, Kind, ListTeamAgentsArgs, Needs, NoArgs, OpenAppArgs, Out, PAGE,
            PAGE_MAX, PaneArg, PaneOnly, Schema, ago, confine, done, entry, line, one_line, output_schema, parse, span,
            table,
        },
    },
    mux::Api,
    ops::{Cx, Handle, Via},
    osc::strip,
    pane::{CaptureFormat, CaptureScope},
    results::{self, RunState},
    store::{PaneLog, now_ms},
};

/// One tool call, as the server makes it: the base's [`Call`] (who, and
/// how to tell them it's still going), with the tools' own methods.
pub struct ToolCall<'c, 'a>(pub &'c Call<'a>);

impl<'a> Deref for ToolCall<'_, 'a> {
    type Target = Call<'a>;

    fn deref(&self) -> &Call<'a> {
        self.0
    }
}

/// The last lines a finished command's result carries.
const TAIL_LINES: usize = 40;

/// The grants `t` needs (its template's `grants`) that this machine
/// doesn't hold, over `project` (named `name`) and over its person's DMs
/// (Arugula #2168). Control's reach lists each power a scope's grants
/// give, and `boards.write` reads too.
fn grants_missing(
    t: &arugula_proto::characters::Template,
    project: &str,
    name: &str,
    threads: &[crate::mcp::results::ThreadScope],
    boards: &[crate::mcp::results::BoardsProject],
) -> Vec<results::MissingGrant> {
    let held = |kind: &str, id: Option<&str>, power: &str| {
        let has = |p: &str| {
            threads.iter().any(|s| s.kind == kind && id.is_none_or(|i| s.id == i) && s.powers.iter().any(|x| x == p))
                || (kind == "project"
                    && boards.iter().any(|b| Some(b.id.as_str()) == id && b.powers.iter().any(|x| x == p)))
        };
        has(power) || (power == "boards.read" && has("boards.write"))
    };
    let name = if name.is_empty() { project } else { name };
    let over = |kind: &str, id: Option<&str>, name: &str, powers: &[String]| {
        powers
            .iter()
            .filter(|p| !held(kind, id, p))
            .map(|p| results::MissingGrant {
                power: p.clone(),
                scope: kind.to_owned(),
                id: id.unwrap_or_default().to_owned(),
                name: name.to_owned(),
            })
            .collect::<Vec<_>>()
    };
    let mut out = over("project", Some(project), name, &t.grants.project);
    out.extend(over("account", None, "your person's DMs", &t.grants.dms));
    out
}

/// What `start_agent` says of the grants a chief of staff lacks: each, by
/// scope, and that only its person gives them, on one card.
fn missing_said(missing: &[results::MissingGrant]) -> String {
    let mut scopes: Vec<(&str, Vec<&str>)> = vec![];
    for m in missing {
        match scopes.iter_mut().find(|(n, _)| *n == m.name) {
            Some((_, p)) => p.push(&m.power),
            None => scopes.push((&m.name, vec![&m.power])),
        }
    }
    let each: Vec<String> = scopes.iter().map(|(n, p)| format!("{} over {n}", p.join(", "))).collect();
    format!(
        "This machine lacks grants it needs: {}. It can't use them until your person allows them, in one go, on its tab in the Overview (Chief of staff, Allow); you can't grant them",
        each.join("; ")
    )
}

/// Permission modes that approve everything (Claude Code's, codex-acp's):
/// start_agent won't start an agent in one (#163), here or for a board.
use arugulad_base::ladder::SKIPS_CHECKS;

/// A chief of staff's block's title (Arugula #1338), unless the caller
/// names another, with the project's name after it (Arugula #1340): for
/// people to read. Nothing goes by it: see [`chief_session`].
const CHIEF_TITLE: &str = arugula_control_wire::sessions::CHIEF_OF_STAFF;
/// What a person's personal projects are together (Arugula #1909, aru-145):
/// one zone, the account's, with one chief of staff and one home for all
/// of them. Its block's title and what it's said to lead name it so.
const PERSONAL_ZONE: &str = "Personal";

/// Where `project`'s chief of staff works, for people to read: its name,
/// or [`PERSONAL_ZONE`] for a personal project's, which works them all.
fn chief_place(project: &crate::mcp::issues::Chosen) -> &str {
    match project.person {
        Some(_) => PERSONAL_ZONE,
        None => &project.name,
    }
}

/// [`CHIEF_TITLE`] for the project named `project`.
fn chief_title(project: &str) -> String {
    match project.trim() {
        "" => CHIEF_TITLE.to_owned(),
        p => format!("{CHIEF_TITLE} · {p}"),
    }
}

/// A chief of staff's session's name (Arugula #1457), which leads the staff
/// room: its posts reach the lead by it. By the project's id, not its name:
/// two of a person's projects may share a name, and a project may be
/// renamed. It's the block's `session`, apart from its title.
fn chief_session(project: &str) -> String {
    arugula_control_wire::sessions::chief_session(project)
}

/// The character a start names (Arugula #1907): `character`, a template's
/// word, or a template's recipe name (`recipe` chief-of-staff, its name
/// from before templates). Both, when they're one template: what Start on
/// the Overview sends, so a daemon from before `character` starts it too.
fn character_of_start(a: &StartAgentArgs) -> Result<Option<&'static arugula_proto::characters::Template>, String> {
    use arugula_proto::characters::{COS, by_recipe, template};
    let recipe = a.recipe.as_deref().map(str::trim).filter(|r| !r.is_empty());
    let Some(word) = a.character.as_deref().map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok(recipe.and_then(by_recipe));
    };
    let t = template(word).ok_or_else(|| format!("character {word}: no such character here (there's {COS})"))?;
    // Every start of a character is a chief of staff's (its prompt, its
    // staff room): only `cos` starts (Arugula #2140). A board's lead becomes
    // its `lead` character when it takes the lead.
    if t.word != COS {
        return Err(format!(
            "character {word} isn't started: a board's lead in an agent block is one once it takes the lead (board_write lead_board)"
        ));
    }
    match recipe {
        Some(r) if by_recipe(r) != Some(t) => Err(format!("character {word} and recipe {r} are two agents: give one")),
        _ => Ok(Some(t)),
    }
}

/// How long a new chief of staff is given to start before the one it
/// replaces is closed all the same (Arugula #1501).
const CHIEF_START: Duration = Duration::from_secs(60);

/// Arugula #2426: why a chief of staff's block didn't start, in plain words
/// for the tab: its block's error, less "the agent couldn't start: ", and
/// a `claude` its agent ran that isn't on this machine said as #2080 says it.
fn chief_why(why: &str) -> String {
    if why.contains("claude: command not found") || why.contains("claude: not found") {
        return "Claude Code isn't installed on this machine. Install it with `curl -fsSL https://claude.ai/install.sh | bash`, then start it again".into();
    }
    let why = why.strip_prefix("the agent couldn't start: ").unwrap_or(why);
    why.trim_end_matches('.').to_owned()
}

/// Who led the staff room before a chief of staff was started (Arugula
/// #1340), and what becomes of it.
enum Before {
    /// An agent block on another machine: it's told, and hands over its
    /// place in the log in staff, and an older recipe's notes file too
    /// (Arugula #1927).
    Machine { machine_name: String, session: String },
    /// A hosted agent session (`ses_…`): it's stopped.
    Hosted { session: String },
    /// A block on this machine, closed once the new one has started
    /// (Arugula #1501): its notes Doc is the new one's.
    Here { session: String },
}

/// Whether a chief of staff starts with its first conversation (Arugula
/// #2452): one that takes over from none, on a machine whose First run v2
/// switch is on (`arugula_proto::first_run`, #2448). Otherwise its first
/// prompt is today's.
fn opens_first_run(state_dir: &std::path::Path, takes_over: bool) -> bool {
    !takes_over && arugula_proto::first_run::v2(state_dir)
}

/// What a chief of staff is told after its standing instructions when it
/// takes over from another session (Arugula #1340): what became of that one
/// and where its place in the log is.
fn handover(before: &(String, Before)) -> String {
    match &before.1 {
        Before::Machine { machine_name, session } => {
            let on = if machine_name.is_empty() { "another machine" } else { machine_name };
            format!(
                "You take over from {session} on {on}, which led your person's staff room until now. It's told to stand down; its notes Doc, pinned in staff, is yours, or with none, its stand-down post gives you its notes: see \"Taking over\"."
            )
        }
        Before::Hosted { session } => format!(
            "You take over from hosted session {session}, which led your person's staff room until now. It's stopped, and its place in the log stayed on its Cloud workspace: start from the log's head, and tell your person so (see \"Taking over\")."
        ),
        Before::Here { session, .. } => format!(
            "You take over from {session}, on this machine, which led your person's staff room until now. It's closed, and its notes Doc, pinned in staff, is yours: carry on from its cursor."
        ),
    }
}

/// What `open_forge` asks the forge block's `open_config` for (a `Value` it
/// keeps, being the block's persisted config): a PR or issue by reference,
/// or a new issue. Only what is set goes in.
#[derive(Debug, Default, Serialize)]
struct ForgeOpen {
    #[serde(skip_serializing_if = "Option::is_none")]
    pr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    issue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    repo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dir: Option<String>,
    /// The agent's own pane (a new issue's draft), for *Ask for changes*.
    #[serde(skip_serializing_if = "Option::is_none")]
    pane: Option<PaneId>,
    /// A project's own issue's project (M203): `#N` is its issue then.
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    /// Arugula #1789: a PR opened to review it, its Files first.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    review: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct RunArgs {
    /// The command line, typed into a new shell (so it's in history, and the
    /// shell stays for you to take over). None: just a shell.
    #[serde(default)]
    pub command: Option<String>,
    /// Where it starts: a directory, on the machine it runs on.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Split this pane instead of opening a new tab; "self" is the caller's
    /// own pane. An agent block's token always splits (beside the agent, by
    /// default).
    #[serde(default)]
    pub split: Option<PaneArg>,
    /// With split: run where that pane runs (its machine) instead of on this
    /// host.
    #[serde(default)]
    pub join: bool,
    /// On a new throwaway VM of its own, deleted when the pane closes.
    #[serde(default)]
    pub vm: bool,
    /// In a new tab whose panes share a new throwaway VM.
    #[serde(default)]
    pub vm_tab: bool,
    /// The VM's image (the provider's default if none).
    #[serde(default)]
    pub image: Option<String>,
    /// On an existing sandbox, by the provider's name for it.
    #[serde(default)]
    pub machine: Option<String>,
    /// The session (by name or id) for a new tab; made if it doesn't exist.
    #[serde(default)]
    pub session: Option<String>,
    /// After a reboot: `shell` (default), `none`, `rerun` or `rerun-ask`.
    #[serde(default)]
    pub policy: Option<String>,
    /// Wait for the command to finish (up to timeout); else return at once.
    #[serde(default)]
    pub wait: bool,
    /// Seconds to wait before answering "still running" (default 100).
    #[serde(default)]
    pub timeout: Option<f64>,
    /// The project its session works in: a prj_ id, or personal. Default
    /// with issue: the current project.
    #[serde(default)]
    pub project: Option<String>,
    /// The card its session works on: a native issue, #N in project or
    /// iss_…. Its panes show it, and it chooses their current project.
    #[serde(default)]
    pub issue: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SendArgs {
    pub pane: PaneArg,
    /// Text to type (to an agent block: its next prompt).
    #[serde(default)]
    pub text: Option<String>,
    /// Press Enter after the text (default true).
    #[serde(default)]
    pub enter: Option<bool>,
    /// Named keys, after the text: C-c, C-d, Up, Down, Enter, Escape, Tab,
    /// F5, M-x, or single characters.
    #[serde(default)]
    pub keys: Vec<String>,
    /// To an app block: which of its box's chat tabs (title or chat key);
    /// default the first.
    #[serde(default)]
    pub tab: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct AttachArgs {
    pub pane: PaneArg,
    /// A file on this host (a screenshot, a log). An agent on a machine of
    /// its own sends data instead.
    #[serde(default)]
    pub path: Option<String>,
    /// Or the file itself, base64.
    #[serde(default)]
    pub data: Option<String>,
    /// With data: its extension (png, jpg, txt); an image's is found.
    #[serde(default)]
    pub ext: Option<String>,
    /// To an agent block: a prompt to send with it.
    #[serde(default)]
    pub text: Option<String>,
    /// Into a terminal: paste the path even if what's in front isn't a
    /// shell or an agent.
    #[serde(default)]
    pub force: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadArgs {
    pub pane: PaneArg,
    /// Where to start (a stream offset: a previous result's next_offset).
    /// Without it: the latest output, or with last_command, its output.
    #[serde(default)]
    pub offset: Option<u64>,
    /// The output of the pane's last (or current) command.
    #[serde(default)]
    pub last_command: bool,
    /// At most this many characters (default 16000, at most 40000).
    #[serde(default)]
    pub max_chars: Option<usize>,
    /// What the pane shows right now instead, as text (for full-screen
    /// programs); the other arguments don't apply.
    #[serde(default)]
    pub screen: bool,
    /// For an agent block: `messages` is only what was said (prompts, the
    /// assistant's text, each tool call's name and a line), no payloads or
    /// results, paged by message: offset is a message's number, and the
    /// result's next_offset goes back as offset. Default `raw`.
    #[serde(default)]
    pub format: Option<ReadFormat>,
}

#[derive(Deserialize, JsonSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ReadFormat {
    /// The block's whole text (a terminal's output).
    Raw,
    /// An agent block's messages, one line per tool call.
    Messages,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Until {
    /// The command running (or the next one to start) finished.
    CommandEnd,
    /// The pane's process exited.
    Exit,
    /// The output matched `pattern` (a regex).
    Match,
    /// It's not working any more (an agent finished its turn, say).
    Idle,
    /// It asks for you: an agent's approval or question.
    NeedsInput,
    /// An agent session in Arugula cloud (session) finished its turn,
    /// waits on a person, or ended.
    Done,
    /// A pull request (pr): none of its checks is queued or running.
    ChecksDone,
    /// A pull request: a check failed.
    ChecksFailed,
    /// A pull request: checks green and it merges cleanly.
    Ready,
    /// A pull request: it was merged.
    Merged,
    /// A pull request: it was closed, or merged.
    Closed,
}

/// One pull request or several: `OWNER/REPO#N`, its link, or a PR block.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PrArgs {
    One(PaneArg),
    Many(Vec<PaneArg>),
}

#[derive(Deserialize, JsonSchema)]
pub struct RerunChecksArgs {
    /// The pull request: OWNER/REPO#N, its link, or a PR block (%N).
    pub pr: PaneArg,
}

#[derive(Deserialize, JsonSchema)]
pub struct WaitArgs {
    /// The pane or block here. Or, instead, one of a Cloud workspace's
    /// agent blocks (cloud_workspace and agent_block), a run, or agent
    /// sessions.
    #[serde(default)]
    pub pane: Option<PaneArg>,
    /// What to wait for (not with event).
    #[serde(default)]
    pub until: Option<Until>,
    /// For until: match, a regular expression.
    #[serde(default)]
    pub pattern: Option<String>,
    /// Seconds before answering "still running" (default 100).
    #[serde(default)]
    pub timeout: Option<f64>,
    /// A Cloud workspace (its hw_… id or its name): with agent_block (one
    /// of its agent blocks), or with pane to wait on its machine.
    #[serde(default)]
    pub cloud_workspace: Option<String>,
    /// One of a Cloud workspace's agent blocks, by pane number (list kind
    /// cloud_agents), to wait until idle or needs_input.
    #[serde(default, alias = "tab")]
    pub agent_block: Option<String>,
    /// Or a run in Arugula cloud (run_…, from start_run), not pane: until
    /// it ends (until command_end).
    #[serde(default)]
    pub run: Option<String>,
    /// Or agent sessions in Arugula cloud (ses_…, several separated by
    /// spaces), not pane: until done, when any of them finishes its turn.
    #[serde(default, alias = "session")]
    pub agent_session: Option<String>,
    /// Or pull requests on GitHub, not pane: `OWNER/REPO#N`, its link, or a
    /// PR block (%N), one or several. Until checks_done, checks_failed,
    /// ready, merged or closed: when any of them gets there.
    #[serde(default)]
    pub pr: Option<PrArgs>,
    /// Or an event, with no until: a type watch's types lists (issue.closed,
    /// agent.idle), until one happens that has every match field given.
    #[serde(default)]
    pub event: Option<String>,
    /// With event: field and value pairs the event must have, from the
    /// type's match fields ({"issue": "#12"}, {"pane": "4"}).
    #[serde(default, rename = "match")]
    pub matches: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Deserialize, JsonSchema)]
pub struct HistoryArgs {
    /// Only commands that failed (exit code not 0); answers and agent
    /// steps never count.
    #[serde(default)]
    pub failed: bool,
    /// `command` (ran in a shell), `answer` (an answer or approval, with
    /// who gave it) or `agent` (an agent block's non-shell steps). Without
    /// it, all three. Or `output`: lines of output across panes (and agents'
    /// transcripts) matching pattern, with the pane and command each came
    /// from; it takes pattern, since and limit.
    #[serde(default)]
    pub kind: Option<String>,
    /// For kind output: a regular expression, matched against each line of
    /// output.
    #[serde(default)]
    pub pattern: Option<String>,
    /// Started at most this long ago: `90m`, `36h`, `2d`, or seconds.
    #[serde(default)]
    pub since: Option<String>,
    /// Started at least this long ago (with since: a window, like since
    /// 2d before 1d for yesterday).
    #[serde(default)]
    pub before: Option<String>,
    /// Ran in this directory or below it.
    #[serde(default)]
    pub cwd: Option<String>,
    /// The command line matches this regex.
    #[serde(rename = "match", default)]
    pub matching: Option<String>,
    /// One pane's.
    #[serde(default)]
    pub pane: Option<PaneArg>,
    /// At most this many, newest first (default 30, at most 200).
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SearchArgs {
    /// A regular expression, matched against each line of output.
    pub pattern: String,
    /// Output from at most this long ago: `90m`, `36h`, `2d`, or seconds.
    #[serde(default)]
    pub since: Option<String>,
    /// At most this many lines (default 30, at most 200).
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct OpenPortArgs {
    /// The port, on the machine the pane runs on.
    pub port: u16,
    /// The page's path (default /).
    #[serde(default)]
    pub path: Option<String>,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    /// Claude Code.
    #[default]
    Claude,
    Codex,
    /// Any ACP agent server, by command.
    Acp,
}

#[derive(Deserialize, JsonSchema)]
pub struct StartAgentArgs {
    #[serde(default)]
    pub agent: AgentKind,
    /// What to ask it.
    pub prompt: String,
    /// For acp: the agent server's command line.
    #[serde(default)]
    pub command: Option<String>,
    /// For claude: `chief-of-staff` starts your person's chief of staff in
    /// the project on this machine: an agent block titled "Chief of staff ·
    /// <project>" that leads their staff room there (their posts in it are
    /// its prompts), with its standing instructions as its first prompt and
    /// prompt after them (it may be empty). There's one per project: one
    /// that led before is moved here (another machine's is told to stand
    /// down, a hosted one is stopped, this machine's is closed). It runs
    /// here: not on an issue, in a worktree or beside another machine's
    /// pane. Nobody watches it, so it runs as a board's lead does: in
    /// permission_mode `auto` unless you name one, allowing `Bash`, `Read`,
    /// `Edit`, `Write`, `Glob`, `Grep` and `WebFetch` besides your allow,
    /// with your person's settings. `board-lead` starts the lead of the board its prompt names:
    /// it starts an agent block per ready row, talks to them in their
    /// issues' threads and merges their work. A Claude Code or Codex agent
    /// on an issue is told first that it leads the issue's thread
    /// (`issue-agent`, named or not).
    /// With Labs agent delegation, any other name runs as that recipe, a
    /// Claude Code subagent by its name (`.claude/agents/NAME.md` in cwd's
    /// project, or the user's), on this host: its prompt, model, tools,
    /// skills and MCP servers.
    #[serde(default)]
    pub recipe: Option<String>,
    /// For claude: the character to start, by its template's word: `cos`
    /// is your person's chief of staff, the same as recipe
    /// `chief-of-staff` (giving both is the same).
    #[serde(default)]
    pub character: Option<String>,
    /// A model to switch to (`haiku`, ...).
    #[serde(default)]
    pub model: Option<String>,
    /// A short name for the block, shown instead of the agent's name.
    #[serde(default)]
    pub title: Option<String>,
    /// Where it works.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Tools whose requests it may make without asking (`Read`, `Edit`,
    /// `Bash`, ...), as "always" on a card.
    #[serde(default)]
    pub allow: Vec<String>,
    /// The permission mode its session starts in: `default`, `acceptEdits`,
    /// `plan`, `auto` (Claude Code's), or the agent's own. Codex's are
    /// `read-only` and `agent`; `auto` there is `agent`,
    /// which keeps Codex's own limits. A mode the agent doesn't offer is said
    /// on its block, not sent. Not one that skips every check: the user
    /// picks that.
    #[serde(default)]
    pub permission_mode: Option<String>,
    /// For claude: the user's Claude Code settings (allow and deny lists,
    /// default mode, CLAUDE.md), without their hooks.
    #[serde(default)]
    pub user_settings: bool,
    /// Open it beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
    /// The session for a new tab, when not beside a pane.
    #[serde(default)]
    pub session: Option<String>,
    /// On a new throwaway VM of its own.
    #[serde(default)]
    pub vm: bool,
    /// A chat block instead: a plain conversation with Claude, with no tools, files, shell or MCP servers, for the user to read and go on with. Only prompt, model, title, beside and session apply.
    #[serde(default)]
    pub chat: bool,
    /// Work in a git worktree of its own that Arugula makes on a new branch, in the repo that holds cwd (`.claude/worktrees/BRANCH` where the repo keeps its worktrees, else `.arugula/worktrees/BRANCH`). Refused if the branch or worktree exists. The agent runs there; closing the block removes the worktree and branch only when nothing is uncommitted or unpushed and the branch is merged into its base, else keeps them and says why (close never forces).
    #[serde(default)]
    pub worktree: Option<WorktreeArgs>,
    /// The issue it works on: `#N`, `owner/repo#N`, `IDENT-N` or a native issue's `iss_…` id. The block keeps it, and its header says it (`#N · board`). With this machine's boards.write grant over the issue's project, the block is attached to that issue's row on every board of the project, which moves the row to Doing; without it the answer says so. The project is the one that holds `#N` (of those this machine's boards grants reach; the current project if several do), else the current project: the one your block was started on, else your session's, else the one cwd's GitHub repo is linked to, else your person's default project. It is the agent's current project: its `#N`, issue_write, board_read and link calls go there. A worktree's branch, when you give none, starts with the issue's number (`feat/357-…`). Without issue, a worktree branch named `feat/N-…` (or fix, docs, chore, perf, refactor) is on `#N` when a board has a row for it. Not for a chat.
    #[serde(default)]
    pub issue: Option<String>,
    /// The project it works in: a prj_ id, or personal. Its issue's #N is in it, and it is the agent's current project. Default: as for issue.
    #[serde(default)]
    pub project: Option<String>,
    /// A board it works for, under the board's grant (aru-143): with issue,
    /// an issue agent on that issue's row; without, the board's lead. It
    /// runs Claude Code (with recipe, wearing it), in a new worktree of that
    /// machine's clone of cwd's repo (or your pane's: its main clone when
    /// it's a worktree); an issue agent with neither in a clone is refused,
    /// as is a recipe it can't find there, and control checks
    /// the board's grant first (its machines, how many agents at once, not
    /// lapsed or revoked) and that the machine is online. It opens in a tab
    /// of its own there. A lead runs board-lead's instructions first, an
    /// issue agent issue-agent's. Only prompt, recipe, issue, take, cwd,
    /// session, to, permission_mode, allow and user_settings apply. With
    /// issue and cloud_workspace, the issue's agent session instead, on
    /// that Cloud workspace if the grant names it (woken if it's paused):
    /// it works in the issue's thread, where your posts are its prompts,
    /// and its PR is sent from its card. Only prompt, issue and take apply.
    /// The answer has no block then: agent_session has its ses_…, and you
    /// follow it in the issue's thread or with wait {agent_session}.
    #[serde(default)]
    pub board: Option<String>,
    /// With board and issue: the Cloud workspace to run the issue's agent
    /// on (Arugula #1804). Its schema is `hosted::with_workspace`'s.
    #[serde(default)]
    #[schemars(skip)]
    pub cloud_workspace: Option<String>,
    /// With board: another of your machines to start it on, by name or id.
    /// Default: this one. One that's offline is refused, naming the grant's
    /// machines that are online. A Cloud workspace is as cloud_workspace.
    #[serde(default)]
    pub to: Option<String>,
    /// With issue (also with board): take the row over when another machine's agent works it, or another session holds it (the one that last started an agent on it, until the issue closes or it lets go with board_write release_row). Without it, the start is refused, naming who holds it; with it, that agent is folded under "earlier agents", this session holds the row, and the session that held it is told.
    #[serde(default)]
    pub take: bool,
    /// A chief of staff (character cos): when one for this project already runs on this machine, answer with it and start nothing, rather than replace it as a start does (Arugula #2450). For a start that must happen once, such as First run v2's own.
    #[serde(default)]
    pub keep: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct WorktreeArgs {
    /// The new branch's name. Default, with an issue: `feat/N-` and the words of the title or prompt.
    #[serde(default)]
    pub branch: String,
    /// What to branch from, on origin. Default: the repo's default branch.
    #[serde(default)]
    pub base: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Response {
    /// Approve the pending permission request.
    Allow,
    /// Refuse it (message: why).
    Deny,
    /// Answer the pending question (answers: its fields).
    Answer,
    /// Skip the pending question.
    Skip,
    /// Stop an agent block's agent, whatever it's doing, and start it
    /// again in the same block on the same conversation (a stuck or
    /// exited one). What's queued is sent once it's back.
    Restart,
}

#[derive(Deserialize, JsonSchema)]
pub struct PromptArgs {
    /// An agent block, or a terminal running an agent (Claude Code, Codex).
    pub pane: PaneArg,
    /// The prompt.
    pub text: String,
    /// It's waiting on an approval or a question and this answers it.
    /// Without it, an agent waiting on someone isn't typed at: its
    /// question comes back instead.
    #[serde(default)]
    pub answering: bool,
    /// Seconds before answering "still running" (default 100): then wait
    /// until idle.
    #[serde(default)]
    pub timeout: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct RespondArgs {
    /// The agent block, or a terminal running Claude Code.
    pub pane: PaneArg,
    pub action: Response,
    /// allow: `once` (default) or `always`.
    #[serde(default)]
    pub option: Option<String>,
    /// deny: why, for the agent.
    #[serde(default)]
    pub message: Option<String>,
    /// answer: the question's fields, by name, as wait (until needs_input)
    /// showed them, e.g. {"question_0": "Blue"}.
    #[serde(default)]
    pub answers: Option<serde_json::Map<String, Value>>,
    /// Which request it answers (from wait); default whatever it asks now.
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadFileArgs {
    /// The file. Relative paths are from the pane's directory, or home.
    pub path: String,
    /// On the machine this pane runs on. Default: the caller's own pane (an
    /// agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub pane: Option<PaneArg>,
    /// A byte offset to start at (a previous result's next_offset).
    #[serde(default)]
    pub offset: Option<u64>,
    /// At most this many characters (default 16000, at most 40000).
    #[serde(default)]
    pub max_chars: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ShowChangesArgs {
    /// The pane whose repository it is (its directory, on its machine). Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
    /// Any directory in the repository, instead (on the pane's machine).
    #[serde(default)]
    pub repo: Option<String>,
    /// Compare the working tree with this revision instead of HEAD.
    #[serde(default)]
    pub rev_a: Option<String>,
    /// With rev_a: the range rev_a..rev_b instead of the working tree.
    #[serde(default)]
    pub rev_b: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ShowFileArgs {
    /// The file. Relative paths are from the pane's directory, or home.
    pub path: String,
    /// The line to mark and scroll to.
    #[serde(default)]
    pub line: Option<u32>,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
}

#[derive(Deserialize, JsonSchema)]
pub struct OpenWorkspaceArgs {
    /// The workspace's root: a directory holding chant.workspace.json (an
    /// absolute path, or ~/...).
    pub dir: String,
    /// The environment whose gates and releases to read (default local).
    #[serde(default)]
    pub env: Option<String>,
    /// The user's chant principal, which approvals here record (github:LOGIN,
    /// or a signer's name). Default: their Arugula name, passed as is.
    #[serde(default)]
    pub actor: Option<String>,
    /// Editors' chant principals, by their Arugula name
    /// ({"sam": "github:sam-h"}), for gates an editor approves.
    #[serde(default)]
    pub principals: std::collections::BTreeMap<String, String>,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ShowChatArgs {
    /// A room to open on, by its id (read_thread and search_threads give them): team chat opens on it, with the sidebar. Default: the newest unread room.
    #[serde(default)]
    pub room: Option<String>,
    /// With room: a block for that room alone, without the sidebar, to leave beside a terminal (a deploy channel beside the deploy).
    #[serde(default)]
    pub pinned: bool,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ShowBoardArgs {
    /// The board: its id (brd_..., board_read lists a project's boards).
    pub board: String,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ShowEmbedArgs {
    /// The Google Doc or Sheet: its link (https://docs.google.com/document/d/... or /spreadsheets/d/...).
    pub url: String,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
}

#[derive(Deserialize, JsonSchema)]
pub struct OpenPrArgs {
    /// The pull request: its link (a Forgejo PR's or a GitLab MR's),
    /// OWNER/REPO#N, GROUP/PROJECT!N (GitLab), or N (in dir's repository).
    pub pr: String,
    /// A clone of the repository on this host (absolute): what N means,
    /// and where diff and checkout fetch the PR's code.
    #[serde(default)]
    pub dir: Option<String>,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
    /// Hold its merge while you finish: why, in a few words (shown as "Held by you: …"). Shows the block and holds it in one call; draft kind merge or release lets it go.
    #[serde(default)]
    pub hold: Option<String>,
    /// For the user to review it: it opens on its Files.
    #[serde(default)]
    pub review: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct OpenIssueArgs {
    /// The issue: its link (GitHub's or Forgejo's), OWNER/REPO#N, or N (in
    /// dir's repository). A project's own issue on Arugula cloud: iss_…,
    /// or #N with project, in a clone of a repo linked to a project whose
    /// issues are native, or outside any clone (the user's personal
    /// project's).
    pub issue: String,
    /// A project on Arugula cloud (its id, or personal): #N is its own
    /// issue N.
    #[serde(default)]
    pub project: Option<String>,
    /// A clone of the repository on this host (absolute): what N means,
    /// and where the user's "Agent on this" makes its worktree.
    #[serde(default)]
    pub dir: Option<String>,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
}

/// A PR or issue block, to read.
#[derive(Deserialize, JsonSchema)]
pub struct ReadForgeArgs {
    /// The PR or issue block (from show). Or a native issue in Arugula
    /// control: "#N" (in the current project) or "iss_…".
    pub block: PaneArg,
    /// A native issue's project for "#N": its id (prj_…) or personal.
    /// Default: the current project.
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct CommentArgs {
    /// The PR or issue block (from show).
    pub block: PaneArg,
    /// The comment, in markdown.
    pub body: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct IssueNewArgs {
    /// The repository: OWNER/REPO (default: dir's, or the one beside you),
    /// or its link (https://github.com/OWNER/REPO, a Forgejo one's), which
    /// says which forge.
    #[serde(default)]
    pub repo: Option<String>,
    /// A clone of it on this host (absolute).
    #[serde(default)]
    pub dir: Option<String>,
    /// The new issue's title.
    pub title: String,
    /// The issue's text, in markdown.
    #[serde(default)]
    pub body: Option<String>,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
    /// Your earlier draft's block, when the user asked for changes: the new title and text replace it there.
    #[serde(default)]
    pub block: Option<PaneArg>,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum PrReviewEvent {
    Approve,
    RequestChanges,
    Comment,
}

#[derive(Deserialize, JsonSchema)]
pub struct PrReviewArgs {
    /// The PR block (from show).
    pub block: PaneArg,
    pub event: PrReviewEvent,
    /// The review's text (needed unless it approves or has line comments).
    #[serde(default)]
    pub body: Option<String>,
    /// Comments on lines of the PR's diff, sent with the review.
    #[serde(default)]
    pub line_comments: Vec<PrLineComment>,
}

/// A comment on one line of a PR's diff.
#[derive(Deserialize, JsonSchema)]
pub struct PrLineComment {
    /// The file, from the repository's top.
    pub path: String,
    /// The line's number in the file: the PR's version (right), or the
    /// base's for a removed line (left).
    pub line: u32,
    /// right (the default) or left.
    #[serde(default)]
    pub side: Option<String>,
    pub body: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct PrMergeArgs {
    /// The PR block (from show).
    pub block: PaneArg,
    /// merge, rebase, rebase-merge, squash or fast-forward-only (default merge).
    #[serde(default)]
    pub style: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct PrHoldArgs {
    /// The PR block (from show).
    pub block: PaneArg,
    /// Why the merge waits, in a few words: the user reads it where the Merge button was.
    pub reason: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct PrReleaseArgs {
    /// The PR block (from show).
    pub block: PaneArg,
}

/// `delegate`'s jobs.
const DELEGATE: &[Kind] = &[
    Kind {
        name: "send",
        description: "Hand a task to an agent offered on this machine or another (list kind agents lists them; machine can be left out): text is what to do, in that agent's project there, with what it needs to know (it doesn't see your conversation). Its owner may first have to allow it. Waits for it to finish (or ask you something) and returns its reply and the patch's stat; the patch itself is kept here. With pr: true it opens a pull request in its own project instead, and the reply links it.",
        schema: schema_for_type::<DelegateArgs>,
        flag: None,
    },
    Kind {
        name: "get",
        description: "A task's state now (with wait: once it finishes or asks): its status, reply and patch's stat.",
        schema: schema_for_type::<DelegateArgs>,
        flag: None,
    },
    Kind {
        name: "answer",
        description: "Answer the question a task asked (its state says input_required), or send a finished task a follow-up: text, then wait as send does.",
        schema: schema_for_type::<DelegateArgs>,
        flag: None,
    },
    Kind { name: "cancel", description: "Stop a task you sent.", schema: schema_for_type::<DelegateArgs>, flag: None },
    Kind {
        name: "review",
        description: "A finished task's patch, applied to a scratch copy of your checkout and shown in a diff block beside you, for the user to look at before anything changes here. Says whether it applies cleanly.",
        schema: schema_for_type::<DelegateArgs>,
        flag: None,
    },
    Kind {
        name: "apply",
        description: "Apply a finished task's patch in your checkout (git apply --3way): which files changed, conflicts to resolve, hunks that didn't apply, and new binary files the task left out.",
        schema: schema_for_type::<DelegateArgs>,
        flag: None,
    },
];

/// The card's lines with the flags in `on`, each kept where `has` says this
/// machine has what it needs, in the tool list's order.
pub(crate) fn can_do(on: On, has: impl Fn(Needs) -> bool) -> Vec<arugula_proto::api::AgentCan> {
    defs(on)
        .into_iter()
        .filter_map(|d| match d.human {
            Human::Line(a) if has(a.needs) => {
                Some(arugula_proto::api::AgentCan { tool: d.name.into(), ask: a.ask.into(), example: a.example.into() })
            }
            _ => None,
        })
        .collect()
}

/// What only a machine joined to Arugula cloud can use, by name as
/// [`listed_names`] gives it (Arugula #1403): each tool whose card line
/// needs control or a grant there, the tools that are part of one, and
/// `show`'s board. `capabilities` leaves them out before joining, as the
/// instructions leave out issues and boards.
pub(crate) fn cloud_only(on: On) -> Vec<String> {
    let all = defs(on);
    let needs = |name: &str| {
        all.iter().find(|d| d.name == name).and_then(|d| match &d.human {
            Human::Line(a) => Some(a.needs),
            Human::In(_) => None,
        })
    };
    let mut out: Vec<String> = all
        .iter()
        .filter(|d| {
            let n = match &d.human {
                Human::Line(a) => Some(a.needs),
                Human::In(of) => needs(of),
            };
            !matches!(n, None | Some(Needs::Nothing | Needs::Forge))
        })
        .map(|d| d.name.to_owned())
        .collect();
    out.push("show:board".into());
    out.push("show:place".into());
    out
}

/// `show`'s blocks; a feature crate adds its own with `registry::show`.
static SHOW: &[ShowSpec] = &[
    ShowSpec {
        kind: Kind {
            name: "port",
            description: "A browser block on a port of the machine a pane runs on (a dev server), so the user sees it beside its terminal.",
            schema: schema_for_type::<OpenPortArgs>,
            flag: None,
        },
        open: Open::Run(run_port),
    },
    ShowSpec {
        kind: Kind {
            name: "changes",
            description: "A diff block: what changed in a pane's git repository (the working tree against HEAD, or against rev_a, or rev_a..rev_b), as a file list the user opens to hunks and files, live. Returns the files; read_output on the block gives the unified diff.",
            schema: schema_for_type::<ShowChangesArgs>,
            flag: None,
        },
        open: Open::Run(run_changes),
    },
    ShowSpec {
        kind: Kind {
            name: "file",
            description: "A file block: a file on a pane's machine, read-only, scrolled to a line and followed live.",
            schema: schema_for_type::<ShowFileArgs>,
            flag: None,
        },
        open: Open::Block(show_file),
    },
    ShowSpec {
        kind: Kind {
            name: "pr",
            description: "A pull request on the user's Forgejo or GitHub, or a GitLab merge request: its checks, reviews and timeline, read with the user's own forge login, and what it waits on them for (a review, red checks) as attention on the phone and the swarm. Returns the PR as text; draft writes to it.",
            schema: schema_for_type::<OpenPrArgs>,
            flag: None,
        },
        open: Open::Run(run_pr),
    },
    ShowSpec {
        kind: Kind {
            name: "issue",
            description: "An issue on the user's Forgejo or GitHub: labels, assignees, linked PRs and timeline, read with their own tea or gh login; one assigned to or mentioning them is attention on the phone and the swarm. From the block they can start an agent on it in its own worktree. Returns the issue as text.",
            schema: schema_for_type::<OpenIssueArgs>,
            flag: None,
        },
        open: Open::Run(run_issue),
    },
    ShowSpec {
        kind: Kind {
            name: "chat",
            description: "Team chat as a block: the user's channels, DMs, threads and Activity, as the chat page has them; pinned to a room (room, pinned), that room alone. It reads as the user through Arugula cloud (nothing on a machine that hasn't joined). Read and post with read_thread and post_thread.",
            schema: schema_for_type::<ShowChatArgs>,
            flag: None,
        },
        open: Open::Block(show_chat),
    },
    ShowSpec {
        kind: Kind {
            name: "board",
            description: "A project's board as a block: its lanes and rows (issues, PRs, runs, agent blocks), live, as the user through Arugula cloud. Read and write it with board_read and board_write.",
            schema: schema_for_type::<ShowBoardArgs>,
            flag: None,
        },
        open: Open::Block(show_board),
    },
    ShowSpec {
        kind: Kind {
            name: "embed",
            description: "A Google Doc or Sheet, read-only, as anyone with its link sees it. Other pages: kind port.",
            schema: schema_for_type::<ShowEmbedArgs>,
            flag: None,
        },
        open: Open::Block(show_embed),
    },
    ShowSpec {
        kind: Kind {
            name: "app",
            description: "One of the user's studio apps (a box with its own agent, hud) as an app block: the app in a frame, and its agent's questions as asks on the block; send_input to the block prompts its agent. Without app: lists the user's apps.",
            schema: schema_for_type::<OpenAppArgs>,
            flag: None,
        },
        open: Open::Run(run_app),
    },
    ShowSpec {
        kind: Kind {
            name: "workspace",
            description: "A chant workspace block: its members as cards (open a shell, an agent or the changes in one), its records, and the gates waiting for a person, which the user can approve there and which show as attention on the phone and the swarm. Read through the workspace's own chant. Returns its members and the gates waiting.",
            schema: schema_for_type::<OpenWorkspaceArgs>,
            flag: None,
        },
        open: Open::Run(run_workspace),
    },
];

fn show_file(args: Value) -> Result<Opening, String> {
    let a: ShowFileArgs = parse(args)?;
    let at = a.line.map(|l| format!(" at line {l}")).unwrap_or_default();
    Ok(Opening {
        kind: BlockType::File,
        config: json!({ "path": a.path, "line": a.line }),
        said: format!("Showing {}{at} in file block", a.path),
    })
}

/// `show chat`: team chat beside the caller's pane, on a room or pinned
/// to one.
fn show_chat(args: Value) -> Result<Opening, String> {
    let a: ShowChatArgs = parse(args)?;
    let room = a.room.map(|r| r.trim().to_owned()).filter(|r| !r.is_empty());
    if a.pinned && room.is_none() {
        return Err("pinned needs the room to pin to".into());
    }
    let what = match (&room, a.pinned) {
        (Some(r), true) => format!("pinned to {r}"),
        (Some(r), false) => format!("on {r}"),
        _ => "on the newest unread room".into(),
    };
    Ok(Opening {
        kind: BlockType::TeamChat,
        config: json!({ "room": room, "pinned": a.pinned }),
        said: format!("Showing team chat {what} in block"),
    })
}

fn show_board(args: Value) -> Result<Opening, String> {
    let a: ShowBoardArgs = parse(args)?;
    let board = a.board.trim().to_owned();
    Ok(Opening {
        kind: BlockType::Board,
        config: json!({ "board": board }),
        said: format!("Showing board {board} in block"),
    })
}

/// `show embed`: a provider's page, or the refusal that points to `port`.
fn show_embed(args: Value) -> Result<Opening, String> {
    let a: ShowEmbedArgs = parse(args)?;
    let e = arugula_proto::embed::embeddable(&a.url)?;
    Ok(Opening {
        kind: BlockType::Embed,
        config: json!({ "url": e.url }),
        said: format!("Showing {} from {} in block", e.url, e.provider.spec().name),
    })
}

fn run_port<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
    Box::pin(async move { ToolCall(c).open_port(parse(args)?).await })
}

fn run_changes<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
    Box::pin(async move { ToolCall(c).show_changes(parse(args)?).await })
}

fn run_pr<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
    Box::pin(async move { ToolCall(c).show_pr(parse(args)?).await })
}

fn run_issue<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
    Box::pin(async move {
        let a: OpenIssueArgs = parse(args)?;
        let what = ForgeOpen { issue: Some(a.issue), project: a.project, ..Default::default() };
        ToolCall(c).open_forge(what, a.dir, a.beside).await
    })
}

fn run_app<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
    Box::pin(async move { ToolCall(c).open_app(parse(args)?).await })
}

fn run_workspace<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
    Box::pin(async move { ToolCall(c).open_workspace(parse(args)?).await })
}

/// `draft`'s writes to a forge.
const DRAFT: &[Kind] = &[
    Kind {
        name: "comment",
        description: "A comment on a PR or issue block's pull request or issue, on GitHub, Forgejo or GitLab.",
        schema: schema_for_type::<CommentArgs>,
        flag: None,
    },
    Kind {
        name: "review",
        description: "A review (approve, request_changes or comment) of a PR block's pull request, with comments on lines of its diff if you give them.",
        schema: schema_for_type::<PrReviewArgs>,
        flag: None,
    },
    Kind {
        name: "merge",
        description: "Merging a PR block's pull request. It also lets go of your hold on it.",
        schema: schema_for_type::<PrMergeArgs>,
        flag: None,
    },
    Kind {
        name: "hold",
        description: "Hold a PR block's merge until you say it's ready (you're mid-turn, or waiting on other CI): the block shows \"Held by you: reason\" in place of its Merge button, on the user's screen only; nothing goes to the forge. The user can still choose Merge anyway. It ends when you draft the merge or release, your pane closes, 24 hours pass, or the PR is merged or closed.",
        schema: schema_for_type::<PrHoldArgs>,
        flag: None,
    },
    Kind {
        name: "release",
        description: "Let go of your hold on a PR block's merge. Drafting the merge does this too.",
        schema: schema_for_type::<PrReleaseArgs>,
        flag: None,
    },
    Kind {
        name: "issue",
        description: "A new issue on GitHub or the user's Forgejo (repo as a link says which; a clone's remote does too): a block beside you holding the draft, for the user to send, edit, drop or ask you to change; it shows the issue once sent. Asked for changes, draft again with block set to that block. Returns the block.",
        schema: schema_for_type::<IssueNewArgs>,
        flag: None,
    },
];

/// `doc`'s jobs (#963): a document the user watches fill in.
/// `list`'s lists.
const LIST: &[Kind] = &[
    crate::mcp::ops::kind::<ListPanes>(),
    Kind {
        name: "devices",
        description: "The user's devices (their phone, say) that lend tools to agents: each with its tools and their arguments, and whether it's connected now. One that isn't can still be called with device_call: it's woken with a notification, which the user has to open.",
        schema: schema_for_type::<NoArgs>,
        flag: None,
    },
    Kind {
        name: "agents",
        description: "The agents the user's team offers: every Claude Code agent recipe offered on this machine, the user's other machines, their teams' and teammates', one line each: name, machine and owner, model, description. A machine that's offline shows its agents as last seen. To hand one a task (this machine's too), delegate {kind: send, agent: NAME}; for a fix in its own project, with pr: true. To run one of this machine's beside you, start_agent {recipe: NAME}.",
        schema: schema_for_type::<ListTeamAgentsArgs>,
        flag: None,
    },
];

/// The jobs that work but aren't listed without their Labs flag: they're for
/// setups a stranger doesn't have (the studio, chant workspaces).
/// Each is a kind of a grouped tool, so without its flag it's filtered out
/// of its group's table, and its arguments and its line in the description
/// go with it. A caller who names one is refused, saying how to turn the
/// flag on (#347: the handler or `ops::flagged` asks).
const UNLISTED: [(&str, &str, &str); 3] = [
    ("list", "agents", flags::AGENT_DELEGATION),
    ("show", "app", flags::STUDIO),
    ("show", "workspace", flags::CHANT_WORKSPACES),
];

/// Arguments of listed tools that aren't listed without their flag, by
/// tool: throwaway VMs and sandboxes. A caller who gives one is refused
/// where the flag is off (a new machine: #347), except `machine`, which
/// names one already made. `start_agent`'s `recipe` is listed for
/// Arugula's own (chief-of-staff, Arugula #1338; board-lead, Arugula
/// #1440); any other is refused without its flag.
const UNLISTED_ARGS: [(&str, &[&str], &str); 2] = [
    ("run", &["vm", "vm_tab", "image", "machine"], flags::SANDBOX_PROVIDERS),
    ("start_agent", &["vm"], flags::SANDBOX_PROVIDERS),
];

/// The kinds daemon-side Managoat had (#942, `fountain_*` before the
/// rename), removed with it: naming one says where cloud agents went.
/// An argument's old name, by tool, accepted for good (Arugula #668): a
/// call made with it is read as the new one, and the tool list says only
/// the new. `wait`, `session_reply`, `session_stop` and `read_session`'s
/// `session` (an agent session, `ses_…`) is `agent_session`, since
/// `session` means the group of tabs on `run` and `start_agent`;
/// `start_run`'s `box` is `cloud_workspace`, as on every other tool; a
/// Cloud workspace's `tab` (an agent block, by pane number) is
/// `agent_block` (not `agent`, which on `cloud` kind `open_agent` is the
/// program to run: [`MISNAMED`]).
pub const ARG_ALIASES: &[(&str, &str, &str)] = &[
    ("wait", "session", "agent_session"),
    ("session_reply", "session", "agent_session"),
    ("session_stop", "session", "agent_session"),
    ("read_session", "session", "agent_session"),
    ("start_run", "box", "cloud_workspace"),
    ("wait", "tab", "agent_block"),
    ("read_cloud", "tab", "agent_block"),
    ("cloud", "tab", "agent_block"),
];

/// A name a caller might guess for an argument, by tool, and the name
/// it has: refused with the right name, never read as it (Arugula #668).
/// `wait` has no `agent`: an agent block there is `agent_block`. (On the
/// grouped tools, `pick_kind` says the same for a kind that takes
/// `agent_block`.)
pub const MISNAMED: &[(&str, &str, &str)] = &[("wait", "agent", "agent_block")];

/// A kind's old name, by tool, accepted for good (Arugula #668): `list`
/// kind `sessions` (a project's agent sessions) is `agent_sessions`, and
/// `cloud_tabs` (a Cloud workspace's agent blocks) is `cloud_agents`;
/// `cloud`'s `open_tab` and `close_tab` are `open_agent` and `close_agent`.
pub const KIND_ALIASES: &[(&str, &str, &str)] = &[
    ("list", "sessions", "agent_sessions"),
    ("list", "cloud_tabs", "cloud_agents"),
    ("cloud", "open_tab", "open_agent"),
    ("cloud", "close_tab", "close_agent"),
];

/// Reads a call's old argument and kind names as the new ones
/// ([`ARG_ALIASES`], [`KIND_ALIASES`]), before anything looks at the
/// arguments. Both names with the same value is one; with different
/// values it's refused, rather than guessed at.
pub fn old_names(tool: &str, args: &mut Value) -> Result<(), String> {
    let Some(o) = args.as_object_mut() else { return Ok(()) };
    for (_, old, new) in ARG_ALIASES.iter().filter(|(t, _, _)| *t == tool) {
        let Some(v) = o.remove(*old) else { continue };
        match o.get(*new) {
            None | Some(Value::Null) => {
                o.insert((*new).to_owned(), v);
            }
            Some(have) if *have == v || v.is_null() => {}
            Some(_) => {
                return Err(format!(
                    "{tool} takes {new} ({old} is its old name), and both were given with different values: give one"
                ));
            }
        }
    }
    if let Some(k) = o.get("kind").and_then(Value::as_str)
        && let Some((_, _, new)) = KIND_ALIASES.iter().find(|(t, old, _)| *t == tool && *old == k)
    {
        o.insert("kind".into(), json!(new));
    }
    for (_, wrong, right) in MISNAMED.iter().filter(|(t, _, _)| *t == tool) {
        if o.get(*wrong).is_some_and(|v| !v.is_null()) {
            return Err(format!(
                "{tool} has no {wrong}: one of a Cloud workspace's agent blocks is {right}, its pane number"
            ));
        }
    }
    Ok(())
}

fn managoat_kind(tool: &str, kind: &str) -> bool {
    matches!(
        (tool, kind),
        ("show", "managoat" | "fountain")
            | ("list", "managoat_agents" | "managoat_agent" | "managoat_conversations")
            | ("list", "fountain_agents" | "fountain_agent" | "fountain_conversations")
    )
}

/// Whether `start_agent`'s arguments ask for daemon-side Managoat (an
/// agent there, or a recipe run there), removed: refused, so it never
/// starts as something else here.
fn managoat_start(args: &Value) -> bool {
    let set = |k: &str| args.get(k).is_some_and(|v| !v.is_null());
    matches!(args["agent"].as_str(), Some("managoat" | "fountain"))
        || set("managoat_agent")
        || set("fountain_agent")
        || args["on"].as_str().is_some_and(|o| !matches!(o.trim(), "" | "here"))
}

/// A tool's schema without the arguments whose flag is off.
fn without_labs(tool: &str, schema: Schema, on: On) -> Schema {
    let args: Vec<&str> = UNLISTED_ARGS
        .iter()
        .filter(|(t, _, f)| *t == tool && !on.has(f))
        .flat_map(|(_, a, _)| a.iter().copied())
        .collect();
    if args.is_empty() {
        return schema;
    }
    let mut s = (*schema).clone();
    if let Some(props) = s.get_mut("properties").and_then(Value::as_object_mut) {
        props.retain(|name, _| !args.contains(&name.as_str()));
    }
    if let Some(needed) = s.get_mut("required").and_then(Value::as_array_mut) {
        needed.retain(|n| !n.as_str().is_some_and(|n| args.contains(&n)));
    }
    Arc::new(s)
}

/// The tools of the forge: a build without it (`forge` feature) lists none.
const FORGE_TOOLS: [&str; 3] = ["read_forge", "draft", "rerun_checks"];

/// Whether `tool`'s kind is the forge's (`show` a PR or an issue), which a
/// build without the forge doesn't list.
fn forge_kind(tool: &str, kind: &str) -> bool {
    tool == "show" && matches!(kind, "pr" | "issue")
}

/// Whether a grouped tool's kind is listed with the flags in `on`: its own
/// (`Op::FLAG`, for an operation's), or the table's.
fn listed_kind(on: On, tool: &str, kind: &Kind) -> bool {
    kind.flag.is_none_or(|f| on.has(f))
        && UNLISTED.iter().all(|(t, k, f)| (*t, *k) != (tool, kind.name) || on.has(f))
        && (crate::forges::built() || !forge_kind(tool, kind.name))
}

/// The tools `tools/list` shows: each one a stranger can't use needs its
/// flag, and so does each kind they can't use in the rest.
fn defs(on: On) -> Vec<Def> {
    all_defs()
        .into_iter()
        .filter(|d| d.flag.is_none_or(|f| on.has(f)))
        .filter(|d| crate::forges::built() || !FORGE_TOOLS.contains(&d.name))
        // M78: delegating is the agent catalog's.
        .filter(|d| on.has(flags::AGENT_DELEGATION) || d.name != "delegate")
        .map(|mut d| {
            let name = d.name;
            if let Args::Kinds { kinds, .. } = &mut d.args {
                kinds.retain(|k| listed_kind(on, name, k));
            }
            d
        })
        .collect()
}

/// The blocks `capabilities` offers with the flags in `on` (#229): a
/// terminal and an agent block, and each kind `show` lists, so a kind a
/// flag leaves out of `show` is left out here too.
pub(crate) fn block_offers(on: On) -> Vec<results::BlockOffer> {
    let first = |s: &str| s.split_once(". ").map_or(s, |(a, _)| a).trim_end_matches('.').to_owned() + ".";
    let mut out = vec![
        results::BlockOffer {
            kind: "terminal".into(),
            open: "run".into(),
            about: "A command in a terminal pane the user can watch and take over.".into(),
        },
        results::BlockOffer {
            kind: "agent".into(),
            open: "start_agent".into(),
            about: "An agent (Claude Code, Codex, any ACP agent) whose approvals and questions come to its block. \
                    permission_mode: Claude Code takes default, acceptEdits, plan and auto; Codex takes read-only and \
                    agent, and auto is its agent (Codex's own limits stay on)."
                .into(),
        },
        results::BlockOffer {
            kind: "chat".into(),
            open: "start_agent {chat: true}".into(),
            about: "A plain conversation with Claude: no tools, repo or shell.".into(),
        },
    ];
    let show = defs(on).into_iter().find(|d| d.name == "show");
    if let Some(Def { args: Args::Kinds { kinds, .. }, .. }) = show {
        out.extend(kinds.iter().map(|k| results::BlockOffer {
            kind: k.name.into(),
            open: format!("show {{kind: \"{}\"}}", k.name),
            about: first(k.description),
        }));
    }
    // #963: a Doc opens with its own tool, `new`.
    out.push(results::BlockOffer {
        kind: "doc".into(),
        open: "doc {kind: \"new\"}".into(),
        about: "A report, plan or write-up the user watches fill in, section by section.".into(),
    });
    out
}

/// Every tool there is, listed or not, with every kind.
fn all_defs() -> Vec<Def> {
    let mut defs = vec![
        Def {
            name: "run",
            title: "Run a command in a pane",
            description: "Run a command in a new terminal pane (a new tab, or a split). The command is typed into a shell, so the user can watch it, scroll it and take over, and it outlives this conversation. With wait, waits for it to finish (up to timeout) and returns its exit code and last lines; past the timeout it answers \"still running\": call wait.",
            args: Args::One(schema_for_type::<RunArgs>),
            read_only: false,
            destructive: true,
            idempotent: false,
            open_world: true,
            flag: None,
            output: Some(output_schema::<results::RunState>),
            human: line(
                "run a build, the tests or a dev server in a pane you can watch and take over",
                "Run the tests in a pane and tell me what fails.",
                Needs::Nothing,
            ),
        },
        Def {
            name: "send_input",
            title: "Type into a pane",
            description: "Type text (Enter after it unless enter is false) and/or press named keys (C-c, Up, Escape, ...) in a pane. To an agent block, text is its next prompt.",
            args: Args::One(schema_for_type::<SendArgs>),
            read_only: false,
            destructive: true,
            idempotent: false,
            open_world: false,
            flag: None,
            output: None,
            human: Human::In("run"),
        },
        Def {
            name: "attach",
            title: "Attach a file to a pane",
            description: "Put a file (a screenshot, an image, a log) into a pane: into a terminal, its path is pasted where a shell or an agent like claude reads it (whatever else is in front is refused unless force); to an agent block, it goes with text as its next prompt, an image as an image. Give a path on this host, or the file as base64 data.",
            args: Args::One(schema_for_type::<AttachArgs>),
            read_only: false,
            destructive: true,
            idempotent: false,
            open_world: false,
            flag: None,
            output: None,
            human: Human::In("run"),
        },
        Def {
            name: "read_output",
            title: "Read a pane's output",
            description: "A pane's output as text (escape sequences stripped): the latest, from an offset, or its last command's. Paged: pass next_offset back as offset for more. With screen: what it shows right now (for full-screen programs). On an agent block, format messages gives only what was said (prompts, its text, each tool call's name and a line), paged by message: pass next_offset as offset.",
            args: Args::One(schema_for_type::<ReadArgs>),
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            flag: None,
            output: None,
            human: Human::In("run"),
        },
        Def {
            name: "wait",
            title: "Wait for a pane",
            description: "Wait, blocking your turn (watch instead ends it and wakes you later), until a pane's command ends, its process exits, its output matches a pattern, or it's idle or asks for input (an agent's approval or question). An agent block that's idle comes back with turn: its last message and the work it left (branch, pushed, uncommitted files, commits since the turn began) and what it has spent. Or, instead of pane, one of a Cloud workspace's agent blocks (cloud_workspace and agent_block, its pane number there) until idle or needs_input. Or a run in Arugula cloud (run) until it ends. Or agent sessions in Arugula cloud (agent_session: ses_… ids) until done: when any of them finishes its turn (or waits on a person, or ends), with each finished one's branch, HEAD and whole last answer; call it again with the rest. Or pull requests on GitHub (pr: OWNER/REPO#N, its link or a PR block, one or several; until checks_done, checks_failed, ready (checks green and mergeable clean) or merged or closed): when any of them gets there, with one verdict each: checks counted by state, the failing ones' names, mergeable, whether it's in the merge queue, and who merged it; read from GitHub itself with the user's login, and a PR they can't see answers as one that doesn't exist. Or an event (event: a type watch's types lists, like issue.closed or agent.idle, with match: some of its match fields, like {\"issue\": \"#12\"} or {\"pane\": \"4\"}; no until): a short-lived watch, answered with the message that watch would send when one happens, or at once if it already has. This machine's own types need no account; pane.output.matched (match {\"pane\": \"4\", \"pattern\": \"ready\"}) answers with the first new line of the pane's output that the regex matches, never one already printed. Answers \"still running\" with the offset after timeout seconds (default 100): call it again.",
            args: Args::One(schema_for_type::<WaitArgs>),
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            flag: None,
            output: None,
            human: Human::In("run"),
        },
        Def {
            name: "delegate",
            title: "Delegate to a teammate's agent",
            description: "A task for an agent offered on this machine or another (your own, your team's, a teammate's), over A2A: send it, follow it, answer its questions, or cancel it.",
            args: Args::Kinds { kinds: table(DELEGATE), default: None },
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
            flag: None,
            output: None,
            human: line(
                "hand a task to an agent your team offers, on this machine or another",
                "Ask the team's release agent to cut a build of main.",
                Needs::Nothing,
            ),
        },
        Def {
            name: "list",
            title: "List panes and more",
            description: "What's here to work with, by kind (default panes).",
            args: Args::Kinds { kinds: table(LIST), default: Some("panes") },
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: true,
            flag: None,
            output: None,
            human: line(
                "tell you what's here: your panes, your Claude Code conversations, your devices",
                "What's running in my panes right now?",
                Needs::Nothing,
            ),
        },
        Def {
            name: "capabilities",
            title: "What Arugula offers here",
            description: "What this machine's Arugula offers you, to plan your work around: the blocks you can show the user (and the call that opens each), your tools, the Labs flags on, which forges the user is signed in to here (PR and issue blocks, and the drafts they send), whether Claude Code's hooks are live in your pane (your questions and permission prompts as cards on the phone and the swarm, follow-ups through arugula inbox), and whether this machine has joined Arugula cloud and which teams it knows.",
            args: Args::One(schema_for_type::<NoArgs>),
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            flag: None,
            output: Some(output_schema::<results::Capabilities>),
            human: Human::In("list"),
        },
        crate::mcp::ops::def::<ClosePane>(),
        Def {
            name: "history",
            title: "Command history and output",
            description: "What happened across panes (open and recently closed), newest first: commands with exit codes, directories, when, and who ran them, and answers and approvals with who gave them. Each has a kind (command, answer, agent or action: a forge action or an app prompt); filter by kind, failed (commands only), since/before (\"2d\", \"36h\"), cwd, a regex. kind output instead: lines of output across panes (and agents' transcripts) matching pattern, a regex, with the pane and command each came from (since and limit apply).",
            args: Args::One(schema_for_type::<HistoryArgs>),
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            flag: None,
            output: None,
            human: line(
                "find what happened before: commands, their output, who answered what",
                "Which commands failed in my terminals yesterday, and why?",
                Needs::Nothing,
            ),
        },
        Def {
            name: "show",
            title: "Show the user a block",
            description: "Show the user something as a block beside a pane (beside; default the caller's own pane), instead of describing it. kind says what.",
            args: Args::Kinds { kinds: registry::show_table(SHOW), default: None },
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
            flag: None,
            output: None,
            human: line(
                "show you things beside it: a dev server, its changes, a file, a pull request",
                "Start the dev server and show it to me beside you.",
                Needs::Nothing,
            ),
        },
        Def {
            name: "start_agent",
            title: "Start an agent",
            description: "Start an agent (Claude Code, Codex, any ACP agent) in an agent block with a prompt. Its approvals and questions come to the block; wait until needs_input, then agent_respond, or leave them for the user. When its turn ends (wait until idle), turn has its last message and the work it left; read_output has the whole transcript. With worktree {branch}, it works in a git worktree Arugula makes for it, which close removes only once nothing is lost.",
            args: Args::One(schema_for_type::<StartAgentArgs>),
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
            flag: None,
            output: Some(output_schema::<results::StartedAgent>),
            human: line(
                "start other agents beside it and look after them",
                "Start two agents on branches of their own, one per bug, and review what each did.",
                Needs::Nothing,
            ),
        },
        Def {
            name: "prompt_agent",
            title: "Prompt an agent and wait",
            description: "Give an agent (an agent block, or Claude Code or Codex in a terminal) a prompt and wait for its turn in one call: returns when the turn ends (done, with turn: the agent's last message and, in a git repo, the work it left: branch, pushed, uncommitted files, commits since the turn began, diffstat), when it asks for someone (needs_input, with the question: agent_respond answers it), or stalled with its screen's last lines if it shows no sign of work within a few seconds (no agent there, the prompt not submitted, the agent gone). An agent already waiting on an approval or question isn't typed at; its question comes back (pass answering to type the answer).",
            args: Args::One(schema_for_type::<PromptArgs>),
            read_only: false,
            destructive: true,
            idempotent: false,
            open_world: false,
            flag: None,
            output: None,
            human: Human::In("start_agent"),
        },
        Def {
            name: "agent_respond",
            title: "Answer an agent",
            description: "Allow or deny an agent's pending permission request, or answer or skip its pending question (as wait until needs_input showed it). Or restart an agent block that's stuck or stopped: the same block, on the same conversation.",
            args: Args::One(schema_for_type::<RespondArgs>),
            read_only: false,
            destructive: true,
            idempotent: false,
            open_world: false,
            flag: None,
            output: Some(output_schema::<results::PaneOnly>),
            human: Human::In("start_agent"),
        },
        Def {
            name: "read_forge",
            title: "Read a PR or issue block",
            description: "A PR or issue block's pull request or issue as text (header, body, checks, reviews, linked pull requests, timeline), what it waits on the user for, an issue's agent and its PR, and your drafts: each waiting, sent (with its link and who sent it) or dropped (and by whom). Or a native issue in Arugula cloud (block \"#N\" in the current project, or \"iss_…\"): it, its timeline and its newest comments.",
            args: Args::One(schema_for_type::<ReadForgeArgs>),
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: true,
            flag: None,
            output: Some(output_schema::<results::ForgeRead>),
            human: Human::In("draft"),
        },
        Def {
            name: "draft",
            title: "Draft a forge write",
            description: "Draft a write to a pull request or issue on a forge (GitHub, Forgejo, GitLab), by kind. Nothing reaches the forge in an agent's name: the draft waits on its block as a card the user (or an editor) edits and sends, or drops. Returns its draft id (a new issue: its block) at once; read_forge shows what became of it. Native issues in Arugula cloud aren't drafted: issue_write writes to them at once.",
            args: Args::Kinds { kinds: table(DRAFT), default: None },
            read_only: false,
            destructive: true,
            idempotent: false,
            open_world: true,
            flag: None,
            output: None,
            human: line(
                "read a pull request or issue and draft a comment, review or merge for you to send",
                "Look at my PR's failing checks and draft a reply to the review.",
                Needs::Forge,
            ),
        },
        Def {
            name: "rerun_checks",
            title: "Rerun a pull request's failed checks",
            description: "Rerun the failed jobs of each red GitHub Actions run on a pull request, at once, with the user's own gh login. Only a chief of staff's token may (one of the things it does alone, within its daily budget, and logged in its person's staff room); any other agent drafts it on the PR's block for the user to send.",
            args: Args::One(schema_for_type::<RerunChecksArgs>),
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
            flag: None,
            output: None,
            human: Human::In("draft"),
        },
        Def {
            name: "read_file",
            title: "Read a file",
            description: "A text file on this host or the machine a pane runs on, paged by byte offset.",
            args: Args::One(schema_for_type::<ReadFileArgs>),
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            flag: None,
            output: Some(output_schema::<results::FileRead>),
            human: Human::In("show"),
        },
        Def {
            name: "device_call",
            title: "Use a tool on the user's device",
            description: "Call a tool on one of the user's devices (list kind devices shows them): take a photo, where the phone is, and so on. The user sees each call on the device and allows or denies it there, so it can take a while; it waits up to timeout seconds (default 100). A photo comes back as a file path on this host. If the device isn't connected, it's woken with a notification first.",
            args: Args::One(schema_for_type::<DeviceCallArgs>),
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
            flag: None,
            output: Some(output_schema::<results::DeviceCalled>),
            human: line(
                "use your phone: take a photo, say where it is",
                "Take a photo of the whiteboard with my phone.",
                Needs::Nothing,
            ),
        },
        crate::mcp::ops::def::<FeedbackSend>(),
    ];
    // A feature crate's, where each says (#232).
    crate::mcp::registry::add(&mut defs);
    defs
}

/// A grouped tool's schema: `kind`, then every kind's arguments. One that
/// several kinds take has one entry, its description saying which kind
/// means what; what each kind needs is in the tool's description
/// ([`kinds_text`]), since a flat schema can't say it.
fn grouped_schema(kinds: &[&Kind], default: Option<&str>) -> Schema {
    let mut kind = json!({
        "type": "string",
        "enum": kinds.iter().map(|k| k.name).collect::<Vec<_>>(),
        "description": "Which one (see the tool's description).",
    });
    if let Some(d) = default {
        kind["default"] = json!(d);
    }
    let mut props = serde_json::Map::new();
    props.insert("kind".into(), kind);
    let mut defs = serde_json::Map::new();
    // Each argument's descriptions, with the kinds that give each one, in
    // the order the kinds name them.
    let mut said: Vec<(String, Said)> = Vec::new();
    for k in kinds {
        let s = (k.schema)();
        for (name, p) in s.get("properties").and_then(Value::as_object).into_iter().flatten() {
            let mut p = p.clone();
            let what = p.as_object_mut().and_then(|o| o.remove("description"));
            let what = what.and_then(|w| w.as_str().map(str::to_owned)).unwrap_or_default();
            match props.get(name) {
                None => {
                    props.insert(name.clone(), p);
                }
                Some(was) if was == &p => {}
                // The same argument, optional for one kind and needed by
                // another: the schema that allows null.
                Some(was) if covers(&p, was) => {
                    props.insert(name.clone(), p);
                }
                Some(was) if covers(was, &p) => {}
                // Different things in different kinds, like watch's after
                // (a number for events, a cursor for digest, #1985): either,
                // so a client that checks the schema can send each.
                Some(was) => {
                    let mut either = match was.get("anyOf").and_then(Value::as_array) {
                        Some(a) if was.as_object().is_some_and(|o| o.len() == 1) => a.clone(),
                        _ => vec![was.clone()],
                    };
                    either.push(p);
                    props.insert(name.clone(), json!({ "anyOf": either }));
                }
            }
            let at = match said.iter().position(|(n, _)| n == name) {
                Some(i) => i,
                None => {
                    said.push((name.clone(), Vec::new()));
                    said.len() - 1
                }
            };
            match said[at].1.iter_mut().find(|(w, _)| *w == what) {
                Some((_, ks)) => ks.push(k.name),
                None => said[at].1.push((what, vec![k.name])),
            }
        }
        for (name, d) in s.get("$defs").and_then(Value::as_object).into_iter().flatten() {
            defs.entry(name.clone()).or_insert_with(|| d.clone());
        }
    }
    for (name, whats) in said {
        let whats: Vec<(String, Vec<&str>)> = whats.into_iter().filter(|(w, _)| !w.is_empty()).collect();
        let text = match whats.as_slice() {
            [] => continue,
            [(w, ks)] if ks.len() == kinds.len() => w.clone(),
            _ => whats.iter().map(|(w, ks)| format!("{}: {w}", ks.join(", "))).collect::<Vec<_>>().join(" "),
        };
        if let Some(o) = props.get_mut(&name).and_then(Value::as_object_mut) {
            o.insert("description".into(), json!(text));
        }
    }
    let mut out = serde_json::Map::new();
    out.insert("$schema".into(), json!("https://json-schema.org/draft/2020-12/schema"));
    out.insert("type".into(), json!("object"));
    out.insert("properties".into(), Value::Object(props));
    if default.is_none() {
        out.insert("required".into(), json!(["kind"]));
    }
    if !defs.is_empty() {
        out.insert("$defs".into(), Value::Object(defs));
    }
    Arc::new(out)
}

/// An argument's descriptions in a group, each with the kinds that give it.
type Said<'a> = Vec<(String, Vec<&'a str>)>;

/// What an argument's schema lets through, coarsely: its JSON types and the
/// `$ref`s it names, or `any` for a schema that says neither.
fn shapes(p: &Value) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    match p.get("type") {
        Some(Value::String(t)) => {
            out.insert(t.clone());
        }
        Some(Value::Array(ts)) => out.extend(ts.iter().filter_map(Value::as_str).map(str::to_owned)),
        _ => {}
    }
    if let Some(r) = p.get("$ref").and_then(Value::as_str) {
        out.insert(r.to_owned());
    }
    for k in ["anyOf", "oneOf"] {
        out.extend(p.get(k).and_then(Value::as_array).into_iter().flatten().flat_map(shapes));
    }
    if out.is_empty() {
        out.insert("any".into());
    }
    out
}

/// Whether everything `b` lets through, `a` does too.
fn covers(a: &Value, b: &Value) -> bool {
    let a = shapes(a);
    a.contains("any") || a.is_superset(&shapes(b))
}

/// A kind's arguments as its line in the tool's description shows them,
/// the ones it needs first: `port, beside?, path?`.
fn kind_args(k: &Kind) -> Vec<String> {
    let s = (k.schema)();
    let needed: Vec<&str> =
        s.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let (mut first, mut then) = (Vec::new(), Vec::new());
    for (n, _) in s.get("properties").and_then(Value::as_object).into_iter().flatten() {
        match needed.contains(&n.as_str()) {
            true => first.push(n.clone()),
            false => then.push(format!("{n}?")),
        }
    }
    first.extend(then);
    first
}

/// A grouped tool's description: its own, then a line per kind with what
/// it takes.
fn kinds_text(lead: &str, kinds: &[&Kind], default: Option<&str>) -> String {
    let mut text = lead.to_owned();
    for k in kinds {
        let args = kind_args(k);
        let dflt = if default == Some(k.name) { " (the default)" } else { "" };
        let args = if args.is_empty() { String::new() } else { format!(" {{{}}}", args.join(", ")) };
        text.push_str(&format!("\n- {}{dflt}{args}: {}", k.name, k.description));
    }
    text
}

#[derive(Deserialize, JsonSchema)]
pub struct DeviceCallArgs {
    /// The tool's name, from list kind devices.
    pub tool: String,
    /// Its arguments.
    #[serde(default)]
    pub args: Option<Value>,
    /// Which device: its id or part of its name. Optional when there's one.
    #[serde(default)]
    pub device: Option<String>,
    /// Seconds to wait for the answer, including waking the device
    /// (default 100, at most 3600).
    #[serde(default)]
    pub timeout: Option<f64>,
}

/// The tools `tools/list` shows with the flags in `on`, where `feedback`
/// says whether this machine's agents may send feedback (#1216): off, the
/// `feedback` tool isn't listed.
fn shown(on: On, feedback: bool) -> impl Iterator<Item = Def> {
    defs(on).into_iter().filter(move |d| feedback || d.name != crate::feedback::TOOL)
}

/// The tools `scope` may call, with the flags in `on` (and `feedback`, as
/// [`shown`] says).
pub fn list(scope: Scope, on: On, feedback: bool) -> Vec<Tool> {
    shown(on, feedback)
        .filter(|d| scope != Scope::Read || d.read_only)
        .map(|d| {
            let (description, schema) = match &d.args {
                Args::One(schema) => (d.description.to_owned(), without_labs(d.name, schema(), on)),
                Args::Kinds { kinds, default } => {
                    (kinds_text(d.description, kinds, *default), grouped_schema(kinds, *default))
                }
            };
            // M184: the machine tools reach a hosted workspace's machine too.
            let schema = super::hosted::with_workspace(d.name, schema);
            let tool = Tool::new(d.name, description, schema).with_title(d.title).with_annotations(
                ToolAnnotations::with_title(d.title)
                    .read_only(d.read_only)
                    .destructive(d.destructive)
                    .idempotent(d.idempotent)
                    .open_world(d.open_world),
            );
            match d.output {
                Some(output) => tool.with_raw_output_schema(output()),
                None => tool,
            }
        })
        .collect()
}

/// What `tools/list` shows `scope` with the flags in `on`, by name: each
/// tool, and `tool:kind` for each kind of a grouped one, sorted. A session
/// is up to date while this is what it was last given (#370).
pub fn listed_names(scope: Scope, on: On, feedback: bool) -> Vec<String> {
    let mut out = Vec::new();
    for d in shown(on, feedback).filter(|d| scope != Scope::Read || d.read_only) {
        out.push(d.name.to_owned());
        if let Args::Kinds { kinds, .. } = &d.args {
            out.extend(kinds.iter().map(|k| format!("{}:{}", d.name, k.name)));
        }
    }
    out.sort();
    out
}

/// What a call reaches: its tool, the kind it picks for a grouped one, and
/// its arguments without the kind.
/// Every kind answers, listed or not; `on` only says which ones an error
/// names.
/// Whether a call to `name` reaches Arugula cloud, and nothing else that
/// takes long, and if so whether it changes things: such a call answers
/// within [`AGENT_LIMIT`](arugulad_base::control::AGENT_LIMIT) all told,
/// its calls to control together (Arugula #2412). A file's upload or
/// download isn't: it takes as long as the file does. A team Doc's (`pdc_`)
/// `open`, `read` and `rename` reach control (Arugula #2415); one named by
/// its block (`fill`, `add_section`, `rename %N`) is bound by the `doc`
/// tool, which knows whether the block is a team Doc.
fn control_bound(name: &str, args: &Value) -> Option<bool> {
    let mut args = args.clone();
    old_names(name, &mut args).ok()?;
    let kind = args.get("kind").and_then(Value::as_str);
    let given = |k: &str| match &args[k] {
        Value::Null => false,
        Value::String(s) => !s.trim().is_empty(),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    };
    let reads = matches!(kind, Some("list" | "read" | "types" | "events" | "get"));
    match name {
        "read_thread" if given("file") => None,
        "post_thread" if given("files") => None,
        "read_thread" | "search_threads" | "board_read" | "forge_read" | "read_invite" | "read_cloud"
        | "read_deploy" | "read_run" => Some(false),
        "post_thread" | "board_write" | "issue_write" | "tracker_write" | "todo" | "ask_approval" | "link"
        | "invite_person" | "watch" => Some(!reads),
        "doc" if kind == Some("new") => Some(true),
        "doc" if args["doc"].as_str().is_some_and(|d| d.trim().starts_with("pdc_")) => match kind {
            Some("open" | "read") => Some(false),
            Some("rename") => Some(true),
            _ => None,
        },
        _ => None,
    }
}

fn route(name: &str, mut args: Value, on: On) -> Result<(Def, Option<&'static str>, Value), String> {
    old_names(name, &mut args)?;
    let def = all_defs().into_iter().find(|d| d.name == name).ok_or_else(|| format!("no tool {name}"))?;
    let kind = match &def.args {
        Args::One(_) => None,
        Args::Kinds { kinds, default } => {
            let shown: Vec<&str> = kinds.iter().filter(|k| listed_kind(on, def.name, k)).map(|k| k.name).collect();
            Some(pick_kind(def.name, kinds, &shown, *default, &mut args)?)
        }
    };
    Ok((def, kind, args))
}

/// A grouped tool's call: the kind it names (or the default), taken out
/// of `args`, which must then be arguments that kind takes. `shown`: the
/// kinds an error names.
fn pick_kind(
    tool: &str,
    kinds: &[&Kind],
    shown: &[&str],
    default: Option<&'static str>,
    args: &mut Value,
) -> Result<&'static str, String> {
    let names = || shown.join(", ");
    let given = args.as_object_mut().and_then(|o| o.remove("kind"));
    let name = match &given {
        Some(Value::String(s)) => s.as_str(),
        Some(v) => return Err(format!("{tool}'s kind is a string, one of {}; not {v}", names())),
        None => default.ok_or_else(|| format!("{tool} needs a kind: one of {}", names()))?,
    };
    if managoat_kind(tool, name) {
        return Err(crate::agent::defs::CLOUD_MIGRATION.into());
    }
    let k = kinds
        .iter()
        .find(|k| k.name == name)
        .ok_or_else(|| format!("{tool} has no kind {name:?}: it's one of {}", names()))?;
    let takes = kind_args(k);
    for key in args.as_object().into_iter().flatten().map(|(n, _)| n) {
        if !takes.iter().any(|t| t.trim_end_matches('?') == key) {
            // A guessed name for the agent block (Arugula #668): say its name.
            if key == "agent" && takes.iter().any(|t| t == "agent_block") {
                return Err(format!(
                    "{tool} kind {} has no agent: one of a Cloud workspace's agent blocks is agent_block, its pane number",
                    k.name
                ));
            }
            let takes = match takes.is_empty() {
                true => "it takes nothing else".to_owned(),
                false => format!("it takes {}", takes.join(", ")),
            };
            return Err(format!("{key} isn't an argument of {tool} kind {}: {takes}", k.name));
        }
    }
    Ok(k.name)
}

/// A result, with the `summary` sentence in it.
/// Whether `tool` only reads (a read-only token may call it).
pub(crate) fn read_only_tool(tool: &str) -> bool {
    all_defs().into_iter().find(|d| d.name == tool).is_some_and(|d| d.read_only)
}

impl ToolCall<'_, '_> {
    /// A tool's call. An agent block that is a character's makes its calls
    /// to control as that character (Arugula #1910): its block is known by
    /// its own MCP token, never by a header.
    pub async fn dispatch(&self, name: &str, args: Value) -> CallToolResult {
        use arugulad_base::acting::{as_character, with_talker};
        use arugulad_base::control::{agent_call, agent_limit};
        let bound = control_bound(name, &args);
        let call = async {
            let (who, talker) = self.acting().await;
            Box::pin(as_character(who, with_talker(talker, self.dispatch_as(name, args)))).await
        };
        match bound {
            None => call.await,
            Some(write) => agent_call(agent_limit(), write, call)
                .await
                .unwrap_or_else(|e| CallToolResult::error(vec![ContentBlock::text(e)])),
        }
    }

    /// The character this call's agent block is, with its row: what its
    /// calls to control carry the credential of. A legacy name, with no
    /// row, makes its calls as the machine, and has only the character a
    /// call brought it on as, whose talker's posts are its own (Arugula
    /// #2236).
    async fn acting(&self) -> (Option<arugulad_base::acting::Acting>, Option<String>) {
        let Some(block) = self.caller.scope.block() else { return (None, None) };
        let Some(c) = arugulad_base::characters::of_block(self.app, block).await else { return (None, None) };
        match c.row {
            Some((character, zone)) => {
                (Some(arugulad_base::acting::Acting { character, zone, session: c.session, call: None }), None)
            }
            None => (None, self.app.characters.talker(&c.session)),
        }
    }

    async fn dispatch_as(&self, name: &str, mut args: Value) -> CallToolResult {
        let fail = |e: String| CallToolResult::error(vec![ContentBlock::text(e)]);
        // An old name of an argument or a kind is the new one (#668),
        // before anything reads the arguments.
        if let Err(e) = old_names(name, &mut args) {
            return fail(e);
        }
        // An agent a guest stands behind: its tab's tools only, before
        // anything runs or is forwarded (`guests.rs`).
        if let Some(why) = self.guests_refusal(name, &args).await {
            return fail(why);
        }
        // M184: on a hosted workspace's machine instead.
        if let Some(w) = super::hosted::take_workspace(name, &mut args) {
            return match w {
                Ok(w) => match self.on_workspace(name, &w, args).await {
                    Ok(v) => CallToolResult::structured(v),
                    Err(e) => fail(e),
                },
                Err(e) => fail(e),
            };
        }
        let on = flags::on(self.app.control.state_dir());
        let (def, kind, args) = match route(name, args, on) {
            Ok(r) => r,
            Err(e) => return fail(e),
        };
        let name = def.name;
        if self.caller.scope == Scope::Read && !def.read_only {
            return fail(format!("this token may only read; {name} changes things (ask for a full token)"));
        }
        let out = match (name, kind) {
            ("run", _) => match parse(args) {
                Ok(a) => self.run(a).await,
                Err(e) => Err(e),
            },
            ("send_input", _) => match parse(args) {
                Ok(a) => self.send_input(a).await,
                Err(e) => Err(e),
            },
            ("attach", _) => match parse(args) {
                Ok(a) => self.attach(a).await,
                Err(e) => Err(e),
            },
            ("read_output", _) => match parse(args) {
                Ok(a) => self.read_output(a).await,
                Err(e) => Err(e),
            },
            ("rerun_checks", _) => match parse(args) {
                Ok(a) => self.rerun_checks(a).await,
                Err(e) => Err(e),
            },
            ("device_call", _) => match parse(args) {
                Ok(a) => self.device_call(a).await,
                Err(e) => Err(e),
            },
            ("wait", _) => match parse(args) {
                Ok(a) => self.wait(a).await,
                Err(e) => Err(e),
            },
            ("close", _) => self.close(args).await,
            (crate::feedback::TOOL, _) => crate::mcp::ops::call::<FeedbackSend>(self, args).await,
            ("history", _) => match parse(args) {
                Ok(a) => self.history_or_output(a).await,
                Err(e) => Err(e),
            },
            // M44's as_fountain (a Managoat agent worn here) was retired:
            // said, not ignored into a plain Claude Code.
            ("start_agent", _) if args.get("as_fountain").is_some_and(|v| !v.is_null()) => {
                Err(crate::agent::defs::AS_MANAGOAT_GONE.into())
            }
            // Daemon-side Managoat was removed: an agent on Managoat (or a
            // recipe run there) is refused, not started here instead.
            ("start_agent", _) if managoat_start(&args) => Err(crate::agent::defs::CLOUD_MIGRATION.into()),
            ("start_agent", _) => match parse(args) {
                Ok(a) => self.start_agent(a).await,
                Err(e) => Err(e),
            },
            ("prompt_agent", _) => match parse(args) {
                Ok(a) => self.prompt_agent(a).await,
                Err(e) => Err(e),
            },
            ("agent_respond", _) => match parse(args) {
                Ok(a) => self.respond(a).await,
                Err(e) => Err(e),
            },
            ("read_file", _) => match parse(args) {
                Ok(a) => self.read_file(a).await,
                Err(e) => Err(e),
            },
            ("read_forge", _) => match parse(args) {
                Ok(a) => self.read_forge(a).await,
                Err(e) => Err(e),
            },
            ("capabilities", _) => match parse::<NoArgs>(args) {
                Ok(_) => self.capabilities().await,
                Err(e) => Err(e),
            },
            // list
            ("list", Some("panes")) => self.with_spend(crate::mcp::ops::call::<ListPanes>(self, args).await).await,
            ("list", Some("devices")) => self.list_devices(),
            ("delegate", Some(kind @ ("send" | "get" | "answer" | "cancel" | "review" | "apply"))) => match parse(args)
            {
                Ok(a) => self.delegate(kind, a).await,
                Err(e) => Err(e),
            },
            ("list", Some("agents")) => match parse(args) {
                Ok(a) => self.team_agents(a).await,
                Err(e) => Err(e),
            },
            // show
            ("show", Some(k)) => self.show(k, args).await,
            // draft
            ("draft", Some("comment")) => match parse::<CommentArgs>(args) {
                Ok(a) => self.pr_write(&a.block, Write::Comment { body: a.body }).await,
                Err(e) => Err(e),
            },
            ("draft", Some("review")) => match parse::<PrReviewArgs>(args) {
                Ok(a) => {
                    let event = match a.event {
                        PrReviewEvent::Approve => ReviewEvent::Approve,
                        PrReviewEvent::RequestChanges => ReviewEvent::RequestChanges,
                        PrReviewEvent::Comment => ReviewEvent::Comment,
                    };
                    match line_comments(a.line_comments) {
                        Ok(comments) => {
                            self.pr_write(&a.block, Write::Review { event, body: a.body, comments, commit: None }).await
                        }
                        Err(e) => Err(e),
                    }
                }
                Err(e) => Err(e),
            },
            ("draft", Some("merge")) => match parse::<PrMergeArgs>(args) {
                Ok(a) => self.pr_write(&a.block, Write::Merge { style: a.style }).await,
                Err(e) => Err(e),
            },
            ("draft", Some("hold")) => match parse::<PrHoldArgs>(args) {
                Ok(a) => self.pr_hold(&a.block, a.reason).await,
                Err(e) => Err(e),
            },
            ("draft", Some("release")) => match parse::<PrReleaseArgs>(args) {
                Ok(a) => self.pr_release(&a.block).await,
                Err(e) => Err(e),
            },
            ("draft", Some("issue")) => match parse::<IssueNewArgs>(args) {
                Ok(IssueNewArgs { block: Some(block), title, body, .. }) => {
                    self.redraft_issue(&block, title, body.unwrap_or_default()).await
                }
                Ok(a) => {
                    let c = ForgeOpen {
                        issue: Some("new".into()),
                        title: Some(a.title),
                        body: Some(a.body.unwrap_or_default()),
                        repo: a.repo,
                        by: Some(self.by()),
                        agent: Some(true),
                        pane: self.own_pane(),
                        ..Default::default()
                    };
                    self.open_forge(c, a.dir, a.beside).await
                }
                Err(e) => Err(e),
            },
            // A feature crate's (#232).
            (_, kind) => match crate::mcp::registry::run_of(name, kind) {
                Some(run) => run(self, kind, args).await,
                None => match kind {
                    Some(k) => Err(format!("{name} kind {k} isn't wired up")),
                    None => Err(format!("no tool {name}")),
                },
            },
        };
        match out {
            Ok(v) => CallToolResult::structured(v),
            Err(e) => fail(e),
        }
    }

    /// Why this caller may not make this call, when it's an agent a guest
    /// stands behind and the call acts as this machine's owner.
    async fn guests_refusal(&self, name: &str, args: &Value) -> Option<String> {
        let me = self.me()?;
        let why = guests::refusal(name, args, flags::on(self.app.control.state_dir()))?;
        self.app.mux.api(|r| Api::GuestBehind(me, r)).await.flatten()?;
        Some(why)
    }

    fn list_devices(&self) -> Out {
        let devices = self.app.hands.list();
        let summary = match devices.len() {
            0 => "No device lends tools here yet.".to_owned(),
            n => format!(
                "{n} device(s): {}",
                devices.iter().map(|d| d["name"].as_str().unwrap_or("?")).collect::<Vec<_>>().join(", ")
            ),
        };
        done(summary, results::Devices { devices })
    }

    /// `history`: its entries, or with kind output, lines of output
    /// (search before #349). Each takes its own arguments.
    async fn history_or_output(&self, a: HistoryArgs) -> Out {
        if a.kind.as_deref() != Some("output") {
            if a.pattern.is_some() {
                return Err("pattern goes with kind output (lines of output); match filters command lines".into());
            }
            return self.history(a).await;
        }
        let others = [
            ("failed", a.failed),
            ("before", a.before.is_some()),
            ("cwd", a.cwd.is_some()),
            ("match", a.matching.is_some()),
            ("pane", a.pane.is_some()),
        ];
        if let Some((key, _)) = others.iter().find(|(_, set)| *set) {
            return Err(format!("{key} isn't an argument of history kind output: it takes pattern, since?, limit?"));
        }
        let pattern = a.pattern.ok_or("history kind output needs a pattern: a regex for the lines to find")?;
        self.search(SearchArgs { pattern, since: a.since, limit: a.limit }).await
    }

    /// The block whose token this is.
    async fn device_call(&self, a: DeviceCallArgs) -> Out {
        let from = format!("{} on {}", self.client, self.app.hosts.name());
        let call = self.app.hands.call(
            &self.app.control,
            a.device.as_deref(),
            &a.tool,
            a.args.unwrap_or_else(|| json!({})),
            &from,
        );
        let limit = Call::limit(a.timeout);
        let Some(r) = self.waiting(&format!("waiting for the device ({})", a.tool), limit, call).await else {
            return Err(format!("no answer from the device within {}s", limit.as_secs()));
        };
        let c = r?;
        let woke = c.woke_ms.map_or(String::new(), |ms| format!(" (woken: back in {:.1}s)", ms as f64 / 1000.0));
        done(
            format!("{} answered {}{woke}", c.name, a.tool),
            results::DeviceCalled {
                device: c.device,
                name: c.name,
                result: c.result,
                woke_ms: c.woke_ms,
                answer_ms: c.answer_ms,
            },
        )
    }

    /// `run`'s `split`: a pane, or "self" for the caller's own.
    fn split_pane(&self, split: Option<&PaneArg>) -> Result<Option<PaneId>, String> {
        match split {
            Some(PaneArg::Name(s)) if s.trim().eq_ignore_ascii_case("self") => self.own_pane().map(Some).ok_or_else(|| {
                "split \"self\": this caller has no pane of its own (run arugula mcp inside an Arugula pane, or give a pane number)".into()
            }),
            other => other.map(PaneArg::id).transpose(),
        }
    }

    /// #379: the `CLAUDE_CONFIG_DIR` the stdio bridge sent for its client.
    fn claude_config_dir(&self) -> Option<String> {
        let parts = self.ctx.as_ref()?.extensions.get::<axum::http::request::Parts>()?;
        let d = parts.headers.get("arugula-claude-config-dir")?.to_str().ok()?.trim();
        (!d.is_empty()).then(|| d.to_owned())
    }

    /// An agent in a VM of its own (#59) works on that machine: the first
    /// time it starts something there, its machine becomes its tab's (as
    /// "Share machine with tab" does), so what it starts can join it and
    /// the machine stays while they do. Nothing for other callers, or when
    /// the machine isn't the agent's own.
    async fn share_my_machine(&self) {
        let Some(me) = self.me() else { return };
        let _ = self.app.mux.api(|r| Api::ShareMachine(me, r)).await;
    }

    /// The end of a pane's output stream now.
    async fn end_of(&self, pane: PaneId) -> u64 {
        match self.app.mux.api(|r| Api::Pane(pane, r)).await.flatten() {
            Some(p) => p.status().end,
            None => PaneLog::open(self.app.mux.store.pane_dir(pane)).map(|l| l.end()).unwrap_or(0),
        }
    }

    /// The last lines of a pane's output between two offsets.
    fn last_lines(&self, pane: PaneId, from: u64, to: Option<u64>) -> String {
        let Ok(log) = PaneLog::open(self.app.mux.store.pane_dir(pane)) else { return String::new() };
        let to = to.unwrap_or(log.end());
        let from = from.max(to.saturating_sub(64 * 1024));
        let Ok((start, bytes)) = log.read_range(from, (to.saturating_sub(from)) as usize) else { return String::new() };
        let _ = start;
        let text = strip(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        let tail = lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n");
        cap_tail(&tail, 4_000)
    }

    /// `run`'s `project` and `issue`, for its session's work: the project's
    /// id (`personal` is the owner's), and the native issue as `#N` in it.
    /// An `iss_…` names its project; a `#N` is in the one named, else the
    /// current project.
    async fn session_work_of(
        &self,
        project: Option<&str>,
        issue: Option<&str>,
    ) -> Result<(Option<String>, Option<String>), String> {
        let nonempty = |s: Option<&str>| s.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let (project, issue) = (nonempty(project), nonempty(issue));
        if project.is_none() && issue.is_none() {
            return Ok((None, None));
        }
        let issue = issue.map(|i| arugulad_base::mcp::issues::native(&i).map(|_| i)).transpose()?;
        if let Some(i) = issue.as_ref().filter(|i| i.starts_with("iss_")) {
            let (p, n) = arugulad_base::board_attach::issue_project(self.app, i, None)
                .await?
                .ok_or_else(|| format!("issue {i}: Arugula cloud named no project"))?;
            if let Some(named) = project.as_deref()
                && self.current_project(Some(named)).await? != p
            {
                return Err(format!("issue {i} is in {p}, not {named}"));
            }
            return Ok((Some(p), Some(n)));
        }
        Ok((Some(self.current_project(project.as_deref()).await?), issue))
    }

    // ------------------------------------------------------------ tools
    async fn run(&self, a: RunArgs) -> Out {
        if a.command.as_deref().is_some_and(|c| c.trim().is_empty()) {
            return Err("the command is empty".into());
        }
        let policy = match a.policy.as_deref() {
            None | Some("shell") => None,
            Some("none") => Some(Policy::None),
            Some("rerun") => Some(Policy::Rerun { confirm: false }),
            Some("rerun-ask") => Some(Policy::Rerun { confirm: true }),
            Some(p) => return Err(format!("policy {p}: shell, none, rerun or rerun-ask")),
        };
        let mut req = RunRequest { cwd: a.cwd.clone(), policy, ..Default::default() };
        (req.project, req.issue) = self.session_work_of(a.project.as_deref(), a.issue.as_deref()).await?;
        match self.me() {
            Some(me) => {
                if req.project.is_some() {
                    return Err(
                        "this agent's token can't put its session on a card: run with no project or issue".into()
                    );
                }
                if a.vm || a.vm_tab || a.machine.is_some() || a.session.is_some() {
                    return Err("this agent's token reaches its own tab only: run splits a pane there (no vm, vm_tab, machine or session)".into());
                }
                let split = self.split_pane(a.split.as_ref())?.unwrap_or(me);
                let p = self.readable(split).await?;
                if p.info.host.is_some() {
                    self.share_my_machine().await;
                }
                req.split = Some(split);
                // On the tab's machine, in a VM tab.
                req.join = p.info.host.is_some();
                req.from_pane = Some(split);
            }
            None => {
                req.split = self.split_pane(a.split.as_ref())?;
                req.join = a.join;
                req.vm = a.vm;
                req.vm_tab = a.vm_tab;
                req.image = a.image.clone();
                req.sandbox = a.machine.clone();
                req.session = a.session.clone();
                req.from_pane = req.split;
            }
        }
        confine(self.on_machine().await?, run_lands_on_machine(&req))?;
        let on_vm = a.vm || a.vm_tab || a.machine.is_some() || req.join;
        let pane = match self.app.mux.api(|r| Api::Run(req, r)).await {
            Some(Ok(p)) => p,
            Some(Err(e)) => return Err(e),
            None => return Err("the daemon is shutting down".into()),
        };
        self.started(pane).await;
        let limit = Call::limit(a.timeout);
        let start = Instant::now();
        let place = self.place(pane).await;
        let Some(command) = a.command else {
            return done(format!("Opened a shell in %{pane} ({place})"), RunState::Started { pane });
        };
        // The shell's first prompt (a VM takes a while), then the command.
        let mux = self.app.mux.clone();
        let ready = self
            .waiting(
                if on_vm { "starting the machine" } else { "starting the shell" },
                if on_vm { Duration::from_secs(300) } else { Duration::from_secs(20) },
                async move {
                    loop {
                        if let Some(p) = mux.api(|r| Api::Pane(pane, r)).await.flatten() {
                            let st = p.status();
                            if st.at_prompt || st.exited.is_some() {
                                return st.exited;
                            }
                        }
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                },
            )
            .await;
        if let Some(Some(code)) = ready {
            return Err(format!("%{pane}'s shell ended (exit {code:?}) before the command could be typed"));
        }
        let Some(p) = self.app.mux.api(|r| Api::Pane(pane, r)).await.flatten() else {
            return Err(self.gone(pane).await);
        };
        // Whatever ends after this is the command's.
        p.mark_input();
        let mut line = command.clone().into_bytes();
        line.push(b'\r');
        self.app.mux.send(crate::mux::Cmd::Api(Api::InputBy(pane, line, self.by())));
        if !a.wait {
            return done(
                format!(
                    "Started `{}` in %{pane} ({place}). Follow it with wait (until command_end) or read_output.",
                    one_line(&command, 80)
                ),
                RunState::Started { pane },
            );
        }
        let left = limit.saturating_sub(start.elapsed());
        self.wait_command(pane, left, &command).await
    }

    /// Where a pane is, in words.
    async fn place(&self, pane: PaneId) -> String {
        let panes = self.panes().await;
        match panes.iter().find(|p| p.info.id == pane) {
            Some(p) => {
                let tab = p.tab_name.clone().unwrap_or_else(|| format!("tab {}", p.tab));
                match p.info.host {
                    Some(m) => format!("{tab} in {}, on machine m{m}", p.session_name),
                    None => format!("{tab} in {}", p.session_name),
                }
            }
            None => "closing".into(),
        }
    }

    async fn wait_command(&self, pane: PaneId, limit: Duration, what: &str) -> Out {
        let app = self.app.clone();
        let r = self
            .waiting(&format!("`{}` running", one_line(what, 40)), limit, async move {
                crate::api::wait_until(&app, pane, "command-end", None).await
            })
            .await;
        match r {
            Some(Ok(r)) => self.waited(pane, r).await,
            Some(Err(e)) => Err(e),
            None => self.still_running(pane, limit).await,
        }
    }

    /// Nothing yet: what it's doing, and where to pick up. `until`: what
    /// was waited for, when it isn't a command ending.
    async fn still_running(&self, pane: PaneId, waited: Duration) -> Out {
        self.not_yet(pane, waited, None).await
    }

    async fn not_yet(&self, pane: PaneId, waited: Duration, until: Option<&str>) -> Out {
        let p = self.app.mux.api(|r| Api::Pane(pane, r)).await.flatten();
        let status = p.map(|p| p.status());
        let current = status.as_ref().and_then(|s| s.current.clone());
        let tail = self.block_tail(pane).await;
        let end = self.end_of(pane).await;
        let from = current.as_ref().map(|c| c.start).unwrap_or(end.saturating_sub(4096));
        let what = current
            .as_ref()
            .and_then(|c| c.text.clone())
            .map(|t| format!(" `{}`", one_line(&t, 60)))
            .unwrap_or_default();
        let secs = waited.as_secs();
        let then = format!("call wait again (or read_output with offset {end} for what's new)");
        let summary = match (until, current.is_some()) {
            (None, true) => format!("%{pane} is still running{what} after {secs}s: {then}"),
            (u, _) => format!("%{pane}: no {} yet after {secs}s: {then}", u.unwrap_or("command end")),
        };
        done(
            summary,
            RunState::StillRunning {
                pane,
                command: current.and_then(|c| c.text),
                next_offset: end,
                last_lines: tail.unwrap_or_else(|| self.last_lines(pane, from, None)),
            },
        )
    }

    /// `prompt_agent` at its limit (#1455). A prompt still queued behind
    /// the turn says so, and when the turn last showed anything: one quiet
    /// for long may be stuck, not busy.
    async fn turn_not_yet(&self, pane: PaneId, waited: Duration) -> Out {
        let mut out = self.not_yet(pane, waited, Some("end of its turn")).await?;
        let Some(b) = self.app.mux.api(|r| Api::Block(pane, r)).await.flatten() else { return Ok(out) };
        let s = b.state();
        let queued = s["queued"].as_array().map_or(0, Vec::len);
        if queued == 0 {
            return Ok(out);
        }
        let waiting = if queued == 1 { "queued".to_owned() } else { format!("queued, one of {queued}") };
        let quiet = match (s["turn_started_ms"].as_u64(), s["heard_ms"].as_u64()) {
            (Some(start), Some(ms)) => format!("its turn has run {}, its last output was {}", span(start), ago(ms)),
            (Some(start), None) => format!("its turn has run {} with no output", span(start)),
            (None, Some(ms)) => format!("its last output was {}", ago(ms)),
            (None, None) => "it has shown no output".to_owned(),
        };
        out["summary"] = json!(format!(
            "%{pane} is mid-turn, so your prompt is {waiting}: it goes when the turn ends. The turn is still running after {}s; {quiet}. Wait until idle, or read_output for where it is",
            waited.as_secs()
        ));
        Ok(out)
    }

    /// An agent block's last messages, in `read_output`'s messages form.
    async fn block_tail(&self, pane: PaneId) -> Option<String> {
        let b = self.app.mux.api(|r| Api::Block(pane, r)).await.flatten()?;
        let all = b.messages()?;
        let mut from = all.len();
        let mut used = 0;
        while from > 0 && used + all[from - 1].len() + 2 <= 4_000 {
            used += all[from - 1].len() + 2;
            from -= 1;
        }
        Some(cap_tail(&all[from.min(all.len().saturating_sub(1))..].join("\n\n"), 4_000))
    }

    async fn waited(&self, pane: PaneId, r: WaitResult) -> Out {
        match r {
            WaitResult::CommandEnd { text, exit, start, end } => {
                let what =
                    text.as_deref().map(|t| format!("`{}`", one_line(t, 60))).unwrap_or_else(|| "the command".into());
                let how = match exit {
                    Some(0) => "succeeded".to_owned(),
                    Some(c) => format!("failed (exit {c})"),
                    None => "ended".to_owned(),
                };
                let next = match end {
                    Some(e) => e,
                    None => self.end_of(pane).await,
                };
                done(
                    format!("{what} in %{pane} {how}; read_output with last_command for all of its output"),
                    RunState::Done {
                        pane,
                        command: text,
                        exit,
                        output_offset: start,
                        next_offset: next,
                        last_lines: self.last_lines(pane, start, end),
                    },
                )
            }
            WaitResult::Exit { code } => done(
                format!("%{pane}'s process exited{}", code.map(|c| format!(" {c}")).unwrap_or_default()),
                RunState::Exited { pane, exit: code, last_lines: self.last_lines(pane, 0, None) },
            ),
            WaitResult::Match { text, offset } => done(
                format!("%{pane}'s output matched: {}", one_line(&text, 80)),
                RunState::Matched { pane, matched: text, offset, next_offset: self.end_of(pane).await },
            ),
            WaitResult::Attention { state, ask } => {
                let turn = match state {
                    Attention::Idle | Attention::Done => crate::ops::prompt::turn_result(self.app, pane).await,
                    _ => None,
                };
                let finished = |what: &str| match &turn {
                    Some(t) => format!("%{pane} {what}: {}", t.line()),
                    None => format!("%{pane} {what}"),
                };
                let summary = match (&state, &ask) {
                    (Attention::NeedsInput, Some(a)) => {
                        format!("%{pane} asks: {}. Answer with agent_respond (or leave it for the user)", a.headline())
                    }
                    (Attention::NeedsInput, None) => format!("%{pane} needs input"),
                    (Attention::Done, _) => finished("finished its turn"),
                    _ => finished("is idle"),
                };
                self.with_spend_of(pane, done(summary, results::Attended { pane, state, ask, turn })).await
            }
            WaitResult::Timeout => self.still_running(pane, Duration::ZERO).await,
        }
    }

    /// M71: a file into a terminal (M70's upload and paste) or an agent
    /// block (its prompt's file), under the checks the routes make.
    #[cfg(unix)]
    async fn attach(&self, a: AttachArgs) -> Out {
        use base64::Engine;
        const MAX: u64 = 20 << 20;
        let pane = a.pane.id()?;
        let p = self.drivable(pane).await?;
        if !matches!(p.info.kind, BlockType::Terminal | BlockType::Agent | BlockType::Chat) {
            return Err("attach puts a file into a terminal, an agent block or a chat".into());
        }
        let (bytes, ext) = match (a.path, a.data) {
            (Some(path), None) => {
                // Its paths are on its machine, not here.
                if let Some(me) = self.me()
                    && self.app.mux.api(|r| Api::MachineOf(me, r)).await.flatten().is_some()
                {
                    return Err("this agent runs on a machine of its own: send the file as data".into());
                }
                let size = tokio::fs::metadata(&path).await.map_err(|e| format!("{path}: {e}"))?.len();
                if size > MAX {
                    return Err("a file can be 20 MB at most".into());
                }
                let bytes = tokio::fs::read(&path).await.map_err(|e| format!("{path}: {e}"))?;
                let ext = std::path::Path::new(&path).extension().map(|e| e.to_string_lossy().into_owned());
                (bytes, ext)
            }
            (None, Some(data)) => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data.trim())
                    .map_err(|e| format!("data isn't base64: {e}"))?;
                (bytes, a.ext)
            }
            _ => return Err("give path or data".into()),
        };
        let ext = match crate::agent::images::sniff(&bytes) {
            Some(m) => m.trim_start_matches("image/").replace("jpeg", "jpg"),
            None => ext.unwrap_or_default(),
        };
        let path = crate::upload::store_whole(self.app, pane, &ext, bytes).await.map_err(|e| e.1)?;
        let by = self.by();
        if p.info.kind.prompted() {
            let b =
                self.app.mux.api(|r| Api::Block(pane, r)).await.flatten().ok_or_else(|| format!("no block %{pane}"))?;
            b.call_by("send", json!({ "text": a.text.unwrap_or_default(), "files": [path] }), Some(&by)).await?;
            return done(format!("Sent %{pane} a prompt with the file"), results::PaneOnly { pane });
        }
        let out =
            crate::upload::paste_into(self.app, pane, vec![path.clone()], a.force, Some(&by)).await.map_err(|e| e.1)?;
        if out["pasted"] != true {
            let front = out["front"].as_str().unwrap_or("something");
            return Err(format!(
                "%{pane} is running {front}, which wouldn't read a path; it's at {path} (force pastes it anyway)"
            ));
        }
        done(format!("Pasted {path} into %{pane}"), results::Pasted { pane, path })
    }

    #[cfg(not(unix))]
    async fn attach(&self, a: AttachArgs) -> Out {
        let _ = (a.pane, a.path, a.data, a.ext, a.text, a.force);
        Err("files can't be attached on this host yet".into())
    }

    async fn send_input(&self, a: SendArgs) -> Out {
        let pane = a.pane.id()?;
        let p = self.drivable(pane).await?;
        if a.text.is_none() && a.keys.is_empty() {
            return Err("give text, keys, or both".into());
        }
        if p.info.kind != BlockType::Terminal {
            let b =
                self.app.mux.api(|r| Api::Block(pane, r)).await.flatten().ok_or_else(|| format!("no block %{pane}"))?;
            let text = a.text.ok_or("an agent block takes text (its next prompt), not keys")?;
            if p.info.kind == BlockType::App {
                let out = b.call_by("send", json!({ "text": text, "tab": a.tab }), Some(&self.by())).await?;
                let tab = out["tab"].as_str().unwrap_or("its tab");
                let queued = match out["position"].as_u64() {
                    Some(n) if n > 0 => format!(", queued {n} behind a running turn"),
                    _ => String::new(),
                };
                return done(
                    format!("Prompted %{pane}'s agent in {tab}{queued}; wait until needs_input for its questions"),
                    results::Prompted {
                        pane,
                        tab: tab.to_owned(),
                        chat: out["chat"].clone(),
                        position: out["position"].clone(),
                    },
                );
            }
            b.call_by("send", json!({ "text": text }), Some(&self.by())).await?;
            return done(format!("Sent %{pane} a prompt"), results::PaneOnly { pane });
        }
        let handle =
            self.app.mux.api(|r| Api::Pane(pane, r)).await.flatten().ok_or_else(|| format!("no pane %{pane}"))?;
        let modes = handle.status().modes;
        let mut data = Vec::new();
        for k in &a.keys {
            let bytes = crate::keys::key(k, modes);
            if bytes.is_empty() {
                return Err(format!("unknown key {k:?}: try C-c, Up, Enter, Escape, Tab, F5, M-x"));
            }
            data.extend(bytes);
        }
        let offset = handle.status().end;
        // The text and its Enter first (#573), then the keys.
        if let Some(text) = &a.text {
            crate::ops::input::send_text(self.app, pane, &handle, text, a.enter.unwrap_or(true), Some(self.by())).await;
        }
        if !data.is_empty() {
            handle.mark_input();
            self.app.mux.send(crate::mux::Cmd::Api(Api::InputBy(pane, data, self.by())));
        }
        done(
            format!("Typed into %{pane}; its output from here starts at offset {offset}"),
            results::Typed { pane, next_offset: offset },
        )
    }

    async fn read_output(&self, a: ReadArgs) -> Out {
        if a.screen {
            return self.capture(PaneOnly { pane: a.pane }).await;
        }
        let pane = a.pane.id()?;
        let max = a.max_chars.unwrap_or(PAGE).clamp(200, PAGE_MAX);
        // Open, or closed and still on disk (a full token only: a closed
        // pane's tab is unknown).
        let info = match self.output_readable(pane).await {
            Ok(p) => Some(p),
            Err(e) if self.me().is_some() => return Err(e),
            Err(_) => None,
        };
        if a.format == Some(ReadFormat::Messages) && info.as_ref().is_some_and(|p| p.info.kind == BlockType::Terminal) {
            return Err("format messages is for agent blocks; a terminal's output is raw".into());
        }
        if let Some(p) = &info
            && p.info.kind != BlockType::Terminal
        {
            let b =
                self.app.mux.api(|r| Api::Block(pane, r)).await.flatten().ok_or_else(|| format!("no block %{pane}"))?;
            if a.format == Some(ReadFormat::Messages) {
                let all = b.messages().ok_or_else(|| format!("%{pane} has no messages: format raw"))?;
                return self.with_spend_of(pane, page_messages(pane, &all, a.offset, max)).await;
            }
            return self.with_spend_of(pane, page_text(pane, &b.text(), a.offset, max)).await;
        }
        let closed = || {
            self.app
                .mux
                .store
                .pane_dirs()
                .into_iter()
                .find(|(p, _, _)| *p == pane)
                .map(|(_, _, d)| d)
                .ok_or_else(|| format!("no pane %{pane}, open or closed"))
        };
        let status = self.app.mux.api(|r| Api::Pane(pane, r)).await.flatten().map(|p| p.status());
        // A pane closing as this runs has its directory moved to closed/
        // between the lookup and the open: read it from there.
        let log = match info {
            Some(_) => match PaneLog::open(self.app.mux.store.pane_dir(pane)) {
                Ok(log) => Ok(log),
                Err(_) => PaneLog::open(closed()?),
            },
            None => PaneLog::open(closed()?),
        }
        .map_err(|e| format!("can't read %{pane}'s output: {e}"))?;
        let mut command = None;
        let (from, until) = if a.last_command {
            let st =
                status.as_ref().ok_or("a closed pane's commands: use history, then read_output with its offset")?;
            let c = st.current.clone().or(st.last.clone()).ok_or("no command recorded in that pane yet")?;
            command =
                Some(results::OutputCommand { text: c.text.clone(), exit: c.exit, running: st.current.is_some() });
            (Some(a.offset.unwrap_or(c.start)), if st.current.is_some() { None } else { c.end })
        } else {
            (a.offset, None)
        };
        let end = until.unwrap_or(log.end()).min(log.end());
        let (start, text, next) = match from {
            Some(from) => {
                let from = from.clamp(log.start(), end);
                let (_, raw) = log
                    .read_range(from, ((end - from) as usize).min(max * 4).min(256 * 1024))
                    .map_err(|e| format!("can't read %{pane}'s output: {e}"))?;
                let (text, used) = head_page(&raw, max);
                (from, text, from + used as u64)
            }
            None => {
                let from = end.saturating_sub((max * 4).min(256 * 1024) as u64).max(log.start());
                let (_, raw) = log
                    .read_range(from, (end - from) as usize)
                    .map_err(|e| format!("can't read %{pane}'s output: {e}"))?;
                let (text, skipped) = tail_page(&raw, max);
                (from + skipped as u64, text, end)
            }
        };
        let more = next < end;
        let summary = if more {
            format!("%{pane}: {} characters from offset {start}; more: call again with offset {next}", text.len())
        } else if until.is_some() {
            format!("%{pane}: {} characters, to the end of its last command", text.len())
        } else {
            format!("%{pane}: {} characters, up to now (offset {next}); later output starts there", text.len())
        };
        done(summary, results::Output { pane, offset: start, next_offset: next, more, command, text })
    }

    async fn capture(&self, a: PaneOnly) -> Out {
        let pane = a.pane.id()?;
        let p = self.output_readable(pane).await?;
        let text = if p.info.kind == BlockType::Terminal {
            let h =
                self.app.mux.api(|r| Api::Pane(pane, r)).await.flatten().ok_or_else(|| format!("no pane %{pane}"))?;
            crate::task::spawn_blocking(move || h.capture(CaptureFormat::Text, CaptureScope::Screen))
                .await
                .ok()
                .flatten()
                .ok_or("the pane didn't answer")?
        } else {
            let b =
                self.app.mux.api(|r| Api::Block(pane, r)).await.flatten().ok_or_else(|| format!("no block %{pane}"))?;
            match (b.kind(), b.config()["board"].as_str()) {
                (BlockType::Board, Some(board)) => {
                    let owner = match self.me() {
                        Some(me) => self.app.mux.api(|r| Api::GuestBehind(me, r)).await.flatten().is_none(),
                        None => true,
                    };
                    arugulad_base::board_block::captured(self.app, board, owner).await
                }
                _ => b.text(),
            }
        };
        let text = cap_tail(text.trim_end(), PAGE_MAX);
        done(format!("%{pane}'s screen ({} lines)", text.lines().count()), results::Screen { pane, text })
    }

    async fn wait(&self, a: WaitArgs) -> Out {
        // An event: a short-lived watch on it (watch's own matcher).
        if let Some(event) = a.event {
            if a.pane.is_some()
                || a.agent_block.is_some()
                || a.cloud_workspace.is_some()
                || a.run.is_some()
                || a.agent_session.is_some()
                || a.pr.is_some()
            {
                return Err(
                    "give a pane, a Cloud workspace's agent block, a run, agent sessions, pr, or event: one of them"
                        .into(),
                );
            }
            if a.until.is_some() || a.pattern.is_some() {
                return Err("an event waits until one happens: give match, not until or pattern".into());
            }
            return crate::mcp::registry::wait_event(self, &event, a.matches, Call::limit(a.timeout)).await;
        }
        if a.matches.is_some() {
            return Err("match goes with an event".into());
        }
        let until = a.until.ok_or("wait until what? give until (or an event)")?;
        if let Some(pr) = &a.pr {
            if a.pane.is_some()
                || a.agent_block.is_some()
                || a.cloud_workspace.is_some()
                || a.run.is_some()
                || a.agent_session.is_some()
            {
                return Err(
                    "give a pane, a Cloud workspace's agent block, a run, agent sessions, or pr: one of them".into()
                );
            }
            return self.wait_prs(pr, &until, Call::limit(a.timeout)).await;
        }
        if matches!(until, Until::ChecksDone | Until::ChecksFailed | Until::Ready | Until::Merged | Until::Closed) {
            return Err("until checks_done, checks_failed, ready, merged and closed are for pull requests (pr)".into());
        }
        // Fleet 5: agent sessions, in control.
        if let Some(ses) = &a.agent_session {
            if a.pane.is_some() || a.agent_block.is_some() || a.cloud_workspace.is_some() || a.run.is_some() {
                return Err(
                    "give a pane, a Cloud workspace's agent block, a run, or agent sessions: one of them".into()
                );
            }
            if !matches!(until, Until::Done | Until::Idle) {
                return Err("an agent session waits until its turn is done: until done".into());
            }
            return crate::mcp::registry::wait_sessions(self, ses, Call::limit(a.timeout)).await;
        }
        if matches!(until, Until::Done) {
            return Err(
                "until done is for agent sessions (agent_session: ses_…); a pane waits until idle or command_end"
                    .into(),
            );
        }
        // M216: a run, in control.
        if let Some(run) = &a.run {
            if a.pane.is_some() || a.agent_block.is_some() || a.cloud_workspace.is_some() {
                return Err("give a pane, a Cloud workspace's agent block, or a run: one of them".into());
            }
            if !matches!(until, Until::CommandEnd | Until::Exit) {
                return Err("a run waits until it ends: until command_end".into());
            }
            return crate::mcp::registry::wait_run(self, run, Call::limit(a.timeout)).await;
        }
        // #1094: a Cloud workspace's agent block, in control.
        if let Some(block) = &a.agent_block {
            if a.pane.is_some() {
                return Err(
                    "give a pane, or a Cloud workspace's agent block (cloud_workspace and agent_block), not both"
                        .into(),
                );
            }
            let workspace = a
                .cloud_workspace
                .as_deref()
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .ok_or("a Cloud workspace's agent block needs its cloud_workspace (hw_… or its name) too")?;
            let until = match until {
                Until::Idle => "idle",
                Until::NeedsInput => "needs_input",
                _ => return Err("a Cloud workspace's agent block waits until idle or needs_input".into()),
            };
            return self.hosted_wait(workspace, block, until, Some(Call::limit(a.timeout).as_secs_f64())).await;
        }
        if a.cloud_workspace.is_some() {
            return Err("cloud_workspace goes with agent_block (one of its agent blocks) or pane".into());
        }
        let pane = a
            .pane
            .ok_or("wait for what? give a pane, or a Cloud workspace's agent block (cloud_workspace and agent_block)")?
            .id()?;
        let p = self.readable(pane).await?;
        let until = match until {
            Until::CommandEnd => "command-end",
            Until::Exit => "exit",
            Until::Match => "match",
            Until::Idle => "idle",
            Until::NeedsInput => "needs-input",
            Until::Done | Until::ChecksDone | Until::ChecksFailed | Until::Ready | Until::Merged | Until::Closed => {
                unreachable!("refused above")
            }
        };
        if p.info.kind != BlockType::Terminal && !matches!(until, "idle" | "needs-input") {
            return Err(format!("%{pane} is an agent or browser block: wait until idle or needs_input"));
        }
        if until == "match" && a.pattern.is_none() {
            return Err("until match needs a pattern".into());
        }
        let limit = Call::limit(a.timeout);
        let app = self.app.clone();
        let pattern = a.pattern.clone();
        let what = match until {
            "needs-input" => format!("waiting for %{pane} to ask"),
            "idle" => format!("waiting for %{pane} to finish"),
            _ => format!("waiting for %{pane}"),
        };
        let r =
            self.waiting(&what, limit, async move { crate::api::wait_until(&app, pane, until, pattern).await }).await;
        match r {
            Some(Ok(r)) => self.waited(pane, r).await,
            Some(Err(e)) if e.contains("closed") => Err(self.gone(pane).await),
            Some(Err(e)) => Err(e),
            None => {
                let label = match until {
                    "command-end" => None,
                    "exit" => Some("exit"),
                    "match" => Some("match"),
                    "idle" => Some("end of its turn"),
                    _ => Some("question"),
                };
                self.not_yet(pane, limit, label).await
            }
        }
    }

    /// `rerun_checks` (Arugula #1771): a chief of staff's, alone and
    /// logged; the user's own client's (a full token) as `arugula rerun`.
    async fn rerun_checks(&self, a: RerunChecksArgs) -> Out {
        use arugulad_base::chief::{self, Alone};
        let chief = match self.me() {
            Some(me) => Some(chief::of(self.app, me, Alone::Rerun).await.ok_or(
                "only a chief of staff reruns checks alone: draft it on the PR's block (show kind pr) for the user to send",
            )?),
            None => None,
        };
        let pr = self.pr_ref(&a.pr).await?;
        let (named, key) = (format!("{}#{}", pr.repo, pr.number), format!("rerun:{}#{}", pr.repo, pr.number));
        if let Some(c) = &chief {
            chief::allow(self.app.control.state_dir(), c, Alone::Rerun, &key)?;
        }
        let said = crate::forges::rerun_failed(self.app, &pr).await?;
        let spent = match &chief {
            Some(c) => Some((chief::record(self.app, c, Alone::Rerun, &key, &format!("{said} on {named}")).await, c)),
            None => None,
        };
        let budget = spent.map(|(n, c)| format!(" ({n} of {} today)", chief::budget(c))).unwrap_or_default();
        let spent = spent.map(|(n, _)| n);
        done(format!("{named}: {said}{budget}"), json!({ "pr": named, "said": said, "spent_today": spent }))
    }

    /// A pull request to wait on: a link or `OWNER/REPO#N`, or a PR block's.
    async fn pr_ref(&self, a: &PaneArg) -> Result<crate::forge_wait::PrRef, String> {
        use crate::forge_wait::PrRef;
        if let PaneArg::Name(s) = a
            && let Some(p) = PrRef::parse(s)
        {
            return Ok(p);
        }
        let (id, b) = self.forge(a).await.map_err(|e| match a {
            PaneArg::Name(s) if !s.trim().trim_start_matches('%').chars().all(|c| c.is_ascii_digit()) => {
                format!("{s:?} isn't a pull request: give OWNER/REPO#N, its link, or a PR block's number")
            }
            _ => e,
        })?;
        let st = forge_state(&b)?;
        if st.provider != arugula_proto::forge::Provider::Github || st.kind != ItemKind::Pr || st.number == 0 {
            return Err(format!("%{id} isn't a GitHub pull request: wait on a PR block of one, or give OWNER/REPO#N"));
        }
        Ok(PrRef { host: st.host.unwrap_or_else(|| "github.com".into()), repo: st.repo, number: st.number })
    }

    /// `wait` with `pr`: asks GitHub itself, every few seconds, until any of
    /// the pull requests is what `until` says, or `limit`.
    async fn wait_prs(&self, prs: &PrArgs, until: &Until, limit: Duration) -> Out {
        use crate::{
            forge_wait::{PrVerdict, PrWant},
            forges::PrRead,
        };
        let want = match until {
            Until::ChecksDone => PrWant::ChecksDone,
            Until::ChecksFailed => PrWant::ChecksFailed,
            Until::Ready => PrWant::Ready,
            Until::Merged => PrWant::Merged,
            Until::Closed => PrWant::Closed,
            _ => return Err("a pull request waits until checks_done, checks_failed, ready, merged or closed".into()),
        };
        let given: Vec<&PaneArg> = match prs {
            PrArgs::One(p) => vec![p],
            PrArgs::Many(v) => v.iter().collect(),
        };
        let mut refs: Vec<crate::forge_wait::PrRef> = Vec::new();
        for g in given {
            // `a#1 b#2`, as agent sessions are given.
            let parts: Vec<PaneArg> = match g {
                PaneArg::Name(s) if s.split([' ', ',']).filter(|p| !p.is_empty()).count() > 1 => {
                    s.split([' ', ',']).filter(|p| !p.is_empty()).map(|p| PaneArg::Name(p.into())).collect()
                }
                g => vec![g.clone()],
            };
            for p in &parts {
                let r = self.pr_ref(p).await?;
                if !refs.contains(&r) {
                    refs.push(r);
                }
            }
        }
        if refs.is_empty() {
            return Err("wait for which pull request? pr is OWNER/REPO#N, its link, or a PR block".into());
        }
        let (every, settle) = pr_wait_timing();
        let started = Instant::now();
        let last = std::sync::Mutex::new(Vec::<PrVerdict>::new());
        let failed = std::sync::Mutex::new(None::<String>);
        let poll = async {
            loop {
                let reads = crate::forges::pr_verdicts(self.app, &refs).await;
                let settled = started.elapsed() >= settle;
                let mut now = Vec::new();
                for (pr, read) in refs.iter().zip(reads) {
                    match read {
                        PrRead::Verdict(mut v) => {
                            v.met = v.meets(want, settled);
                            now.push(*v);
                        }
                        PrRead::Gone => now.push(PrVerdict::gone(pr)),
                        PrRead::NoLogin(why) => return Err::<Vec<PrVerdict>, String>(why),
                        // Asked again; what it said last stands meanwhile.
                        PrRead::Failed(why) => {
                            *failed.lock().unwrap() = Some(why);
                            if let Some(v) = last.lock().unwrap().iter().find(|v| v.pr == pr.to_string()) {
                                now.push(v.clone());
                            }
                        }
                    }
                }
                *last.lock().unwrap() = now.clone();
                if now.iter().any(|v| v.met) {
                    return Ok(now);
                }
                tokio::time::sleep(every).await;
            }
        };
        let what = format!("waiting for {}", refs.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "));
        let (state, prs) = match self.waiting(&what, limit, poll).await {
            Some(r) => ("met", r?),
            None => ("still running", last.into_inner().unwrap()),
        };
        let met: Vec<String> = prs.iter().filter(|v| v.met).map(|v| v.pr.clone()).collect();
        let secs = started.elapsed().as_secs();
        let mut summary = if met.is_empty() {
            format!("None is {} yet after {secs}s: call wait with pr again.", until_words(want))
        } else {
            format!("{} {}.", met.join(", "), until_words(want))
        };
        if met.is_empty()
            && let Some(why) = failed.into_inner().unwrap()
        {
            summary += &format!(" The last read of GitHub failed ({why}).");
        }
        for v in &prs {
            summary += &format!("\n{}", v.line());
        }
        done(summary, results::PrsWaited { state, met, prs })
    }

    /// Panes this caller may read the history of: all, or its tab's.
    /// The panes whose history and output an agent block's token reads:
    /// those in its tab it may read the contents of.
    async fn tab_panes(&self) -> Option<Vec<PaneId>> {
        let me = self.me()?;
        let panes = self.panes().await;
        let tab = panes.iter().find(|p| p.info.id == me).map(|p| p.tab);
        let in_tab = panes.iter().filter(|p| Some(p.tab) == tab);
        if self.guest_behind_me().await.is_none() {
            return Some(in_tab.map(|p| p.info.id).collect());
        }
        let mut only = vec![];
        for p in in_tab {
            if self.contents_readable(p.info.id).await.is_ok() {
                only.push(p.info.id);
            }
        }
        Some(only)
    }

    async fn history(&self, a: HistoryArgs) -> Out {
        let limit = a.limit.unwrap_or(30).clamp(1, 200);
        let since = a.since.as_deref().map(seconds).transpose()?;
        let before = a.before.as_deref().map(seconds).transpose()?;
        let matching = a.matching.as_deref().map(regex::Regex::new).transpose().map_err(|e| format!("match: {e}"))?;
        let pane = a.pane.as_ref().map(PaneArg::id).transpose()?;
        let only = self.tab_panes().await;
        let kind = a
            .kind
            .as_deref()
            .map(|k| {
                HistoryKind::parse(k).ok_or_else(|| {
                    format!("kind: {k:?} isn't command, answer, agent or action (or output, for lines of output)")
                })
            })
            .transpose()?;
        let filter = Filter {
            pane,
            failed: a.failed,
            kind,
            since_ms: since.map(|s| now_ms().saturating_sub(s * 1000)),
            cwd: a.cwd.clone(),
            matching,
            only: None,
        };
        let store = self.app.mux.store.clone();
        let all =
            crate::task::spawn_blocking(move || history::history(&store, &filter, 100_000)).await.unwrap_or_default();
        let cut = before.map(|b| now_ms().saturating_sub(b * 1000));
        let mut hits: Vec<HistoryEntry> = all
            .into_iter()
            .filter(|h| cut.is_none_or(|c| h.started_ms <= c))
            .filter(|h| only.as_ref().is_none_or(|o| o.contains(&h.pane)))
            .collect();
        let total = hits.len();
        hits.reverse();
        hits.truncate(limit);
        let entries: Vec<results::CommandEntry> = hits
            .iter()
            .map(|h| results::CommandEntry {
                pane: h.pane,
                open: h.open,
                command: h.text.clone(),
                cwd: h.cwd.clone(),
                exit: h.exit,
                started_ms: h.started_ms,
                started: ago(h.started_ms),
                seconds: h.ended_ms.map(|e| e.saturating_sub(h.started_ms) / 1000),
                by: h.by.clone(),
                kind: h.kind,
                output_offset: h.start,
            })
            .collect();
        let summary = match (total, a.failed) {
            (0, true) => "No failed commands match".to_owned(),
            (0, false) => "No commands match".to_owned(),
            (n, f) => format!(
                "{n} {}command{} match; the newest {} here (read_output with pane and output_offset for one's output)",
                if f { "failed " } else { "" },
                if n == 1 { "" } else { "s" },
                entries.len()
            ),
        };
        done(summary, results::Commands { commands: entries, total })
    }

    async fn search(&self, a: SearchArgs) -> Out {
        let re = regex::Regex::new(&a.pattern).map_err(|e| format!("pattern: {e}"))?;
        let limit = a.limit.unwrap_or(30).clamp(1, 200);
        let since = a.since.as_deref().map(seconds).transpose()?.map(|s| now_ms().saturating_sub(s * 1000));
        let only = self.tab_panes().await;
        let store = self.app.mux.store.clone();
        let kinds = self.app.mux.kinds.clone();
        let want = if only.is_some() { 2000 } else { limit };
        let docs_re = re.clone();
        let mut hits = crate::task::spawn_blocking(move || history::search(&store, &kinds, &re, since, want))
            .await
            .unwrap_or_default();
        // The feature crates' lines (the Doc library's, #1493), for an agent
        // that reaches the machine.
        hits.extend(crate::features::search(self.app, docs_re, since, want.saturating_sub(hits.len())).await);
        let hits: Vec<results::Hit> = hits
            .into_iter()
            .filter(|h| only.as_ref().is_none_or(|o| o.contains(&h.pane)))
            .take(limit)
            .map(|h| results::Hit {
                pane: h.pane,
                open: h.open,
                offset: h.offset,
                command: h.command,
                line: one_line(&h.line, 300),
                doc: h.doc,
            })
            .collect();
        done(format!("{} matching lines", hits.len()), results::Hits { hits })
    }

    async fn open_port(&self, a: OpenPortArgs) -> Out {
        let beside = match (a.beside.as_ref().map(PaneArg::id).transpose()?, self.own_pane()) {
            (Some(b), _) => Some(b),
            (None, own) => own,
        };
        let host = match beside {
            Some(b) => self.readable(b).await?.info.host,
            None => None,
        };
        let req = OpenRequest {
            kind: BlockType::Browser,
            config: json!({ "port": a.port, "path": a.path }),
            session: None,
            split: beside,
            from_pane: beside,
            vm: false,
            image: None,
            host,
            local: host.is_none(),
            project: None,
            issue: None,
        };
        let block = self.open(req).await?;
        let place = match beside {
            Some(b) => format!("beside %{b}"),
            None => "in a new tab".into(),
        };
        done(
            format!("Opened port {} in browser block %{block} {place}", a.port),
            results::PortOpened { block, port: a.port },
        )
    }

    async fn show_changes(&self, a: ShowChangesArgs) -> Out {
        let (beside, host) = self.beside(a.beside.as_ref()).await?;
        if beside.is_none() && a.repo.is_none() {
            return Err("say whose changes: beside (a pane in the repository) or repo (a directory in it)".into());
        }
        let req = OpenRequest {
            kind: BlockType::Diff,
            config: json!({ "repo": a.repo, "rev_a": a.rev_a, "rev_b": a.rev_b }),
            session: None,
            split: beside,
            from_pane: beside,
            vm: false,
            image: None,
            host,
            local: host.is_none(),
            project: None,
            issue: None,
        };
        let block = self.open(req).await?;
        // It reads in the background: wait for that, briefly.
        let deadline = Instant::now() + Duration::from_secs(30);
        let state = loop {
            let b = self.app.mux.api(|r| Api::Block(block, r)).await.flatten().ok_or("the block closed")?;
            let st = b.state();
            if st["loading"] != true || Instant::now() > deadline {
                break st;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        if let Some(e) = state["error"].as_str() {
            return Err(format!("diff block %{block}: {e}"));
        }
        let files: Vec<results::DiffFile> = state["files"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| results::DiffFile {
                path: f["path"].clone(),
                old: f["old"].clone(),
                status: f["status"].clone(),
                add: f["add"].clone(),
                del: f["del"].clone(),
                binary: f["binary"].clone(),
                big: f["big"].clone(),
            })
            .collect();
        let n = files.len();
        done(
            format!(
                "Diff block %{block}: {n} file{} changed, +{} -{} ({}); read_output on %{block} has the diff",
                if n == 1 { "" } else { "s" },
                state["add"],
                state["del"],
                state["against"].as_str().unwrap_or("")
            ),
            results::DiffOpened { block, repo: state["repo"].clone(), files },
        )
    }
}

impl ToolCall<'_, '_> {
    /// `show` kind `kind`: the base's, else a crate's (`registry::show`).
    async fn show(&self, kind: &str, args: Value) -> Out {
        let Some(spec) = SHOW.iter().find(|s| s.kind.name == kind).or_else(|| registry::show_of(kind)) else {
            return Err(format!("show kind {kind} isn't wired up"));
        };
        let open = match spec.open {
            Open::Run(run) => return run(self, Some(spec.kind.name), args).await,
            Open::Block(open) => open,
        };
        let beside = args.get("beside").cloned().unwrap_or_default();
        let o = open(args)?;
        let beside: Option<PaneArg> = parse(beside)?;
        let (beside, host) = self.beside(beside.as_ref()).await?;
        let req = OpenRequest {
            kind: o.kind,
            config: o.config,
            session: None,
            split: beside,
            from_pane: beside,
            vm: false,
            image: None,
            host,
            local: host.is_none(),
            project: None,
            issue: None,
        };
        let block = self.open(req).await?;
        done(format!("{} %{block}", o.said), results::BlockOnly { block })
    }
}

impl ToolCall<'_, '_> {
    /// Labs' (`lab_hooks`): a build without it says so.
    async fn open_app(&self, a: OpenAppArgs) -> Out {
        crate::lab_hooks::labs().open_app(self, a).await
    }

    async fn delegate(&self, kind: &str, a: DelegateArgs) -> Out {
        crate::lab_hooks::labs().delegate(self, kind, a).await
    }

    async fn team_agents(&self, a: ListTeamAgentsArgs) -> Out {
        crate::lab_hooks::labs().team_agents(self, a).await
    }
}

impl ToolCall<'_, '_> {
    /// A chant workspace's block: Labs', so a build without it says so.
    async fn open_workspace(&self, a: OpenWorkspaceArgs) -> Out {
        if !crate::lab_flags::BUILT {
            return Err(crate::lab_flags::not_built("A chant workspace"));
        }
        let (beside, host) = self.beside(a.beside.as_ref()).await?;
        let dir = a.dir.trim_end_matches('/').to_owned();
        if !dir.starts_with('/') && !dir.starts_with("~/") {
            return Err(format!("{dir:?}: give the workspace's directory as an absolute path"));
        }
        let req = OpenRequest {
            kind: BlockType::Workspace,
            config: json!({ "root": dir, "env": a.env.as_deref().unwrap_or("local"), "actor": a.actor, "principals": a.principals }),
            session: None,
            split: beside,
            from_pane: beside,
            vm: false,
            image: None,
            host,
            local: host.is_none(),
            project: None,
            issue: None,
        };
        let block = self.open(req).await?;
        // Its first read takes a second or two (four chant processes).
        let deadline = Instant::now() + Duration::from_secs(40);
        let state = loop {
            let b = self.app.mux.api(|r| Api::Block(block, r)).await.flatten().ok_or("the block closed")?;
            let st = b.state();
            if st["updated_ms"].as_u64().is_some_and(|t| t > 0) || Instant::now() > deadline {
                break st;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        if let Some(e) = state["error"].as_str() {
            return Err(format!("workspace block %{block}: {e}"));
        }
        let members: Vec<results::Member> = state["members"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| results::Member {
                name: m["name"].clone(),
                dir: m["dir"].clone(),
                kind: m["kind"].clone(),
                errors: m["errors"].clone(),
                gates: m["gates"].clone(),
            })
            .collect();
        let gates = state["gates"].clone();
        let waiting = gates.as_array().map_or(0, Vec::len);
        done(
            format!(
                "Workspace block %{block}: {} ({} members{}); read_output on %{block} has the whole of it",
                state["name"].as_str().unwrap_or("workspace"),
                members.len(),
                match waiting {
                    0 => String::new(),
                    1 => ", a gate waits for the user".into(),
                    n => format!(", {n} gates wait for the user"),
                }
            ),
            results::WorkspaceOpened { block, root: state["root"].clone(), members, gates },
        )
    }
}

impl ToolCall<'_, '_> {
    /// A forge block (M36's PR, M37's issue or new issue) beside a pane.
    async fn open_forge(&self, mut what: ForgeOpen, dir: Option<String>, beside: Option<PaneArg>) -> Out {
        // Where it lands is this host: refused before anything is asked of
        // Arugula control as this machine (M203's issues).
        confine(self.on_machine().await?, false)?;
        let (beside, host) = self.beside(beside.as_ref()).await?;
        // N alone means the repository beside it, if no dir is given.
        let dir = match (&dir, beside) {
            (Some(d), _) => Some(d.clone()),
            (None, Some(b)) if host.is_none() => self.readable(b).await?.info.cwd,
            _ => None,
        };
        // M203: `#N` in a clone of a repo linked to a project whose issues
        // are native (its issue home) is that project's own issue.
        if what.project.is_none()
            && let (Some(i), Some(d)) = (what.issue.as_deref(), dir.as_deref())
            && i.trim().starts_with('#')
        {
            what.project = self.native_home_of(d).await;
        }
        what.dir = dir;
        let config = crate::forges::open_config(
            &serde_json::to_value(&what).map_err(|e| e.to_string())?,
            self.app.control.state_dir(),
        )
        .await?;
        let req = OpenRequest {
            kind: BlockType::Forge,
            config,
            session: None,
            split: beside,
            from_pane: beside,
            vm: false,
            image: None,
            host: None,
            local: true,
            project: None,
            issue: None,
        };
        let named = what.issue.clone();
        let block = self.open_for(req, None, named).await?;
        let deadline = Instant::now() + Duration::from_secs(30);
        let b = loop {
            let b = self.app.mux.api(|r| Api::Block(block, r)).await.flatten().ok_or("the block closed")?;
            if b.state()["loading"] != true || Instant::now() > deadline {
                break b;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        if let Some(n) = native(&b) {
            // M203: a project's own issue. Kept open even when this
            // machine may not read it: the user reads it as themselves.
            let can = match n["error"].as_str() {
                Some(e) => format!(": your person sees it; you can't read it ({e})"),
                None => String::new(),
            };
            let line = b.text().lines().next().unwrap_or_default().to_owned();
            return done(
                format!("Issue block %{block}: {line}{can}"),
                results::ForgeOpened { block, text: b.text(), wants: vec![] },
            );
        }
        let st = forge_state(&b)?;
        let what = if st.kind == ItemKind::Issue { "Issue" } else { "PR" };
        if let Some(e) = &st.error {
            return Err(format!("{what} block %{block}: {e}"));
        }
        if st.number == 0 {
            return done(
                format!(
                    "Drafted a new issue on {} in %{block}: it waits for the user to send, edit or drop it (read_forge shows what became of it)",
                    st.repo
                ),
                results::ForgeDrafted { block, status: "waiting", text: b.text() },
            );
        }
        let title = st
            .pr
            .as_ref()
            .map(|p| p.item.title.as_str())
            .or(st.issue.as_ref().map(|i| i.item.title.as_str()))
            .unwrap_or("");
        done(
            format!("{what} block %{block}: {}#{} {title}", st.repo, st.number),
            results::ForgeOpened { block, text: b.text(), wants: st.wants },
        )
    }

    /// A forge block this caller may read.
    async fn forge(&self, block: &PaneArg) -> Result<(PaneId, Arc<dyn crate::block::Block>), String> {
        // M200: a native issue isn't a block, and isn't drafted on.
        if let PaneArg::Name(s) = block
            && crate::mcp::issues::Native::parse(s).is_some()
        {
            return Err(crate::mcp::issues::not_drafted(s));
        }
        let id = block.id()?;
        let p = self.readable(id).await?;
        if p.info.kind != BlockType::Forge {
            return Err(format!("%{id} isn't a PR or issue block: show (kind pr or issue) opens one"));
        }
        let b = self.app.mux.api(|r| Api::Block(id, r)).await.flatten().ok_or_else(|| format!("no block %{id}"))?;
        Ok((id, b))
    }

    async fn read_forge(&self, a: ReadForgeArgs) -> Out {
        if let PaneArg::Name(s) = &a.block
            && crate::mcp::issues::Native::parse(s).is_some()
        {
            let (summary, v) = self.read_native(s, a.project.as_deref()).await?;
            let text = v["text"].as_str().unwrap_or_default().to_owned();
            let read = results::ForgeRead {
                block: None,
                text,
                wants: vec![],
                drafts: vec![],
                error: None,
                platform: None,
                native: Some(v),
            };
            return done(summary, read);
        }
        let (id, b) = self.forge(&a.block).await?;
        // M203: a project's own issue's block reads as the issue does
        // (M200), with this machine's threads.read grant.
        if let Some(n) = native(&b) {
            let issue = n["pin"]["global_id"].as_str().unwrap_or_default().to_owned();
            let (summary, v) = self.read_native(&issue, None).await?;
            let text = v["text"].as_str().unwrap_or_default().to_owned();
            let read = results::ForgeRead {
                block: Some(id),
                text,
                wants: vec![],
                drafts: vec![],
                error: None,
                platform: None,
                native: Some(v),
            };
            return done(format!("Block %{id}: {summary}"), read);
        }
        let st = forge_state(&b)?;
        let what = if st.kind == ItemKind::Issue { "Issue" } else { "PR" };
        let mut summary = format!("{what} block %{id}: {}#{}", st.repo, st.number);
        // M169: a linked repo's item is the platform's too (forge_read's
        // pr or issue), read beside the block's own; the block alone if
        // the platform can't say.
        let mut platform = None;
        if crate::forges::linked(&st).await {
            let at = arugula_control_wire::forge_ops::ItemRef { repo: st.repo.clone(), number: st.number };
            let op = match st.kind {
                ItemKind::Issue => arugula_control_wire::forge_ops::Op::IssueGet(at),
                _ => arugula_control_wire::forge_ops::Op::PrGet(at),
            };
            if let Ok(v) = self.forge_op(op, |e| e.to_string()).await {
                summary += &format!(" (linked in Arugula cloud: {})", v["item"]["id"].as_str().unwrap_or("?"));
                platform = Some(v);
            }
        }
        done(
            summary,
            results::ForgeRead {
                block: Some(id),
                text: b.text(),
                wants: st.wants,
                drafts: st.drafts,
                error: st.error,
                platform,
                native: None,
            },
        )
    }

    /// An agent's write: a draft on the block, at once.
    async fn pr_write(&self, block: &PaneArg, write: Write) -> Out {
        let (id, b) = self.forge(block).await?;
        let (method, args) = write_call(&write);
        let out = b.call_by(&method, args, Some(&self.by())).await?;
        let draft = out["draft"].as_str().unwrap_or("?").to_owned();
        done(
            format!(
                "Drafted on %{id} as {draft}: it waits for the user to send, edit or drop it (read_forge shows what became of it)"
            ),
            out,
        )
    }

    /// `show` kind `pr`, held in the same call when `hold` is given.
    async fn show_pr(&self, a: OpenPrArgs) -> Out {
        let hold = a.hold.filter(|h| !h.trim().is_empty());
        let what = ForgeOpen { pr: Some(a.pr), review: a.review, ..Default::default() };
        let mut out = self.open_forge(what, a.dir, a.beside).await?;
        if let (Some(reason), Some(block)) = (hold, out["block"].as_u64().and_then(|b| PaneId::try_from(b).ok())) {
            let b = self.app.mux.api(|r| Api::Block(block, r)).await.flatten().ok_or("the block closed")?;
            self.hold_on(block, &b, reason).await?;
            let said = out["summary"].as_str().unwrap_or_default().to_owned();
            out["summary"] = json!(format!("{said} (held: draft kind merge or release lets it go)"));
        }
        Ok(out)
    }

    /// The caller holds a PR block's merge.
    async fn pr_hold(&self, block: &PaneArg, reason: String) -> Out {
        let (id, b) = self.forge(block).await?;
        let out = self.hold_on(id, &b, reason).await?;
        done(
            format!(
                "Held %{id}'s merge: the user sees why instead of Merge, and can still choose Merge anyway. draft kind merge or release lets it go"
            ),
            out,
        )
    }

    async fn hold_on(&self, id: PaneId, b: &Arc<dyn crate::block::Block>, reason: String) -> Result<Value, String> {
        let pane = self.own_pane().ok_or("a hold is an agent's: call it from your own agent block or pane")?;
        let by = self.holder_title(pane).await;
        let args = json!({ "pane": pane, "reason": reason, "by": by });
        b.call_by("hold", args, Some(&self.by())).await.map_err(|e| format!("holding %{id}: {e}"))
    }

    /// What "Held by …" calls the caller: its block's title, else its kind.
    async fn holder_title(&self, pane: PaneId) -> String {
        let block = self.app.mux.api(|r| Api::Block(pane, r)).await.flatten();
        let title = block.and_then(|b| {
            let t = b.config()["title"].as_str().map(str::to_owned).or_else(|| b.summary().title);
            t.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty() && t.chars().count() <= 80)
        });
        title.unwrap_or_else(|| format!("%{pane}"))
    }

    /// The caller lets go of a PR block's merge.
    async fn pr_release(&self, block: &PaneArg) -> Out {
        let (id, b) = self.forge(block).await?;
        let out = b.call_by("release", json!({}), Some(&self.by())).await?;
        let word = if out["released"] == true { "Released" } else { "Nothing was held on" };
        done(format!("{word} %{id}'s merge"), out)
    }

    /// A new issue drafted again, on its block, after the user asked for
    /// changes.
    async fn redraft_issue(&self, block: &PaneArg, title: String, body: String) -> Out {
        let (id, b) = self.forge(block).await?;
        let out = b.call_by("redraft", json!({ "title": title, "body": body }), Some(&self.by())).await?;
        done(
            format!(
                "Drafted the new issue again in %{id}: it waits for the user to send, edit or drop it (read_forge shows what became of it)"
            ),
            out,
        )
    }

    async fn start_agent(&self, mut a: StartAgentArgs) -> Out {
        let character = character_of_start(&a)?;
        let chief = character.is_some();
        if a.prompt.trim().is_empty() && !chief {
            return Err("give the agent a prompt".into());
        }
        if a.board.as_deref().is_some_and(|b| !b.trim().is_empty()) {
            // Boxed, as the start it makes is (Arugula #2232).
            return Box::pin(self.start_for_board(a)).await;
        }
        if a.to.is_some() {
            return Err("to is for a start for a board: give board too".into());
        }
        let beside = match (a.beside.as_ref().map(PaneArg::id).transpose()?, self.own_pane()) {
            (Some(b), _) => Some(b),
            (None, own) => own,
        };
        if self.me().is_some() && (a.vm || a.session.is_some()) {
            return Err(
                "this agent's token reaches its own tab only: start_agent opens beside it (no vm or session)".into()
            );
        }
        let host = match beside {
            Some(b) => self.readable(b).await?.info.host,
            None => None,
        };
        // Arugula's own recipes are read as the first prompt, not worn
        // (Arugula #1440): a board's lead, or an issue agent, which every
        // start on an issue is.
        let lead = a.recipe.as_deref().map(str::trim) == Some(crate::mcp::registry::BOARD_LEAD);
        if a.recipe.as_deref().map(str::trim) == Some(crate::mcp::registry::ISSUE_AGENT) && a.issue.is_none() {
            return Err("recipe issue-agent is an agent on an issue: give issue".into());
        }
        if lead && a.issue.is_some() {
            return Err("a board's lead works the whole board: no issue (its prompt names the board)".into());
        }
        let recipe =
            a.recipe.as_deref().map(str::trim).filter(|n| !n.is_empty() && !crate::mcp::registry::own_recipe(n));
        may_start(self.on_machine().await?, host.is_some(), a.vm, recipe.is_some())?;
        if a.chat {
            return self.start_chat(a, beside, host).await;
        }
        if recipe.is_some() && !flags::on(self.app.control.state_dir()).has(flags::AGENT_DELEGATION) {
            return Err("agent recipes are in Labs: `arugulad flags agent-delegation on` turns them on here (Arugula's own, chief-of-staff and board-lead, need no flag)".into());
        }
        if (chief || recipe.is_some()) && !matches!(a.agent, AgentKind::Claude) {
            return Err("recipe is for agent claude: Claude Code runs the recipe".into());
        }
        // Arugula #1338: the staff room's lead is a session of the machine
        // that asks control, so the chief of staff runs here.
        if chief && (a.vm || host.is_some()) {
            return Err("a chief of staff runs on the machine that starts it: call start_agent there, with no vm and beside none of another machine's panes".into());
        }
        if chief && (a.issue.is_some() || a.worktree.is_some()) {
            return Err("a chief of staff works the whole project: no issue or worktree".into());
        }
        // Arugula #1490: nobody watches a chief of staff's terminal, so it
        // starts as a board's lead does, whoever starts it: in mode `auto`
        // (unless the caller names one) with the lead's tools and the
        // person's own settings. In the default mode each tool is a card.
        if chief {
            if a.permission_mode.as_deref().is_none_or(|m| m.trim().is_empty()) {
                a.permission_mode = Some("auto".into());
            }
            for t in arugulad_base::approvals::LEAD_ALLOW {
                if !a.allow.iter().any(|x| x == t) {
                    a.allow.push((*t).to_owned());
                }
            }
            a.user_settings = true;
        }
        let issue = match a.issue.as_deref().map(str::trim).filter(|i| !i.is_empty()) {
            Some(i) => {
                if !i.starts_with("iss_") {
                    IssueRef::parse(i)
                        .ok_or_else(|| format!("issue {i:?}: an issue is #N, owner/repo#N, IDENT-N or iss_…"))?;
                }
                Some(i.to_owned())
            }
            None => None,
        };
        // An agent doesn't hand another one every check switched off.
        if let Some(m) = a.permission_mode.as_deref().filter(|m| SKIPS_CHECKS.contains(m)) {
            return Err(format!("permission_mode {m} skips every check: only the user starts an agent like that"));
        }
        if host.is_some() {
            self.share_my_machine().await;
        }
        let agent = match a.agent {
            AgentKind::Claude => "claude",
            AgentKind::Codex => "codex",
            AgentKind::Acp => "acp",
        };
        // #430: the project the row is in is the issue's, not the caller's.
        let (issue, mut project, inferred) = self.issue_of_start(&a, issue).await?;
        a.issue = issue.clone();
        let owned = match &a.worktree {
            Some(w) => Some(self.make_worktree(&a, w, host.is_some()).await?),
            None => None,
        };
        let home = match (&issue, &inferred) {
            (None, None) => None,
            _ => project.clone().or(self.current_project(None).await.ok()),
        };
        // Its staff room is the project's: the block's current project is
        // that one whatever chose it, control's default included.
        let staff = match chief {
            true => Some(self.chosen_project(a.project.as_deref()).await?),
            false => None,
        };
        let (mut before, mut olds, mut chief_name, mut row) = (None, vec![], None, None);
        if let (Some(p), Some(t)) = (&staff, character) {
            let title = a.title.take().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
            let title = title.unwrap_or_else(|| chief_title(chief_place(p)));
            // Arugula #1907: its character's row names its session and the
            // room it leads. A control from before rows gives none, and the
            // staff room and the name by the project's id stand.
            row = match self.character_row(t, p).await {
                Ok(r) => Some(r),
                // Arugula #1909: a personal project's home is its account's
                // zone's, which only control's row names: none, and nothing
                // starts, with control's reason.
                Err(e) if p.person.is_some() => {
                    return Err(format!("no chief of staff for your personal projects: {e}"));
                }
                Err(_) => None,
            };
            let session = row.as_ref().map(|r| r.session.clone()).unwrap_or_else(|| chief_session(&p.id));
            (before, olds) = self.chief_before(p, &session, row.as_ref()).await;
            // Arugula #2450: one start however often it's asked, a reload's
            // or a second window's: the one running here, whether its start
            // has finished or not, is the answer.
            if a.keep
                && let Some(&running) = olds.first()
            {
                return self.chief_kept(running, p, &session, row.as_ref(), before.as_ref());
            }
            let prompt = match before.as_ref().map(handover) {
                Some(h) if a.prompt.trim().is_empty() => h,
                Some(h) => format!("{h}\n\n{}", a.prompt),
                None => a.prompt.clone(),
            };
            // First run v2 (Arugula #2452): a chief of staff with none
            // before it opens with its first conversation, while the switch
            // is on. Off, its prompt is today's, byte for byte.
            a.prompt = match opens_first_run(self.app.control.state_dir(), before.is_some()) {
                true => crate::mcp::registry::chief_of_staff_first_run_prompt(&prompt)?,
                false => crate::mcp::registry::chief_of_staff_prompt(&prompt)?,
            };
            a.title = Some(title);
            chief_name = Some(session);
            project = Some(p.id.clone());
        }
        // Arugula #1945: one nothing places (Start on the Overview names no
        // session and no pane beside it) opens in its room's project, not
        // the machine's first session, whose project the pane would show.
        let chief_tab = match (&staff, beside, &a.session, &a.title) {
            (Some(p), None, None, Some(title)) => {
                let home = row.as_ref().map_or(p.id.clone(), |r| r.project.clone());
                let (session, new) = self.chief_tab(&home, title).await;
                a.session = Some(session.clone());
                Some((session, new, home))
            }
            _ => None,
        };
        // Any ACP agent server may have none of Arugula's tools, which
        // these name.
        let tooled = !matches!(a.agent, AgentKind::Acp);
        if let (Some(i), true) = (&issue, tooled) {
            a.prompt = crate::mcp::registry::issue_agent_prompt(i, None, &a.prompt);
        } else if lead {
            a.prompt = crate::mcp::registry::board_lead_prompt(None, &a.prompt)?;
        }
        let mut config = json!({ "agent": agent, "prompt": a.prompt });
        if let Some(o) = &owned {
            config["cwd"] = json!(o.path);
            config["worktree"] = json!(o);
        }
        if let Some(i) = &issue {
            config["work"] = json!({ "issue": i });
            // Arugula #771: its "#N" is in the issue's project, whatever
            // its clone is linked to.
            if let Some(p) = &project {
                config["work"]["project"] = json!(p);
            }
        } else if let (Some(p), None) = (&project, &inferred) {
            // A project named alone: the agent's current one.
            config["work"] = json!({ "project": p });
        }
        if let Some(c) = &a.command {
            config["command"] = json!(c);
        }
        if let Some(r) = recipe {
            config["recipe"] = json!(r);
        }
        if let Some(m) = &a.model {
            config["model"] = json!(m);
        }
        if let Some(t) = a.title.as_ref().filter(|t| !t.trim().is_empty()) {
            config["title"] = json!(t.trim());
        }
        if let Some(s) = &chief_name {
            config["session"] = json!(s);
            // The recipe it starts on (Arugula #2167): a wake gives it a
            // newer one.
            config["recipe_mark"] = json!(arugulad_base::chief_recipe::current());
        }
        // Its row, so a restarted daemon still knows its character (Arugula
        // #1910): its calls carry the character's credential. No secret.
        if let Some(r) = &row {
            config["character"] = json!({ "id": r.id, "template": r.template, "zone": r.zone, "project": r.project });
        }
        if let Some(c) = a.cwd.as_ref().filter(|_| a.worktree.is_none()) {
            config["cwd"] = json!(c);
        }
        // #163: a lead pre-authorizing what it hands out.
        if !a.allow.is_empty() {
            config["allow"] = a.allow.iter().map(|t| json!({ "tool": t })).collect();
        }
        if let Some(m) = &a.permission_mode {
            config["permission_mode"] = json!(m);
        }
        if a.user_settings {
            config["user_settings"] = json!(true);
        }
        // #379: Claude Code's login is the caller's (`arugula mcp` says
        // its client's directory), not the daemon's default one. Without
        // it, a block beside an agent or a pane takes theirs (the mux).
        if matches!(a.agent, AgentKind::Claude | AgentKind::Acp)
            && !a.vm
            && host.is_none()
            && let Some(d) = self.claude_config_dir()
        {
            config["claude_config_dir"] = json!(d);
        }
        // Arugula #2464: a chief of staff's first prompt waits until it
        // leads its staff room (below), so its first tool call always has
        // its character's credential: control mints one only for the lead.
        let first = match chief_name {
            Some(_) => config.as_object_mut().and_then(|c| c.remove("prompt")),
            None => None,
        };
        let req = OpenRequest {
            kind: BlockType::Agent,
            config,
            session: if beside.is_none() { a.session.clone() } else { None },
            split: beside,
            from_pane: beside,
            vm: a.vm,
            image: None,
            host: if a.vm { None } else { host },
            local: false,
            project: None,
            issue: None,
        };
        // The caller's name: its session holds the row from now (Arugula
        // #765), and its own hold is no claim.
        let session = match self.own_pane() {
            Some(p) if issue.is_some() => arugulad_base::agent_mentions::session_name(self.app, p).await,
            _ => None,
        };
        // A row another machine's agent or another session holds refuses the
        // start before a pane opens; the 409 at attach still catches a race.
        if let (Some(i), false) = (&issue, a.take)
            && let Some(held) = arugulad_base::board_attach::held(self.app, home.clone(), i, session.clone()).await
        {
            return Err(format!("{held}; no agent was started"));
        }
        // A recipe it can't wear in its folder refuses the start (Arugula
        // #2232), rather than opening a block that only says so.
        if let (Some(r), Some(dir), false, None) = (recipe, req.config["cwd"].as_str(), a.vm, host)
            && let Err(why) = crate::lab_hooks::labs().find_recipe(
                self.app.control.state_dir(),
                std::path::Path::new(dir),
                &arugula_mux::sys::home(),
                r,
            )
        {
            if let (Some(w), Ok(runner)) = (&owned, crate::worktree::local(self.app).await) {
                crate::worktree::settle(&runner, w).await;
            }
            return Err(format!("can't wear {r}: {why}; no agent was started"));
        }
        let block = match self.open_for(req, None, issue.clone()).await {
            Ok(b) => b,
            Err(e) => {
                // Nothing runs there: take back the worktree this made, by
                // close's own rule (it's clean and at its base).
                if let (Some(w), Ok(runner)) = (&owned, crate::worktree::local(self.app).await) {
                    crate::worktree::settle(&runner, w).await;
                }
                return Err(e);
            }
        };
        if let Some((session, true, home)) = &chief_tab {
            arugulad_base::approvals::put_in_project(self.app, session, home).await;
        }
        // Arugula #1501: the chief of staff it replaces still runs, and is
        // closed only once this one has started; one that couldn't start is
        // closed instead, leaving the project its chief of staff.
        if chief_name.is_some()
            && let Err(why) = self.chief_started(block).await
        {
            let _ = crate::mcp::ops::call::<ClosePane>(self, json!({ "pane": block })).await;
            let kept = match olds.is_empty() {
                true => String::new(),
                false => {
                    let panes: Vec<String> = olds.iter().map(|p| format!("%{p}")).collect();
                    format!(" The one in {} still runs and leads.", panes.join(", "))
                }
            };
            return Err(format!(
                "Your chief of staff couldn't start: {}. Its block (%{block}) is closed.{kept}",
                chief_why(&why)
            ));
        }
        let mut tail =
            owned.as_ref().map(|w| format!(", in worktree {} (branch {})", w.path, w.branch)).unwrap_or_default();
        let on = match (&issue, &inferred) {
            (Some(i), _) => match self.on_issue(i, block, a.take, home, session).await {
                Ok(on) => Some(on),
                Err(held) => {
                    // The row is held: this agent isn't started.
                    let _ = crate::mcp::ops::call::<ClosePane>(self, serde_json::json!({ "pane": block })).await;
                    return Err(held);
                }
            },
            (None, Some((i, branch))) => self.on_inferred(i, branch, block, home).await,
            (None, None) => None,
        };
        // Arugula #1854: said up front, so a lead doesn't hand it browser
        // work it can't do.
        if matches!(a.agent, AgentKind::Claude) {
            tail.push_str(&format!(", {NO_BROWSER}"));
        }
        if let Some(on) = &on {
            tail.push_str(&format!(". {}", on.said));
        }
        let mut chief_of_staff = match (&staff, &chief_name) {
            (Some(p), Some(name)) => Some(self.lead_staff(block, p, name, row.as_ref(), before, olds).await),
            _ => None,
        };
        // It leads (or its recipe takes the lead on its turn): now its first
        // prompt, queued as the block's config would have queued it.
        if let Some(text) = first.as_ref().and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
            let sent = match self.app.mux.api(|r| Api::Block(block, r)).await.flatten() {
                Some(b) => b.call("send", json!({ "text": text })).await.map(drop),
                None => Err("its block is gone".into()),
            };
            if let Err(e) = sent {
                tail.push_str(&format!(". Its first prompt wasn't sent ({e}): prompt_agent %{block} sends it"));
            }
        }
        if let Some(c) = &mut chief_of_staff {
            tail.push_str(&format!(". {}", c.said));
            // Arugula #2168: what web Start's card would have asked for,
            // named, so the caller tells its person; never granted here.
            if let (Some(t), Some(p)) = (character, &staff) {
                let (missing, said) = self.chief_grants(t, p).await;
                c.missing_grants = missing;
                if let Some(said) = said {
                    tail.push_str(&format!(". {said}"));
                }
            }
        }
        // Posts held for it while no chief of staff ran here (Arugula #1765).
        if let Some(name) = &chief_name {
            let held = arugulad_base::agent_mentions::deliver_held(self.app, block, name).await;
            if held > 0 {
                tail.push_str(&format!(". {held} post(s) held for it while it wasn't running are its next prompts"));
            }
        }
        done(
            format!(
                "Started an agent in %{block}{tail}; wait on it (until needs_input or idle): the answer has its last message and the work it left; read_output for its transcript"
            ),
            results::StartedAgent {
                block: Some(block),
                issue: on,
                chief_of_staff,
                mcp: Some(self.started_mcp(block).await),
                agent_session: None,
            },
        )
    }

    /// `start_agent` `keep` (Arugula #2450): the chief of staff already
    /// running here in `block`, as a start would answer for it, with
    /// nothing started or closed. It leads when the room's lead is a
    /// session on this machine; else its recipe takes the lead on its turn.
    fn chief_kept(
        &self,
        block: PaneId,
        project: &crate::mcp::issues::Chosen,
        session: &str,
        row: Option<&AgentCharacter>,
        before: Option<&(String, Before)>,
    ) -> Out {
        let lead = matches!(before, Some((_, Before::Here { .. })));
        let place = chief_place(project);
        let said = match lead {
            true => format!(
                "Your chief of staff already runs here in %{block} and leads your person's staff room in {place}: nothing new started"
            ),
            false => format!(
                "Your chief of staff already runs here in %{block}: nothing new started. It takes the lead of your person's staff room in {place} on its turn"
            ),
        };
        done(
            format!("{said}."),
            results::StartedAgent {
                block: Some(block),
                issue: None,
                chief_of_staff: Some(results::StartedChief {
                    character: row.map(|r| r.id.clone()),
                    project: project.id.clone(),
                    session: session.to_owned(),
                    lead,
                    said,
                    lead_why: (!lead).then(|| "it's still starting".to_owned()),
                    moved_from: None,
                    closed: vec![],
                    missing_grants: vec![],
                }),
                mcp: None,
                agent_session: None,
            },
        )
    }

    /// `start_agent` `recipe` chief-of-staff (Arugula #1338): the block just
    /// started leads the person's staff room in the project, by its session's
    /// name (`name`, by the project's id). Here, not on its first turn: its first wake then
    /// finds itself the lead, and a person's post in staff reaches it from
    /// the start. If control refuses, the block stays, and its recipe takes
    /// the lead on its first wake, which says why if it can't.
    ///
    /// The lead it takes was another's (Arugula #1340): one on another
    /// machine is told first, while it still leads, so control tells it; a
    /// hosted one is stopped. The blocks here it replaces (`olds`) are
    /// closed last, once it leads (Arugula #1501).
    async fn lead_staff(
        &self,
        block: arugula_proto::PaneId,
        project: &crate::mcp::issues::Chosen,
        name: &str,
        row: Option<&AgentCharacter>,
        before: Option<(String, Before)>,
        olds: Vec<arugula_proto::PaneId>,
    ) -> results::StartedChief {
        let session = arugulad_base::agent_mentions::session_name(self.app, block).await.unwrap_or_else(|| name.into());
        let moved_from = match before {
            Some((room, b)) => Some(self.stand_down(&room, b, &session).await),
            None => None,
        };
        // Its conversation, once the block has one (Arugula #1575): its
        // recipe takes the lead again on its first wake, with it.
        let conversation = arugulad_base::agent_mentions::conversation(self.app, block).await;
        let led = match row {
            Some(r) => crate::mcp::registry::lead_home(self.app, &r.room.id, &session, conversation.as_deref()).await,
            None => crate::mcp::registry::lead_staff(self.app, &project.id, &session, conversation.as_deref()).await,
        };
        let place = chief_place(project);
        let (lead, said, lead_why) = match led {
            Ok(_) => {
                (true, format!("It leads your person's staff room in {place}: their posts there are its prompts"), None)
            }
            Err(e) => (
                false,
                format!("It doesn't lead your person's staff room in {place} ({e}): it tries again on its first turn"),
                Some(e.to_string()),
            ),
        };
        let mut said = match &moved_from {
            Some(m) => format!("{said}. {}", m.said),
            None => said,
        };
        // Arugula #1856: closed as the recipe's handover, not by the
        // caller's reach, so no block here goes on under the same name. The
        // caller's own block, a chief of staff starting its replacement,
        // closes once this answer has reached it.
        let mut closed = vec![];
        let mine = self.own_pane();
        for pane in olds.into_iter().filter(|p| *p != block) {
            if Some(pane) == mine {
                let app = self.app.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(arugulad_base::chief::REPLACED_SELF_CLOSES).await;
                    arugulad_base::chief::close_replaced(&app, pane).await;
                });
                closed.push(pane);
            } else if arugulad_base::chief::close_replaced(self.app, pane).await {
                closed.push(pane);
            }
        }
        if !closed.is_empty() {
            let panes: Vec<String> = closed.iter().map(|p| format!("%{p}")).collect();
            said.push_str(&format!(". Closed {} here, going by its name", panes.join(", ")));
        }
        if let Some(me) = mine.filter(|m| closed.contains(m)) {
            said.push_str(&format!(" (%{me}, yours, in a moment: the new one carries on)"));
        }
        let character = row.map(|r| r.id.clone());
        results::StartedChief {
            character,
            project: project.id.clone(),
            session,
            lead,
            said,
            lead_why,
            moved_from,
            closed,
            missing_grants: vec![],
        }
    }

    /// Who leads the person's staff room in `project` now (Arugula #1340),
    /// with the room's id: None when nobody does, or control can't say.
    /// And the blocks here the chief of staff about to start as `session`
    /// replaces, left running until it has started (Arugula #1501): the
    /// lead's block, when it's on this machine, and any other agent block
    /// here going by `session`, since posts reach a lead by its session's
    /// name, and one name is one session. So is one of this project's going
    /// by its name-based title, a chief of staff from before sessions went
    /// by the project's id (Arugula #1457). Another project's block is never
    /// one of them.
    ///
    /// With its character's `row` (Arugula #1907), the room is the row's, and
    /// a block here is the one it replaces by the row, too: one whose session
    /// this daemon knows as the same character.
    async fn chief_before(
        &self,
        project: &crate::mcp::issues::Chosen,
        session: &str,
        row: Option<&AgentCharacter>,
    ) -> (Option<(String, Before)>, Vec<PaneId>) {
        let (title, project) = (chief_title(chief_place(project)), project.id.as_str());
        let room = match row {
            Some(r) => serde_json::to_value(&r.room).unwrap_or_default(),
            None => match crate::mcp::registry::staff_room(self.app, project).await {
                Ok(room) => room,
                Err(_) => return (None, vec![]),
            },
        };
        let Some(id) = room["id"].as_str().map(str::to_owned) else { return (None, vec![]) };
        let lead = &room["lead"];
        let led = lead["session"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        let me = self.app.control.enrolled().map(|e| e.keys.id());
        let here = led.is_some() && me.is_some() && lead["machine"].as_str() == me.as_deref();
        let names = [Some(session), led.as_deref().filter(|_| here)];
        let mut olds = vec![];
        let same = |name: &str| {
            let of = self.app.characters.of(name).and_then(|c| c.row);
            row.is_some_and(|r| of.is_some_and(|(id, _)| id == r.id))
        };
        for (pane, name) in arugulad_base::agent_mentions::session_names(self.app, None).await {
            let agent = self.app.mux.api(|r| Api::Block(pane, r)).await.flatten();
            // This home's from before Characters (Arugula #2167): no
            // `character` in its config, its session by a project's id, the
            // room's or the row's. One mid-turn is left running: a wake
            // says in staff that two run here.
            let this_home = agent.as_ref().is_some_and(|b| {
                let (config, homes) = (b.config(), [Some(project), row.map(|r| r.project.as_str())]);
                config["character"].is_null()
                    && b.state()["status"] != "working"
                    && arugulad_base::characters::of_config(&self.app.characters, &config).is_some_and(|c| {
                        c.template.word == arugula_proto::characters::COS
                            && homes.iter().flatten().any(|h| *h == c.project)
                    })
            });
            let by_name = names.iter().flatten().any(|n| n.eq_ignore_ascii_case(&name)) || same(&name) || this_home;
            if !(by_name || name.eq_ignore_ascii_case(&title)) {
                continue;
            }
            let theirs = agent.as_ref().and_then(|b| b.config()["work"]["project"].as_str().map(str::to_owned));
            // Another project's is never this one's, unless it's the
            // session of this zone's home, as for each of a person's
            // personal projects (Arugula #1909); one with none goes by its
            // session's name alone.
            let home = this_home || row.is_some_and(|r| r.session.eq_ignore_ascii_case(&name));
            let ours = match theirs.as_deref().filter(|p| !p.is_empty()) {
                Some(p) => p == project || home,
                None => by_name,
            };
            if agent.is_some_and(|b| b.kind() == BlockType::Agent) && ours {
                olds.push(pane);
            }
        }
        let Some(session) = led else { return (None, olds) };
        let before = if here {
            Before::Here { session }
        } else if session.starts_with("ses_") {
            Before::Hosted { session }
        } else {
            Before::Machine { machine_name: lead["machine_name"].as_str().unwrap_or_default().to_owned(), session }
        };
        (Some((id, before)), olds)
    }

    /// The person's character of template `t` for `project` (Arugula
    /// #1907), as Arugula cloud has it, made the first time: what this
    /// daemon now knows its session by. Why not when control can't say, or
    /// is from before rows (no such route): a team project's session then
    /// goes by the project's id, a legacy name control backfilled a row for.
    async fn character_row(
        &self,
        t: &arugula_proto::characters::Template,
        project: &crate::mcp::issues::Chosen,
    ) -> Result<AgentCharacter, String> {
        let v = crate::mcp::registry::character(self.app, &t.word, &project.id).await?;
        let r: AgentCharacter = serde_json::from_value(v).map_err(|e| format!("control's character: {e}"))?;
        let learned = arugulad_base::characters::Row {
            id: r.id.clone(),
            template: r.template.clone(),
            zone: r.zone.clone(),
            project: r.project.clone(),
        };
        self.app.characters.learn(&r.session, learned);
        Ok(r)
    }

    /// The session a chief of staff that nothing places opens in (Arugula
    /// #1945): one here in `project` already, the one named `title` first,
    /// by its id; else a new one by `title` (numbered when another
    /// project's session has it), to put in `project` once it's open.
    /// Whether it's new.
    async fn chief_tab(&self, project: &str, title: &str) -> (String, bool) {
        let all = self.app.mux.api(Api::Sessions).await.unwrap_or_default();
        let mut there: Vec<_> = all.iter().filter(|s| s.project.as_ref().is_some_and(|p| p.id == project)).collect();
        there.sort_by_key(|s| s.name != title);
        if let Some(s) = there.first() {
            return (s.id.to_string(), false);
        }
        let taken = |n: &str| all.iter().any(|s| s.name == n || s.id.to_string() == n);
        let name = (1..)
            .map(|i| if i == 1 { title.to_owned() } else { format!("{title} ({i})") })
            .find(|n| !taken(n))
            .unwrap_or_else(|| title.to_owned());
        (name, true)
    }

    /// Whether the chief of staff just opened in `block` started (Arugula
    /// #1501): its agent server is up and its session open, or why not. One
    /// still starting after a minute is taken as started.
    async fn chief_started(&self, block: PaneId) -> Result<(), String> {
        let deadline = Instant::now() + CHIEF_START;
        loop {
            let Some(b) = self.app.mux.api(|r| Api::Block(block, r)).await.flatten() else {
                return Err("its block is gone".into());
            };
            let state = b.state();
            match state["status"].as_str() {
                Some("exited" | "stopped") => {
                    return Err(state["error"].as_str().unwrap_or("the agent stopped").to_owned());
                }
                Some("starting") if Instant::now() < deadline => {}
                // Arugula #2426: installing its adapter, which may take
                // npm's while: it's waited for, up to npm's timeout.
                Some("starting")
                    if state["installing"] == true
                        && Instant::now() < deadline + arugulad_base::agent::adapters::npm_timeout() => {}
                _ => return Ok(()),
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The staff room's lead before (Arugula #1340) is told it no longer
    /// leads, by `by`, the session taking over, and said.
    async fn stand_down(&self, room: &str, before: Before, by: &str) -> results::MovedFrom {
        let registry = crate::mcp::registry::stand_down;
        match before {
            Before::Machine { machine_name, session } => {
                let on = if machine_name.is_empty() { "another machine".to_owned() } else { machine_name.clone() };
                let notice = format!(
                    "Your chief of staff moves here, to {by}. {session} on {on}: you no longer lead this room. Stand down, and post your place in the log here. If your notes are a file, post its JSON here too, whole, in a code block, before you delete it: your notes move to {by}."
                );
                let (how, said) = match registry(self.app, room, &session, &notice, by).await {
                    Ok(_) => (
                        "told",
                        format!(
                            "{session} on {on} led it before: it's told to stand down and hand over its place in the log in staff"
                        ),
                    ),
                    Err(e) => (
                        "not_told",
                        format!(
                            "{session} on {on} led it before, and couldn't be told to stand down ({e}): it stands down at its next wake, when it finds it no longer leads"
                        ),
                    ),
                };
                results::MovedFrom { machine_name, session, how: how.into(), said }
            }
            Before::Hosted { session } => {
                let notice = format!("Your chief of staff moved to {by}, on one of your machines");
                let (how, said) = match registry(self.app, room, &session, &notice, by).await {
                    Ok(_) => ("stopped", format!("Hosted session {session} led it before: it's stopped")),
                    Err(e) => (
                        "not_stopped",
                        format!(
                            "Hosted session {session} led it before, and couldn't be stopped ({e}): stop it from its card"
                        ),
                    ),
                };
                results::MovedFrom { machine_name: String::new(), session, how: how.into(), said }
            }
            Before::Here { session } => {
                let said = format!("{session} on this machine led it before: its notes Doc carries on");
                results::MovedFrom { machine_name: String::new(), session, how: "here".into(), said }
            }
        }
    }

    /// `close`: here, or with `to` another machine's agent a ladder start
    /// opened (Arugula #1438).
    async fn close(&self, args: Value) -> Out {
        let to = args.get("to").and_then(Value::as_str).unwrap_or_default().to_owned();
        if !to.trim().is_empty() {
            let pane = parse::<crate::mcp::tools::CloseArgs>(args.clone())?.pane.id()?;
            if let Some(stopped) = arugulad_base::ladder::stop(self.app, &to, pane).await? {
                return closed_there(pane, stopped);
            }
        }
        crate::mcp::ops::call::<ClosePane>(self, args).await
    }

    /// `start_agent {board}` (aru-143): a ladder start, here or on another
    /// of the person's machines, under the board's grant.
    async fn start_for_board(&self, a: StartAgentArgs) -> Out {
        let others = [
            (!matches!(a.agent, AgentKind::Claude), "agent"),
            (a.command.is_some(), "command"),
            (a.character.is_some(), "character"),
            (a.model.is_some(), "model"),
            (a.title.is_some(), "title"),
            (a.beside.is_some(), "beside"),
            (a.vm, "vm"),
            (a.chat, "chat"),
            (a.worktree.is_some(), "worktree"),
            (a.project.is_some(), "project"),
        ];
        let given: Vec<&str> = others.iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect();
        if !given.is_empty() {
            return Err(format!(
                "a start for a board takes prompt, recipe, issue, take, cwd, session, to, cloud_workspace, permission_mode, allow and user_settings, not {}",
                given.join(", ")
            ));
        }
        let dir = match &a.cwd {
            Some(c) => Some(c.clone()),
            None => self.own_dir().await,
        };
        let repo = match &dir {
            Some(d) => origin_repo(d).await,
            None => None,
        };
        let by_session = match self.own_pane() {
            Some(p) => arugulad_base::agent_mentions::session_name(self.app, p).await,
            None => None,
        };
        let blank = |o: Option<String>| o.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let ask_board = a.board.clone().unwrap_or_default().trim().to_owned();
        let ask_issue = blank(a.issue.clone());
        let mut to = blank(a.to);
        let mut workspace = blank(a.cloud_workspace.clone());
        // `to` a Cloud workspace is a start on it (Arugula #1876).
        if workspace.is_none()
            && let Some(t) = &to
            && let Some(w) = arugulad_base::ladder::workspace_named(self.app, t).await
        {
            (workspace, to) = (Some(w), None);
        }
        let ask = arugulad_base::ladder::Ask {
            machine: to,
            board: ask_board.clone(),
            rung: None,
            issue: blank(a.issue),
            recipe: blank(a.recipe),
            repo,
            cwd: dir,
            prompt: a.prompt,
            session: blank(a.session),
            title: None,
            by_session,
            permission_mode: blank(a.permission_mode),
            allow: a.allow,
            user_settings: a.user_settings,
            take: a.take,
            block: self.own_pane().map(|p| p.to_string()),
        };
        if let Some(w) = workspace {
            let s = arugulad_base::ladder::start_session(self.app, ask, &w).await?;
            let (text, started) = session_started(s, &ask_board, ask_issue.as_deref().unwrap_or_default());
            return done(text, started);
        }
        let started = Box::pin(arugulad_base::ladder::start(self.app, ask)).await?;
        // Opened here, it's this caller's: it reads and closes what it
        // started, in whatever tab (Arugula #1474). Another machine's block
        // isn't a pane here.
        if self.app.control.enrolled().is_some_and(|e| e.keys.id() == started.id) {
            self.started_for(started.block, Some(ask_board).filter(|b| !b.is_empty()), ask_issue).await;
        }
        done(
            format!(
                "Started an agent on {} in %{} (session {}, in {}), {NO_BROWSER}: {}. Its block is that machine's: its board row shows it",
                started.machine, started.block, started.session, started.cwd, started.said
            ),
            started,
        )
    }

    /// The folder the caller works in: its pane's, or an agent block's own,
    /// which its pane doesn't say (Arugula #2232).
    async fn own_dir(&self) -> Option<String> {
        let p = self.own_pane()?;
        let info = self.readable(p).await.ok()?.info;
        if let Some(c) = info.cwd.filter(|c| !c.trim().is_empty()) {
            return Some(c);
        }
        let b = self.app.mux.api(|r| Api::Block(p, r)).await.flatten()?;
        b.state()["cwd"].as_str().filter(|c| !c.trim().is_empty()).map(str::to_owned)
    }

    /// What the agent just started can reach (Arugula #836): its MCP servers
    /// as its block says them, and this machine's grants over projects, so a
    /// lead can tell a missing server from a missing grant.
    async fn started_mcp(&self, block: arugula_proto::PaneId) -> results::StartedMcp {
        let state = match self.app.mux.api(|r| Api::Block(block, r)).await.flatten() {
            Some(b) => b.state(),
            None => Value::Null,
        };
        let m = &state["mcp"];
        let servers = m["servers"]
            .as_array()
            .map(|a| a.iter().filter_map(|n| n.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let (grants, grants_note) = self.grants_held().await;
        results::StartedMcp {
            servers,
            arugula: m["arugula"] == true,
            note: m["note"].as_str().map(str::to_owned),
            grants,
            grants_note,
        }
    }

    /// The grants a character's template needs over `project` and its
    /// person's DMs that this machine doesn't hold (Arugula #2168), and a
    /// sentence for the caller: what's missing and who gives it, or why
    /// it isn't known.
    async fn chief_grants(
        &self,
        t: &arugula_proto::characters::Template,
        project: &crate::mcp::issues::Chosen,
    ) -> (Vec<results::MissingGrant>, Option<String>) {
        if self.app.control.enrolled().is_none() {
            return (vec![], None);
        }
        let (boards, (_, threads, _, _)) =
            tokio::join!(crate::mcp::registry::boards_reach(self.app), crate::mcp::registry::reach(self.app));
        if !threads.answered {
            return (vec![], Some(format!("Whether it has the grants it needs isn't known ({})", threads.note)));
        }
        let missing = grants_missing(t, &project.id, &project.name, &threads.scopes, &boards.projects);
        let said = (!missing.is_empty()).then(|| missing_said(&missing));
        (missing, said)
    }

    /// The powers this machine's grants give, a line per project, and why
    /// they're unknown when control wasn't asked or didn't answer.
    async fn grants_held(&self) -> (Vec<String>, Option<String>) {
        use std::collections::{BTreeMap, BTreeSet};
        if self.app.control.enrolled().is_none() {
            return (vec![], Some("This machine isn't joined to Arugula cloud, so it holds no grants".into()));
        }
        let (boards, (_, threads, runs, trackers)) =
            tokio::join!(crate::mcp::registry::boards_reach(self.app), crate::mcp::registry::reach(self.app));
        let mut by: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut add = |name: &str, powers: &[String]| {
            by.entry(name.to_owned()).or_default().extend(powers.iter().cloned());
        };
        for t in threads.scopes.iter().filter(|t| t.kind == "project") {
            add(&t.name, &t.powers);
        }
        for p in &runs.projects {
            add(&p.name, &p.powers);
        }
        for p in &boards.projects {
            add(&p.name, &p.powers);
        }
        for p in &trackers.projects {
            add(&p.name, &["trackers.write".to_owned()]);
        }
        let silent: Vec<&str> = [(threads.answered, "threads"), (runs.answered, "runs"), (boards.answered, "boards")]
            .into_iter()
            .filter(|(a, _)| !a)
            .map(|(_, n)| n)
            .collect();
        let note = (!silent.is_empty())
            .then(|| format!("Control didn't answer for {}: those grants are unknown, not missing", silent.join(", ")));
        let lines =
            by.into_iter().map(|(p, w)| format!("{p}: {}", w.into_iter().collect::<Vec<_>>().join(", "))).collect();
        (lines, note)
    }

    /// `start_agent {issue}`: attach the block to the issue's row, and say
    /// what became of it. The block keeps its issue either way.
    /// A row another machine's agent holds (Arugula #404) refuses the start,
    /// unless `take`: the answer is the refusal, which names the holder.
    async fn on_issue(
        &self,
        issue: &str,
        block: arugula_proto::PaneId,
        take: bool,
        home: Option<String>,
        session: Option<String>,
    ) -> Result<results::StartedOn, String> {
        use arugulad_base::board_attach::NotKept;
        // The caller started it (Arugula #1678): told its agent's posts in
        // the issue's thread, as it holds the row.
        let starter = session.clone();
        Ok(match arugulad_base::board_attach::keep(self.app, home, issue, block, take, session, starter).await {
            Ok(boards) if boards.is_empty() => results::StartedOn {
                issue: issue.to_owned(),
                boards: vec![],
                said: format!("It is on {issue}, but no board of the project has a row for it, so it is on none."),
            },
            Ok(boards) => started_on(issue, "", boards),
            Err(NotKept::Claimed(why)) => return Err(format!("{why}; no agent was started")),
            Err(NotKept::Why(why)) => results::StartedOn {
                issue: issue.to_owned(),
                boards: vec![],
                said: format!("It is on {issue}, but not attached to a row: {why}."),
            },
        })
    }

    /// `start_agent` with no `issue`: the issue a worktree's branch names
    /// (`feat/357-…`), attached if a board has a row for it. Nothing is said
    /// of one that isn't, or that can't be attached.
    async fn on_inferred(
        &self,
        issue: &str,
        branch: &str,
        block: arugula_proto::PaneId,
        home: Option<String>,
    ) -> Option<results::StartedOn> {
        let boards = arugulad_base::board_attach::keep_inferred(self.app, home, issue, block).await;
        (!boards.is_empty()).then(|| started_on(issue, &format!(" (from the branch {branch})"), boards))
    }

    /// `start_agent`'s issue, resolved (#430): `iss_…` becomes `#N`; the
    /// project that holds it, if one does, else the current project (the
    /// one resolver's, `Call::chosen_project`, with the agent's `cwd` for
    /// its repo) unless only control's default chose it, which also holds
    /// the project of the issue a worktree's branch names, when there is no
    /// `issue` and a project holds that issue. A `project` named is the
    /// agent's, and holds its `#N`.
    async fn issue_of_start(
        &self,
        a: &StartAgentArgs,
        issue: Option<String>,
    ) -> Result<(Option<String>, Option<String>, Option<(String, String)>), String> {
        let named = a.project.as_deref().map(str::trim).filter(|p| !p.is_empty());
        if issue.is_none() && a.worktree.is_none() {
            return match named {
                Some(p) => Ok((None, Some(self.current_project(Some(p)).await?), None)),
                None => Ok((None, None, None)),
            };
        }
        let dir = match &a.cwd {
            Some(c) => Some(c.clone()),
            None => self.own_dir().await,
        };
        let chosen = match named {
            Some(p) => Some(self.chosen_project(Some(p)).await?),
            None => self.chosen_project_in(None, dir.as_deref()).await.ok(),
        };
        let current = chosen.as_ref().map(|c| c.id.clone());
        // Control's default isn't kept as the agent's project: its own
        // session and repo choose for it.
        let kept = chosen.filter(|c| !c.is_personal_by_default()).map(|c| c.id);
        let by =
            async |issue: &str| arugulad_base::board_attach::issue_project(self.app, issue, current.as_deref()).await;
        match issue {
            Some(i) if named.is_some() && !i.starts_with("iss_") => Ok((Some(i), kept, None)),
            Some(i) => match by(&i).await? {
                Some((p, n)) => Ok((Some(n), Some(p), None)),
                None => Ok((Some(i), kept, None)),
            },
            None => {
                let branch = a.worktree.as_ref().map(|w| w.branch.trim()).unwrap_or_default();
                let Some(n) = arugulad_base::board_attach::issue_of_branch(branch) else {
                    return Ok((None, None, None));
                };
                Ok(match by(&format!("#{n}")).await {
                    Ok(Some((p, i))) => (None, Some(p), Some((i, branch.to_owned()))),
                    _ => (None, None, None),
                })
            }
        }
    }

    /// `start_agent {worktree}`: the new branch's worktree, in the repo that
    /// holds cwd (else the caller's pane's directory). Local only.
    async fn make_worktree(
        &self,
        a: &StartAgentArgs,
        w: &WorktreeArgs,
        remote: bool,
    ) -> Result<crate::worktree::Owned, String> {
        if a.vm || remote || self.on_machine().await? {
            return Err("worktree is for an agent on this machine: not a VM or another host's".into());
        }
        let branch = match (w.branch.trim(), a.issue.as_deref().and_then(IssueRef::parse)) {
            ("", None) => return Err("worktree needs a branch name".into()),
            ("", Some(i)) => suggest_branch(i.number(), a.title.as_deref().unwrap_or(&a.prompt)),
            (b, _) => b.to_owned(),
        };
        let branch = branch.as_str();
        let dir = match &a.cwd {
            Some(c) => c.clone(),
            None => self.own_dir().await.ok_or("worktree needs cwd: a directory inside a git repo")?,
        };
        let runner = crate::worktree::local(self.app).await?;
        let base = w.base.as_deref().map(str::trim).unwrap_or_default();
        let made = crate::worktree::make(&runner, &dir, branch, base, "", true).await?;
        Ok(crate::worktree::Owned { repo: made.repo, path: made.path, branch: branch.to_owned(), base: made.base })
    }

    /// `start_agent {chat: true}`: a chat block, Claude Code with no tools.
    async fn start_chat(
        &self,
        a: StartAgentArgs,
        beside: Option<arugula_proto::PaneId>,
        host: Option<arugula_proto::MachineId>,
    ) -> Out {
        let agent_only = [
            (!matches!(a.agent, AgentKind::Claude), "agent"),
            (a.command.is_some(), "command"),
            (a.recipe.is_some(), "recipe"),
            (a.character.is_some(), "character"),
            (a.cwd.is_some(), "cwd"),
            (!a.allow.is_empty(), "allow"),
            (a.permission_mode.is_some(), "permission_mode"),
            (a.user_settings, "user_settings"),
            (a.vm, "vm"),
            (a.worktree.is_some(), "worktree"),
            (a.issue.is_some(), "issue"),
        ];
        if let Some((_, k)) = agent_only.iter().find(|(set, _)| *set) {
            return Err(format!("{k} is an agent's: a chat is Claude with no tools, in a folder of its own"));
        }
        if host.is_some() {
            self.share_my_machine().await;
        }
        let mut config = json!({ "agent": "claude", "prompt": a.prompt });
        if let Some(m) = &a.model {
            config["model"] = json!(m);
        }
        if let Some(t) = a.title.as_ref().filter(|t| !t.trim().is_empty()) {
            config["title"] = json!(t.trim());
        }
        if host.is_none()
            && let Some(d) = self.claude_config_dir()
        {
            config["claude_config_dir"] = json!(d);
        }
        let req = OpenRequest {
            kind: BlockType::Chat,
            config,
            session: if beside.is_none() { a.session.clone() } else { None },
            split: beside,
            from_pane: beside,
            vm: false,
            image: None,
            host,
            local: false,
            project: None,
            issue: None,
        };
        let block = self.open(req).await?;
        done(
            format!("Started a chat in %{block}; wait on it (until idle), then read_output for its answer"),
            results::StartedAgent {
                block: Some(block),
                issue: None,
                chief_of_staff: None,
                mcp: Some(self.started_mcp(block).await),
                agent_session: None,
            },
        )
    }

    async fn prompt_agent(&self, a: PromptArgs) -> Out {
        use arugula_proto::{
            api::{PromptRequest, PromptResult},
            op::ops::PanePrompt,
        };
        let pane = a.pane.id()?;
        self.drivable(pane).await?;
        let limit = Call::limit(a.timeout);
        let cx = Cx { app: self.app, via: Via::Mcp(self.0) };
        let req =
            PromptRequest { text: a.text, answering: a.answering, stall: None, timeout: Some(limit.as_secs_f64()) };
        let fut = PanePrompt::handle(&cx, pane, req);
        let r = self.waiting(&format!("waiting for %{pane}'s turn"), limit, fut).await;
        // The handler has its own deadline, the same `limit`: whichever
        // fires first, the answer at the limit is the same.
        let r = match r {
            Some(r) => r.map_err(|e| e.http().1)?,
            None => return self.turn_not_yet(pane, limit).await,
        };
        if r == PromptResult::StillRunning {
            return self.turn_not_yet(pane, limit).await;
        }
        let summary = match &r {
            PromptResult::Done { turn: Some(t) } => {
                format!("%{pane} finished its turn: {}; read_output for the whole transcript", t.line())
            }
            PromptResult::Done { turn: None } => {
                format!("%{pane} finished its turn; read_output (screen: true for what it shows) for what it said")
            }
            PromptResult::NeedsInput { question, .. } => {
                format!("%{pane} asks: {}; agent_respond answers it", question.as_deref().unwrap_or("for someone"))
            }
            PromptResult::Blocked { question, .. } => format!(
                "%{pane} was already waiting on someone ({}), so nothing was typed; agent_respond answers it, or pass answering",
                question.as_deref().unwrap_or("a question")
            ),
            PromptResult::Stalled { why, .. } => format!("%{pane} stalled: {why}"),
            PromptResult::StillRunning => format!("%{pane} is still working: wait until idle"),
        };
        done(summary, results::PromptedAgent { result: r, pane })
    }

    async fn respond(&self, a: RespondArgs) -> Out {
        use arugula_proto::Action;
        let pane = a.pane.id()?;
        let p = self.drivable(pane).await?;
        let (action, content) = match a.action {
            Response::Restart => return self.restart_agent(pane, p.info.kind).await,
            Response::Allow => (Action::Allow, None),
            Response::Deny | Response::Skip => (Action::Deny, None),
            Response::Answer => {
                let answers = a.answers.clone().ok_or("answer needs answers: the question's fields, by name")?;
                (Action::Answer, Some(Value::Object(answers)))
            }
        };
        if let Some(o) = a.option.as_deref()
            && !matches!(o, "once" | "always")
        {
            return Err(format!("option {o}: once or always"));
        }
        let req = ActRequest {
            action,
            pane: Some(pane),
            panes: vec![],
            id: a.id.clone(),
            content,
            option: a.option.clone(),
            suggestion: None,
            message: a.message.clone(),
            text: None,
        };
        crate::api::act_as(self.app, pane, &req, self.driver()).await?;
        let did = match a.action {
            Response::Allow => "Allowed",
            Response::Deny => "Denied",
            Response::Answer => "Answered",
            Response::Skip => "Skipped",
            Response::Restart => unreachable!("restarted above"),
        };
        done(format!("{did} what %{pane} asked"), results::PaneOnly { pane })
    }

    /// `agent_respond` `restart` (Arugula #2289): as the block's Restart.
    async fn restart_agent(&self, pane: PaneId, kind: BlockType) -> Out {
        if !matches!(kind, BlockType::Agent | BlockType::Chat) {
            return Err(format!("%{pane} isn't an agent block: only an agent block restarts"));
        }
        let b = self.app.mux.api(|r| Api::Block(pane, r)).await.flatten().ok_or_else(|| format!("no block %{pane}"))?;
        b.call_by("restart", json!({}), Some(&self.by())).await?;
        done(
            format!("Restarted %{pane}'s agent on its conversation; wait until idle or needs_input"),
            results::PaneOnly { pane },
        )
    }

    async fn read_file(&self, a: ReadFileArgs) -> Out {
        let max = a.max_chars.unwrap_or(PAGE).clamp(200, PAGE_MAX);
        let pane = match (a.pane.as_ref().map(PaneArg::id).transpose()?, self.own_pane()) {
            (Some(p), _) => Some(p),
            (None, own) => own,
        };
        let mut path = a.path.clone();
        let mut cwd = None;
        if let Some(p) = pane {
            let info = self.contents_readable(p).await?;
            cwd = info.info.cwd;
            if !path.starts_with('/')
                && !path.starts_with('~')
                && let Some(cwd) = cwd.as_deref()
            {
                path = format!("{}/{path}", cwd.trim_end_matches('/'));
            }
        }
        // A read-only token reads in a pane's directory, nowhere else.
        let inside = match (self.scope(), &cwd) {
            (Scope::Read, Some(dir)) => Some(dir.as_str()),
            (Scope::Read, None) => {
                return Err("this token reads files in a pane's directory: give a pane that has one".into());
            }
            _ => None,
        };
        let offset = a.offset.unwrap_or(0);
        let (bytes, size) = crate::fs::read_on(self.app, pane, &path, offset, max as u64, inside).await?;
        if bytes.iter().take(8000).any(|b| *b == 0) {
            return Err(format!("{path} looks binary ({size} bytes); read_file reads text"));
        }
        // Whole characters only: a page may end mid-character.
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        let mut used = bytes.len();
        if text.ends_with('\u{fffd}') && (offset + bytes.len() as u64) < size {
            let cut = text.char_indices().last().map(|(i, _)| i).unwrap_or(0);
            text.truncate(cut);
            used = text.len().min(used);
        }
        let next = offset + used as u64;
        let more = next < size;
        let summary = if more {
            format!("{path}: bytes {offset}–{next} of {size}; more: call again with offset {next}")
        } else {
            format!("{path}: {size} bytes, to the end")
        };
        done(summary, results::FileRead { path, size, offset, next_offset: next, more, text })
    }

    // ------------------------------------------------------------ resources
    /// A resource's text: `arugula://history`, `arugula://pane/N/output`,
    /// `arugula://pane/N/screen` or `arugula://block/N`.
    pub async fn resource(&self, uri: &str) -> Result<String, String> {
        let rest = uri.strip_prefix("arugula://").ok_or_else(|| format!("not an Arugula resource: {uri}"))?;
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        let pane_of = |s: &str| PaneArg::Name(s.to_owned()).id();
        let out = match parts.as_slice() {
            ["history"] => {
                self.history(HistoryArgs {
                    failed: false,
                    kind: None,
                    pattern: None,
                    since: None,
                    before: None,
                    cwd: None,
                    matching: None,
                    pane: None,
                    limit: Some(50),
                })
                .await?
            }
            ["pane", id, "output"] => {
                let v = self
                    .read_output(ReadArgs {
                        pane: PaneArg::Id(pane_of(id)?),
                        offset: None,
                        last_command: false,
                        max_chars: None,
                        screen: false,
                        format: None,
                    })
                    .await?;
                return Ok(v["text"].as_str().unwrap_or_default().to_owned());
            }
            ["pane", id, "screen"] => {
                let v = self.capture(PaneOnly { pane: PaneArg::Id(pane_of(id)?) }).await?;
                return Ok(v["text"].as_str().unwrap_or_default().to_owned());
            }
            ["block", id] => {
                let id = pane_of(id)?;
                let p = self.readable(id).await?;
                let state = match self.app.mux.api(|r| Api::Block(id, r)).await.flatten() {
                    Some(b) => b.state(),
                    None => Value::Null,
                };
                serde_json::to_value(results::BlockResource { pane: entry(&p), state }).unwrap_or_default()
            }
            _ => return Err(format!("no such resource: {uri}")),
        };
        Ok(serde_json::to_string_pretty(&out).unwrap_or_default())
    }
}

/// A review draft's line comments, as the forge block takes them.
fn line_comments(given: Vec<PrLineComment>) -> Result<Vec<LineComment>, String> {
    given
        .into_iter()
        .map(|c| {
            let side = match c.side.as_deref() {
                None | Some("right") => Side::Right,
                Some("left") => Side::Left,
                Some(s) => return Err(format!("a line comment's side is left or right, not {s}")),
            };
            Ok(LineComment { path: c.path, line: c.line, side, body: c.body })
        })
        .collect()
}

/// A write as the forge block's `call_by` takes it: the method, and its
/// arguments (the write without its `method` tag).
fn write_call(write: &Write) -> (String, Value) {
    let mut args = serde_json::to_value(write).unwrap_or_default();
    let method = args.as_object_mut().and_then(|o| o.remove("method")).and_then(|m| m.as_str().map(str::to_owned));
    (method.unwrap_or_default(), args)
}

/// A forge block's state, as the block's view has it.
/// A project's own issue's block state (M203), if it's one.
fn native(b: &Arc<dyn crate::block::Block>) -> Option<Value> {
    Some(b.state()).filter(|s| s["native"] == true)
}

fn forge_state(b: &Arc<dyn crate::block::Block>) -> Result<ForgeState, String> {
    serde_json::from_value(b.state()).map_err(|e| format!("the forge block's state: {e}"))
}

/// How often a wait on a pull request asks GitHub, and how long it waits
/// for a pull request with no checks to get some, before there's none to
/// wait for (`ARUGULA_PR_WAIT_MS=every,settle`, for tests).
fn pr_wait_timing() -> (Duration, Duration) {
    let given = std::env::var("ARUGULA_PR_WAIT_MS").ok().and_then(|v| {
        let (a, b) = v.split_once(',')?;
        Some((Duration::from_millis(a.trim().parse().ok()?), Duration::from_millis(b.trim().parse().ok()?)))
    });
    given.unwrap_or((Duration::from_secs(10), Duration::from_secs(60)))
}

fn until_words(w: crate::forge_wait::PrWant) -> &'static str {
    use crate::forge_wait::PrWant::*;
    match w {
        ChecksDone => "has its checks done",
        ChecksFailed => "has a failed check",
        Ready => "is ready to merge, or is no longer open",
        Merged => "is merged",
        Closed => "is closed",
    }
}

/// A block's text (an agent's transcript), paged by character.
/// A page of messages, by message: from `offset` (a message's number), or
/// the latest that fit without one; at least one, cut to `max` if it alone
/// is longer.
fn page_messages(pane: PaneId, all: &[String], offset: Option<u64>, max: usize) -> Out {
    let total = all.len();
    let size = |m: &String| m.chars().count() + 2;
    let from = match offset {
        Some(o) => (o as usize).min(total),
        None => {
            let (mut from, mut used) = (total, 0);
            while from > 0 && (used + size(&all[from - 1]) <= max || from == total) {
                used += size(&all[from - 1]);
                from -= 1;
            }
            from
        }
    };
    let (mut to, mut used) = (from, 0);
    while to < total && (used + size(&all[to]) <= max || to == from) {
        used += size(&all[to]);
        to += 1;
    }
    let mut text = all[from..to].join("\n\n");
    if text.chars().count() > max {
        text = text.chars().take(max).collect();
    }
    let more = to < total;
    let summary = if more {
        format!("%{pane}: messages {from}–{to} of {total}; more: call again with offset {to}")
    } else {
        format!("%{pane}: messages {from}–{to} of {total}, to the end")
    };
    done(summary, results::Messages { pane, offset: from, next_offset: to, total, more, text })
}

fn page_text(pane: PaneId, text: &str, offset: Option<u64>, max: usize) -> Out {
    let chars: Vec<char> = text.chars().collect();
    let total = chars.len();
    let from = match offset {
        Some(o) => (o as usize).min(total),
        None => total.saturating_sub(max),
    };
    let to = (from + max).min(total);
    let page: String = chars[from..to].iter().collect();
    let more = to < total;
    let summary = if more {
        format!("%{pane}: characters {from}–{to} of {total}; more: call again with offset {to}")
    } else {
        format!("%{pane}: characters {from}–{to}, to the end")
    };
    done(summary, results::Page { pane, offset: from, next_offset: to, more, text: page })
}

/// The longest start of `raw` whose text fits in `max` characters, cut at a
/// line's end where one is near: (text, raw bytes used).
fn head_page(raw: &[u8], max: usize) -> (String, usize) {
    let all = strip(raw);
    if all.len() <= max {
        return (all, raw.len());
    }
    let (mut lo, mut hi) = (0usize, raw.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if strip(&raw[..mid]).len() <= max { lo = mid } else { hi = mid - 1 }
    }
    let cut = match raw[..lo].iter().rposition(|b| *b == b'\n') {
        Some(nl) if nl + 1 > lo / 2 => nl + 1,
        _ => lo,
    };
    (strip(&raw[..cut]), cut)
}

/// The shortest end of `raw` whose text fits in `max` characters, from a
/// line's start where one is near: (text, raw bytes skipped).
fn tail_page(raw: &[u8], max: usize) -> (String, usize) {
    let all = strip(raw);
    if all.len() <= max {
        return (all, 0);
    }
    let (mut lo, mut hi) = (0usize, raw.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if strip(&raw[mid..]).len() <= max { hi = mid } else { lo = mid + 1 }
    }
    let skip = match raw[lo..].iter().position(|b| *b == b'\n') {
        Some(nl) if nl < (raw.len() - lo) / 2 => lo + nl + 1,
        _ => lo,
    };
    (strip(&raw[skip..]), skip)
}

/// The end of `s`, at most `max` bytes, on a character boundary.
fn cap_tail(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut cut = s.len() - max;
    while !s.is_char_boundary(cut) {
        cut += 1;
    }
    s[cut..].to_owned()
}

/// `90m`, `36h`, `2d`, `45s` or plain seconds.
fn seconds(s: &str) -> Result<u64, String> {
    let s = s.trim();
    let (n, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()));
    let n: u64 = n.parse().map_err(|_| format!("{s:?}: a duration like 90m, 36h, 2d or seconds"))?;
    let mult = match unit.trim() {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86400,
        u => return Err(format!("{s:?}: unit {u} (use s, m, h or d)")),
    };
    Ok(n * mult)
}

/// Where `run` puts its shell: a machine when it joins one or makes one.
fn run_lands_on_machine(req: &RunRequest) -> bool {
    req.join || req.vm || req.vm_tab || req.sandbox.is_some()
}

/// A start on `issue` that is on `boards`; `how` says where the issue came from.
fn started_on(issue: &str, how: &str, boards: Vec<arugulad_base::board_attach::WorkBoard>) -> results::StartedOn {
    let names: Vec<_> = boards.iter().map(|b| format!("{:?}", b.title)).collect();
    let said = format!("It is on {issue}{how}: attached to its row on {}.", names.join(", "));
    let boards =
        boards.into_iter().map(|b| results::StartedBoard { board: b.board, title: b.title, row: b.row }).collect();
    results::StartedOn { issue: issue.to_owned(), boards, said }
}

/// `close` with `to`: what the other machine answered, as a local close
/// answers (Arugula #2417): the pane, its worktree's outcome and the blocks
/// that went with it, there.
fn closed_there(pane: arugula_proto::PaneId, s: arugula_control_wire::ladder::LadderStopped) -> Out {
    let n = s.opened.len();
    let with = match n {
        0 => String::new(),
        1 => ", and the 1 block it opened".into(),
        n => format!(", and the {n} blocks it opened"),
    };
    done(
        format!("Closed %{pane} on {}{with}: {}", s.machine, s.said),
        arugulad_base::mcp::results::ClosedPane {
            pane,
            worktree: s.worktree.as_ref().map(arugulad_base::ladder::worktree_outcome),
            opened: s.opened,
            machine: Some(s.machine),
        },
    )
}

/// What a board's start on a Cloud workspace answers (Arugula #1878): the
/// agent session it started, on the row of `issue` on `board`, and how the
/// lead follows it.
fn session_started(
    s: arugulad_base::ladder::SessionStarted,
    board: &str,
    issue: &str,
) -> (String, results::StartedAgent) {
    let said = s.said.join(" ");
    let (text, follow) = match &s.session {
        Some(ses) => {
            let follow = format!(
                "Follow it in {issue}'s thread (read_thread room {}): your posts there are its prompts. wait {{agent_session: [\"{ses}\"]}} until it finishes a turn",
                s.room
            );
            let text = format!(
                "Started {ses}, {issue}'s agent session on Cloud workspace {}, on its row of board {board}, under the board's grant; its PR is sent from its card. {follow}. {said}",
                s.workspace
            );
            (text, Some(follow))
        }
        None => (format!("No agent session started on {}: {said}", s.workspace), None),
    };
    let agent_session = results::StartedSession {
        session: s.session,
        cloud_workspace: s.workspace,
        board: board.to_owned(),
        issue: issue.to_owned(),
        room: s.room,
        said: s.said,
        follow,
    };
    let started = results::StartedAgent {
        block: None,
        issue: None,
        chief_of_staff: None,
        mcp: None,
        agent_session: Some(agent_session),
    };
    (text.trim_end().to_owned(), started)
}

/// The branch a worktree is made on when `start_agent` is given an issue and
/// no branch: `feat/357-` and up to six words of `text` (the title, else the
/// prompt).
fn suggest_branch(number: u64, text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
        .map(str::to_ascii_lowercase)
        .collect();
    match words.is_empty() {
        true => format!("feat/{number}"),
        false => format!("feat/{number}-{}", words.join("-")),
    }
}

/// Whether `start_agent` may start this agent ([`confine`]), and a worn
/// recipe on this host only.
fn may_start(caller_on_machine: bool, on_machine: bool, vm: bool, worn: bool) -> Result<(), String> {
    confine(caller_on_machine, on_machine || vm)?;
    if worn && (on_machine || vm) {
        return Err("a worn agent (a recipe) runs on this host, not on a machine".into());
    }
    Ok(())
}

/// What an agent a guest stands behind may call.
#[path = "guests.rs"]
pub mod guests;

/// Checks of the whole tool list, for the binary's tests.
#[cfg(feature = "whole-tests")]
#[doc(hidden)]
#[path = "whole.rs"]
pub mod whole;

/// The `owner/name` of the repository `dir` is in, from its `origin`.
async fn origin_repo(dir: &str) -> Option<String> {
    let o = tokio::process::Command::new("git").args(["-C", dir, "remote", "get-url", "origin"]).output().await.ok()?;
    if !o.status.success() {
        return None;
    }
    let url = String::from_utf8_lossy(&o.stdout).trim().to_owned();
    if let Some((_, repo)) = arugulad_base::git_remote::parse_remote(&url) {
        return Some(repo);
    }
    // A clone of a repository on disk: its last two folders.
    let path = url.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.rsplit('/').filter(|p| !p.is_empty());
    let (name, owner) = (parts.next()?, parts.next()?);
    Some(format!("{owner}/{name}"))
}

/// What a started Claude Code agent can't do (Arugula #1854): Claude Code
/// started through its SDK, as every agent block is, never turns on Claude
/// in Chrome, whatever the person's own Claude Code has on by default.
const NO_BROWSER: &str =
    "with no browser (no Claude in Chrome: browser steps are for the person, or for an agent they run themselves)";

#[cfg(test)]
mod tests {
    use crate::mcp::tools::open_lands_on_machine;

    /// First run v2 (Arugula #2452): with the switch's file in the state
    /// dir, a chief of staff taking over from none opens with its first
    /// conversation; with no file, or taking over, it gets today's prompt.
    #[test]
    fn the_first_run_prompt_follows_the_switch_file() {
        use super::opens_first_run;
        let dir = std::env::temp_dir().join(format!("arugula-first-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!opens_first_run(&dir, false), "no file: today's prompt");
        std::fs::write(dir.join(arugula_proto::first_run::FILE), "").unwrap();
        assert!(opens_first_run(&dir, false), "the file: the first conversation");
        assert!(!opens_first_run(&dir, true), "a takeover is no first run");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Arugula #2412: which calls answer within the limit all told, and
    /// whether a cut one says it may have gone through. What waits on
    /// purpose, or moves a file, isn't cut.
    #[test]
    fn only_calls_that_just_reach_control_are_cut_and_writes_say_so() {
        use super::control_bound;
        use serde_json::json;
        let none = json!({});
        for read in ["read_thread", "search_threads", "board_read", "forge_read", "read_invite", "read_cloud"] {
            assert_eq!(control_bound(read, &none), Some(false), "{read}");
        }
        for read in ["read_deploy", "read_run"] {
            assert_eq!(control_bound(read, &none), Some(false), "{read}");
        }
        for write in ["post_thread", "board_write", "issue_write", "tracker_write", "todo", "ask_approval", "link"] {
            assert_eq!(control_bound(write, &json!({ "kind": "add" })), Some(true), "{write}");
        }
        assert_eq!(control_bound("invite_person", &none), Some(true));
        assert_eq!(control_bound("watch", &json!({ "kind": "create" })), Some(true));
        assert_eq!(control_bound("watch", &json!({ "kind": "list" })), Some(false));
        assert_eq!(control_bound("doc", &json!({ "kind": "new" })), Some(true));
        // Waits on purpose, starts something, or moves a file: never cut.
        for long in ["wait", "run", "start_agent", "session_start", "start_run", "device_call", "capabilities"] {
            assert_eq!(control_bound(long, &none), None, "{long}");
        }
        for kind in ["asset", "open", "fill"] {
            assert_eq!(control_bound("doc", &json!({ "kind": kind })), None, "doc {kind}");
        }
        // Arugula #2415: a team Doc's open and read are reads, its rename a
        // write; a library Doc's stay here, and a move copies its pictures.
        let team = |kind: &str| control_bound("doc", &json!({ "kind": kind, "doc": "pdc_1" }));
        assert_eq!((team("open"), team("read"), team("rename")), (Some(false), Some(false), Some(true)));
        assert_eq!((team("move"), team("list")), (None, None));
        for kind in ["open", "read", "rename", "move"] {
            assert_eq!(control_bound("doc", &json!({ "kind": kind, "doc": "0123456789abcdef" })), None, "doc {kind}");
        }
        // Named by its block, a fill is bound by the doc tool, for a team Doc only.
        assert_eq!(control_bound("doc", &json!({ "kind": "fill", "block": "%3" })), None);
        assert_eq!(control_bound("read_thread", &json!({ "room": "staff", "file": "cf_1" })), None);
        assert_eq!(control_bound("post_thread", &json!({ "room": "staff", "files": ["a.png"] })), None);
        assert_eq!(control_bound("post_thread", &json!({ "room": "staff", "files": [] })), Some(true));
    }

    /// Arugula #2168: a chief of staff started by an agent names the grants
    /// web Start's card would have asked for, by scope.
    #[test]
    fn a_chief_of_staffs_missing_grants_are_named() {
        use super::{grants_missing, missing_said};
        use crate::mcp::results::{BoardsProject, ThreadScope};
        let cos = arugula_proto::characters::cos();
        let scope = |kind: &str, id: &str, powers: &[&str]| ThreadScope {
            kind: kind.into(),
            id: id.into(),
            name: id.into(),
            powers: powers.iter().map(|p| (*p).to_owned()).collect(),
        };
        // Feedback #118's machine: threads.read over the project, nothing else.
        let threads = [scope("project", "prj_1", &["threads.read"]), scope("project", "prj_2", &["threads.post"])];
        let missing = grants_missing(cos, "prj_1", "Mods", &threads, &[]);
        let powers: Vec<(&str, &str)> = missing.iter().map(|m| (m.scope.as_str(), m.power.as_str())).collect();
        assert_eq!(
            powers,
            [
                ("project", "threads.post"),
                ("project", "issues.write"),
                ("project", "docs.write"),
                ("project", "boards.read"),
                ("project", "boards.write"),
                ("account", "threads.read"),
                ("account", "threads.post"),
            ],
            "another project's grant isn't this one's"
        );
        let said = missing_said(&missing);
        assert!(said.contains("threads.post, issues.write, docs.write, boards.read, boards.write over Mods"), "{said}");
        assert!(said.contains("threads.read, threads.post over your person's DMs"), "{said}");
        assert!(said.contains("you can't grant them"), "{said}");
        // All given (boards.write reads too, and boards' reach counts): nothing to say.
        let threads = [
            scope("project", "prj_1", &["threads.read", "threads.post", "issues.write", "docs.write"]),
            scope("account", "acc_1", &["threads.read", "threads.post"]),
        ];
        let boards =
            [BoardsProject { id: "prj_1".into(), name: "Mods".into(), powers: vec!["boards.write".into()], boards: 0 }];
        assert_eq!(grants_missing(cos, "prj_1", "Mods", &threads, &boards), vec![]);
    }

    #[test]
    fn messages_page_by_message_under_the_cap() {
        use super::page_messages;
        let all: Vec<String> =
            (0..500).map(|i| format!("[Ran] command {i} {} (completed, exit 0)", "y".repeat(100))).collect();
        // Without an offset: the latest that fit.
        let v = page_messages(1, &all, None, 16_000).unwrap();
        assert!(v["text"].as_str().unwrap().chars().count() <= 16_000);
        assert_eq!(v["next_offset"], 500);
        assert_eq!(v["more"], false);
        assert!(v["offset"].as_u64().unwrap() > 300);
        // From the start: pages by message, and next_offset continues.
        let (mut at, mut seen) = (0u64, 0);
        loop {
            let v = page_messages(1, &all, Some(at), 16_000).unwrap();
            assert!(v["text"].as_str().unwrap().chars().count() <= 16_000);
            let next = v["next_offset"].as_u64().unwrap();
            assert!(next > at);
            seen += next - at;
            at = next;
            if v["more"] == false {
                break;
            }
        }
        assert_eq!(seen, 500);
        // One message longer than the cap is cut to it.
        let one = vec!["z".repeat(5_000)];
        let v = page_messages(1, &one, None, 200).unwrap();
        assert_eq!(v["text"].as_str().unwrap().chars().count(), 200);
        assert_eq!(v["next_offset"], 1);
    }

    /// Every Labs flag on, or none.
    fn fl(labs: bool) -> arugula_proto::flags::On {
        if labs { arugula_proto::flags::On::all() } else { arugula_proto::flags::On::none() }
    }

    /// Agents' feedback (#1216) is listed for everyone, with no flag and
    /// no account, until the owner turns it off.
    #[test]
    fn feedback_is_listed_until_it_is_turned_off() {
        let has = |feedback| listed_names(Scope::Full, fl(false), feedback).iter().any(|n| n == crate::feedback::TOOL);
        assert!(has(true) && !has(false));
        let tool = list(Scope::Full, fl(false), true).into_iter().find(|t| t.name == crate::feedback::TOOL).unwrap();
        let text = tool.description.unwrap_or_default();
        assert!(text.contains("trying to do") && text.contains("secrets") && text.contains("code"), "{text}");
        assert!(!list(Scope::Full, fl(false), false).iter().any(|t| t.name == crate::feedback::TOOL));
    }

    #[test]
    fn who_may_start_what_where() {
        use super::may_start;
        // The owner's agents (and the CLI), here.
        assert!(may_start(false, false, false, true).is_ok());
        assert!(may_start(false, false, false, false).is_ok());
        assert!(may_start(false, true, false, false).is_ok());
        // A guest's VM agent: on its machine or a VM, never here.
        assert!(may_start(true, true, false, false).is_ok());
        assert!(may_start(true, false, true, false).is_ok());
        assert!(may_start(true, false, false, false).unwrap_err().contains("not on this host"));
        assert!(may_start(true, false, false, true).unwrap_err().contains("not on this host"));
        // A worn agent never goes on a machine.
        assert!(may_start(false, true, false, true).is_err());
        assert!(may_start(false, false, true, true).is_err());
    }

    /// run, open (show's blocks, start_agent's…) and show's conversation
    /// all go through `confine`.
    #[test]
    fn an_agent_on_a_machine_creates_on_machines() {
        use super::*;
        // run: a split of the owner's local pane is a shell here.
        let here = RunRequest { split: Some(3), join: false, ..Default::default() };
        let there = RunRequest { split: Some(4), join: true, ..Default::default() };
        let vm = RunRequest { vm: true, ..Default::default() };
        assert!(confine(true, run_lands_on_machine(&here)).unwrap_err().contains("not on this host"));
        assert!(confine(true, run_lands_on_machine(&there)).is_ok());
        assert!(confine(true, run_lands_on_machine(&vm)).is_ok());
        assert!(confine(false, run_lands_on_machine(&here)).is_ok(), "the owner's agents, as before");
        // open: a block without a machine is this host's.
        let block = |host: Option<u32>, vm: bool| OpenRequest {
            kind: BlockType::Agent,
            config: json!({}),
            session: None,
            split: Some(3),
            from_pane: Some(3),
            vm,
            image: None,
            host,
            local: host.is_none(),
            project: None,
            issue: None,
        };
        assert!(confine(true, open_lands_on_machine(&block(None, false))).is_err());
        assert!(confine(true, open_lands_on_machine(&block(Some(2), false))).is_ok());
        assert!(confine(true, open_lands_on_machine(&block(None, true))).is_ok());
        assert!(confine(false, open_lands_on_machine(&block(None, false))).is_ok());
        // show kind conversation: always this host's.
        assert!(confine(true, false).is_err() && confine(false, false).is_ok());
    }

    use super::*;

    /// A worktree started on an issue, with no branch given, is branched on
    /// the issue's number (#372).
    #[test]
    fn a_suggested_branch_starts_with_the_issues_number() {
        assert_eq!(suggest_branch(357, "Plane: the connect form's fields"), "feat/357-plane-the-connect-form-s-fields");
        assert_eq!(suggest_branch(12, "  Fix it!! "), "feat/12-fix-it");
        assert_eq!(suggest_branch(5, "???"), "feat/5");
    }

    /// Arugula #2417: `close` with `to` answers as a local close does, and
    /// fits `close`'s `outputSchema`: the pane, its worktree's outcome, the
    /// blocks that went with it, and the machine. An older target's answer,
    /// with no worktree, fits too.
    #[test]
    fn a_remote_close_fits_closes_schema() {
        use arugula_control_wire::ladder::{LadderStopped, StoppedFate, StoppedWorktree};
        let schema = Value::Object((*output_schema::<arugulad_base::mcp::results::ClosedPane>()).clone());
        let fits = |s: LadderStopped| {
            let sent = closed_there(12, s).unwrap();
            if let Err(e) = arugula_testkit::schema::conforms(&sent, &schema) {
                panic!("{sent} doesn't fit close's schema: {e}\n{schema:#}");
            }
            sent
        };
        let said = "kept ladder/x at /w: 2 uncommitted; Arugula cloud was told it closed".to_owned();
        let sent = fits(LadderStopped {
            machine: "dust".into(),
            id: "da5b".into(),
            block: 12,
            said: said.clone(),
            worktree: Some(StoppedWorktree {
                path: "/w".into(),
                branch: "ladder/x".into(),
                outcome: StoppedFate::Kept,
                why: Some("2 uncommitted".into()),
            }),
            opened: vec![14],
        });
        assert_eq!((&sent["pane"], &sent["machine"], &sent["opened"]), (&json!(12), &json!("dust"), &json!([14])));
        assert_eq!(
            sent["worktree"],
            json!({ "path": "/w", "branch": "ladder/x", "outcome": "kept", "why": "2 uncommitted" })
        );
        assert_eq!(sent["summary"], json!(format!("Closed %12 on dust, and the 1 block it opened: {said}")));
        let old: LadderStopped = serde_json::from_value(
            json!({ "machine": "m", "id": "i", "block": 12, "said": "it had no worktree of its own" }),
        )
        .unwrap();
        let sent = fits(old);
        assert!(sent.get("worktree").is_none() && sent.get("opened").is_none(), "{sent}");
    }

    /// Arugula #1878: a board's start on a Cloud workspace answers with the
    /// agent session it started, no block, and fits start_agent's
    /// `outputSchema`; it says how to follow the session. One that didn't
    /// start fits too.
    #[test]
    fn a_session_start_fits_start_agents_schema() {
        let schema = Value::Object((*output_schema::<results::StartedAgent>()).clone());
        let fits = |text: String, started: results::StartedAgent| {
            let sent = done(text, started).unwrap();
            if let Err(e) = arugula_testkit::schema::conforms(&sent, &schema) {
                panic!("{sent} doesn't fit start_agent's schema: {e}\n{schema:#}");
            }
            sent
        };
        let s = arugulad_base::ladder::SessionStarted {
            workspace: "arugula-dev-2".into(),
            session: Some("ses_f0864bb4".into()),
            room: "iss_1871".into(),
            said: vec![],
        };
        let (text, started) = session_started(s, "brd_1", "#1871");
        let sent = fits(text, started);
        assert!(sent.get("block").is_none(), "{sent}");
        let ses = &sent["agent_session"];
        assert_eq!(
            (&ses["session"], &ses["cloud_workspace"], &ses["board"], &ses["issue"], &ses["room"]),
            (&json!("ses_f0864bb4"), &json!("arugula-dev-2"), &json!("brd_1"), &json!("#1871"), &json!("iss_1871"))
        );
        let follow = ses["follow"].as_str().unwrap();
        assert!(
            follow.contains("read_thread room iss_1871") && follow.contains("wait {agent_session: [\"ses_f0864bb4\"]}")
        );
        assert!(sent["summary"].as_str().unwrap().contains(follow), "{sent}");

        let s = arugulad_base::ladder::SessionStarted {
            workspace: "arugula-dev-2".into(),
            session: None,
            room: "iss_1871".into(),
            said: vec!["It asks the owner which repo.".into()],
        };
        let (text, started) = session_started(s, "brd_1", "#1871");
        let sent = fits(text, started);
        assert_eq!(sent["summary"], "No agent session started on arugula-dev-2: It asks the owner which repo.");
        assert!(sent["agent_session"].get("follow").is_none());
    }

    /// #580: an `outputSchema` is an object at the root (MCP's rule) that
    /// says what `done` adds, `summary`, and no grouped tool lists one.
    /// A build without Labs lists nothing of Managoat (removed), studio apps or chant
    /// workspaces, whatever the `labs` flag says: no kind, no argument, no
    /// value, no word in a description.
    #[test]
    fn a_build_without_labs_never_lists_fountain() {
        if crate::lab_flags::BUILT {
            return;
        }
        let dir = std::env::temp_dir().join(format!("arugula-nolabs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in arugula_proto::flags::FLAGS {
            arugula_proto::flags::set(&dir, f.name, true).unwrap();
        }
        assert_eq!(arugula_proto::flags::on(&dir), arugula_proto::flags::On::all(), "the flags are on");
        let labs = crate::lab_flags::flags(&dir).any();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!labs, "labs is on in a build without it");
        for scope in [Scope::Full, Scope::Read, Scope::Block(1)] {
            let tools = serde_json::to_string(&list(scope, fl(labs), true)).unwrap().to_lowercase();
            assert!(!tools.contains("fountain") && !tools.contains("managoat"), "the tool list mentions Managoat");
            assert!(!tools.contains("studio"), "the tool list mentions studio");
            // Cloud workspaces (#1094) are everyone's; chant's are Labs'.
            let tools = tools.replace("cloud workspace", "").replace("cloud_workspace", "");
            assert!(!tools.contains("workspace"), "the tool list mentions workspaces");
        }
        let shown: Vec<&str> = match defs(fl(labs)).into_iter().find(|d| d.name == "show").map(|d| d.args) {
            Some(Args::Kinds { kinds, .. }) => kinds.iter().map(|k| k.name).collect(),
            _ => Vec::new(),
        };
        assert!(!shown.contains(&"app") && !shown.contains(&"workspace"), "{shown:?}");
    }

    /// What `pr_write` hands the forge block's `call_by`: the keys the old
    /// `json!` wrote, but a missing body or style is left out, not `null`
    /// (the block reads both as none).
    #[test]
    fn a_write_is_a_method_and_its_arguments() {
        let call = |w: Write| write_call(&w);
        assert_eq!(call(Write::Comment { body: "hi".into() }), ("comment".into(), json!({ "body": "hi" })));
        assert_eq!(
            call(Write::Review {
                event: ReviewEvent::RequestChanges,
                body: Some("no".into()),
                comments: vec![],
                commit: None
            }),
            ("review".into(), json!({ "event": "request_changes", "body": "no" }))
        );
        assert_eq!(
            call(Write::Review { event: ReviewEvent::Approve, body: None, comments: vec![], commit: None }),
            ("review".into(), json!({ "event": "approve" }))
        );
        assert_eq!(call(Write::Merge { style: None }), ("merge".into(), json!({})));
        assert_eq!(call(Write::Merge { style: Some("squash".into()) }), ("merge".into(), json!({ "style": "squash" })));
    }

    #[test]
    fn pages_cut_at_lines_and_fit() {
        let raw: Vec<u8> = (0..2000).flat_map(|i| format!("\x1b[32mline {i:04}\x1b[0m\r\n").into_bytes()).collect();
        let (text, used) = head_page(&raw, 1000);
        assert!(text.len() <= 1000 && text.len() > 900, "{}", text.len());
        assert!(text.starts_with("line 0000\n") && text.ends_with('\n'), "{text:?}");
        let (next, _) = head_page(&raw[used..], 1000);
        assert!(next.starts_with("line "), "the next page starts on a line: {next:?}");
        let (tail, skipped) = tail_page(&raw, 1000);
        assert!(tail.len() <= 1000 && tail.ends_with("line 1999\n"), "{tail:?}");
        assert!(tail.starts_with("line "), "{tail:?}");
        assert_eq!(strip(&raw[skipped..]), tail);
        let (small, used) = head_page(b"hi\r\n", 1000);
        assert_eq!((small.as_str(), used), ("hi\n", 4));
    }

    /// `show kind embed` opens a Google Doc or Sheet as it was given, and
    /// points anything else at `show kind port` (#1801).
    #[test]
    fn an_embed_is_a_provider_or_a_port() {
        let doc = "https://docs.google.com/document/d/1AbC_dEf-0123456789xyz/edit";
        let o = show_embed(json!({ "url": doc })).unwrap();
        assert_eq!((o.kind, o.config), (BlockType::Embed, json!({ "url": doc })));
        assert!(o.said.contains("Google Docs"), "{}", o.said);
        let e = show_embed(json!({ "url": "https://example.com/dash" })).err().unwrap();
        assert!(e.contains("show kind port"), "{e}");
    }

    #[test]
    fn durations_and_panes() {
        assert_eq!(seconds("2d"), Ok(172800));
        assert_eq!(seconds("90m"), Ok(5400));
        assert_eq!(seconds("45"), Ok(45));
        assert!(seconds("2w").is_err());
        assert_eq!(PaneArg::Name("%7".into()).id(), Ok(7));
        assert_eq!(PaneArg::Id(3).id(), Ok(3));
        assert!(PaneArg::Name("x".into()).id().is_err());
    }

    /// A grouped call says what's wrong with it: no kind, a kind it doesn't
    /// have, or an argument its kind doesn't take. list has a default kind;
    /// show and draft don't.
    #[test]
    fn kinds_are_picked_and_checked() {
        let kind = |tool: &str, args: Value| route(tool, args, fl(true)).map(|(_, k, a)| (k, a));
        assert_eq!(kind("list", json!({})).unwrap(), (Some("panes"), json!({})));
        assert_eq!(kind("list", json!({ "kind": "devices" })).unwrap().0, Some("devices"));
        let e = kind("show", json!({ "port": 3000 })).unwrap_err();
        assert!(e.contains("show needs a kind") && e.contains("port, changes, file"), "{e}");
        let e = kind("show", json!({ "kind": "terminal" })).unwrap_err();
        assert!(e.contains("no kind \"terminal\""), "{e}");
        let e = kind("show", json!({ "kind": 3 })).unwrap_err();
        assert!(e.contains("kind is a string"), "{e}");
        let e = kind("show", json!({ "kind": "port", "port": 3000, "line": 4 })).unwrap_err();
        assert!(e.contains("line isn't an argument of show kind port: it takes port, beside?, path?"), "{e}");
        let e = kind("list", json!({ "kind": "devices", "query": "x" })).unwrap_err();
        assert!(e.contains("it takes nothing else"), "{e}");
        let (k, a) = kind("draft", json!({ "kind": "merge", "block": 4 })).unwrap();
        assert_eq!((k, a), (Some("merge"), json!({ "block": 4 })), "kind is taken out");
        // #495: hold and release are draft's kinds, and show pr takes a hold.
        let (k, a) = kind("draft", json!({ "kind": "hold", "block": 4, "reason": "e2e" })).unwrap();
        assert_eq!((k, a), (Some("hold"), json!({ "block": 4, "reason": "e2e" })));
        let (k, a) = kind("draft", json!({ "kind": "release", "block": 4 })).unwrap();
        assert_eq!((k, a), (Some("release"), json!({ "block": 4 })));
        assert!(kind("show", json!({ "kind": "pr", "pr": "o/r#1", "hold": "e2e" })).is_ok());
        assert!(kind("show", json!({ "kind": "pr", "pr": "o/r#1", "review": true })).is_ok());
        let e = kind("draft", json!({ "kind": "release", "block": 4, "reason": "x" })).unwrap_err();
        assert!(e.contains("reason isn't an argument of draft kind release"), "{e}");
        // history isn't a group: its kind is its own argument, passed on.
        let (k, a) = kind("history", json!({ "kind": "answer" })).unwrap();
        assert_eq!((k, a), (None, json!({ "kind": "answer" })));
        assert!(kind("nope", json!({})).unwrap_err().contains("no tool nope"));
    }

    /// A grouped tool's schema has every kind's arguments, kind as an enum
    /// of its kinds, and a description that says what each kind takes. An
    /// argument several kinds share is the same thing in each, give or take
    /// being optional.
    #[test]
    fn grouped_schemas_merge_their_kinds() {
        for labs in [false, true] {
            for d in defs(fl(labs)) {
                let Args::Kinds { kinds, default } = d.args else { continue };
                let s = grouped_schema(&kinds, default);
                let props = s["properties"].as_object().unwrap();
                let names: Vec<&str> = kinds.iter().map(|k| k.name).collect();
                assert_eq!(props["kind"]["enum"], json!(names), "{}", d.name);
                assert_eq!(
                    s.get("required").is_some(),
                    default.is_none(),
                    "{}: kind is required without a default",
                    d.name
                );
                let text = kinds_text(d.description, &kinds, default);
                for k in &kinds {
                    let ks = (k.schema)();
                    assert!(text.contains(&format!("\n- {}", k.name)), "{}: {text}", d.name);
                    for (name, p) in ks.get("properties").and_then(Value::as_object).into_iter().flatten() {
                        let merged = &props[name];
                        let strip = |v: &Value| {
                            let mut v = v.clone();
                            if let Some(o) = v.as_object_mut() {
                                o.remove("description");
                            }
                            v
                        };
                        if strip(merged) != strip(p) {
                            assert!(covers(merged, p), "{} {name}: {merged} vs {p} ({})", d.name, k.name);
                        }
                    }
                    // The refs it uses are there.
                    for r in ks.get("$defs").and_then(Value::as_object).into_iter().flatten().map(|(n, _)| n) {
                        assert!(s["$defs"].get(r).is_some(), "{} lacks $defs/{r}", d.name);
                    }
                }
            }
        }
        // What show's port and file mean by path, both said.
        let show = grouped_schema(&registry::show_table(SHOW), None);
        let path = show["properties"]["path"]["description"].as_str().unwrap();
        assert!(path.starts_with("port: The page's path") && path.contains("file: The file."), "{path}");
        let text = kinds_text("", &registry::show_table(SHOW), None);
        assert!(text.contains("\n- port {port, beside?, path?}: "), "{text}");
        assert!(text.contains("\n- file {path, beside?, line?}: "), "{text}");
        let text = kinds_text("", &table(LIST), Some("panes"));
        assert!(text.contains("\n- panes (the default) {tab?}: "), "{text}");
    }

    /// An argument that's a number for one kind and text for another, as
    /// watch's after is for events and digest (#1985): the schema takes
    /// either, whichever kind comes first, and says what each kind means.
    #[test]
    fn an_argument_kinds_type_differently_is_either() {
        #[derive(Deserialize, JsonSchema)]
        struct Events {
            /// A number.
            #[serde(default)]
            #[allow(dead_code)]
            after: u64,
        }
        #[derive(Deserialize, JsonSchema)]
        struct Digest {
            /// A cursor.
            #[serde(default)]
            #[allow(dead_code)]
            after: Option<String>,
        }
        let events = Kind { name: "events", description: "", schema: schema_for_type::<Events>, flag: None };
        let digest = Kind { name: "digest", description: "", schema: schema_for_type::<Digest>, flag: None };
        let either: std::collections::BTreeSet<String> = ["integer", "null", "string"].map(String::from).into();
        for kinds in [[&events, &digest], [&digest, &events]] {
            let after = &grouped_schema(&kinds, None)["properties"]["after"];
            assert_eq!(shapes(after), either, "{after}");
            assert!(covers(after, &json!({ "type": "integer" })) && covers(after, &json!({ "type": "string" })));
            let what = after["description"].as_str().unwrap();
            assert!(what.contains("events: A number.") && what.contains("digest: A cursor."), "{what}");
        }
        // Optional in one kind and needed in another is still one schema,
        // the one that allows null.
        let opt = Kind { name: "b", description: "", schema: schema_for_type::<Digest>, flag: None };
        #[derive(Deserialize, JsonSchema)]
        struct Needed {
            #[allow(dead_code)]
            after: String,
        }
        let needed = Kind { name: "a", description: "", schema: schema_for_type::<Needed>, flag: None };
        let after = &grouped_schema(&[&needed, &opt], None)["properties"]["after"];
        assert!(after.get("anyOf").is_none() && shapes(after).contains("null"), "{after}");
    }

    /// What a stranger can't use isn't in the instructions or in the tools'
    /// descriptions and arguments either. (Conversations in control are
    /// everyone's since M198.)
    #[test]
    fn the_prose_leaves_out_what_a_stranger_cant_use() {
        let mut prose = vec![super::super::instructions(true, true)];
        prose.extend(list(Scope::Full, fl(false), true).iter().map(|t| {
            format!(
                "{}: {} {}",
                t.name,
                t.description.as_deref().unwrap_or_default(),
                Value::Object((*t.input_schema).clone())
            )
        }));
        for text in &prose {
            let mut lower = text.to_lowercase();
            // A sandbox provider is named with VMs' setup.
            if crate::lab_flags::BUILT {
                lower = lower.replace("sandbox provider", "");
            }
            // Cloud workspaces (#1094) are everyone's; chant's are Labs'.
            lower = lower.replace("cloud workspace", "").replace("cloud_workspace", "");
            for word in [
                "fountain",
                "managoat",
                "studio",
                "chant",
                "workspace",
                "throwaway vm",
                "sandbox",
                "open_app",
                "@agent",
                "\"vm\"",
                "vm_tab",
                "\"image\"",
                "\"machine\"",
                " vm",
                "(s33)",
                "(m43)",
            ] {
                assert!(!lower.contains(word), "{word} in: {text}");
            }
        }
        // With labs, run and start_agent take them again.
        let with = list(Scope::Full, fl(true), true);
        for (tool, args, _) in UNLISTED_ARGS {
            let t = with.iter().find(|t| t.name == tool).unwrap();
            for arg in args {
                assert!(t.input_schema["properties"].get(*arg).is_some(), "{tool} lacks {arg} with labs");
            }
        }
        let start = with.iter().find(|t| t.name == "start_agent").unwrap();
        let managoat = Value::Object((*start.input_schema).clone()).to_string().contains("\"managoat\"");
        assert!(!managoat, "retired direct execution is never advertised");
        let text = super::super::instructions(true, true);
        assert!(!text.contains("thread") && !text.contains("@agent"), "{text}");
        // The feedback sentence only while the tool is listed (#1219).
        assert!(text.contains("tell the Arugula team with feedback"), "{text}");
        let off = super::super::instructions(false, true);
        assert!(!off.contains("feedback") && off.len() < text.len(), "{off}");
        // Everyone's since Docs left Labs (native #204): the Doc sentence.
        assert!(text.contains(flags::DOCS_STEERING), "{text}");
        assert!(text.contains("not an Artifact") && text.contains("`doc share`"), "{text}");
        // A new issue goes to native issues.
        assert!(text.contains(flags::ISSUES_STEERING), "{text}");
        // A board row is kept current.
        assert!(text.contains(flags::BOARDS_STEERING), "{text}");
        // Work only the person can do is a to-do, not chat alone (Arugula
        // #1463); a merge's closing rule is issue_write's.
        assert!(text.contains(flags::TODOS_STEERING) && text.contains("add a to-do with todo"), "{text}");
        assert!(!text.contains("On merge"), "{text}");
        // When to show a PR (AR-7).
        assert!(text.contains("show it (kind pr)"), "{text}");
    }

    /// Before this machine joins Arugula cloud, its instructions don't send
    /// an agent to issues or boards (Arugula #1403); Docs, panes and blocks
    /// are said either way, in the same order.
    #[test]
    fn the_instructions_name_issues_and_boards_only_once_joined() {
        let joined = super::super::instructions(true, true);
        let alone = super::super::instructions(true, false);
        for text in [&joined, &alone] {
            assert!(text.contains(flags::DOCS_STEERING), "{text}");
            assert!(text.contains("show it (kind pr)") && text.contains("arugula hooks install"), "{text}");
            assert!(!text.contains("thread"), "{text}");
        }
        assert!(joined.contains(flags::ISSUES_STEERING) && joined.contains(flags::BOARDS_STEERING), "{joined}");
        assert!(joined.contains(flags::TODOS_STEERING), "{joined}");
        for word in ["issue_write", "native_issues", "board_read", "board_write", "a board", "to-do"] {
            assert!(!alone.contains(word), "{word} in: {alone}");
        }
        let without = joined.replace(&format!(" {}", flags::ISSUES_STEERING), "");
        let without = without.replace(&format!(" {}", flags::TODOS_STEERING), "");
        assert_eq!(without.replace(&format!(" {}", flags::BOARDS_STEERING), ""), alone);
    }

    /// What `capabilities` leaves out before joining is control's: every
    /// tool whose line needs it, the tools that are part of one, and the
    /// board block; a pane's and a Doc's tools stay.
    #[test]
    fn cloud_only_is_controls_tools() {
        let cloud = cloud_only(fl(false));
        for name in ["show", "run", "list", "read_output", "doc"] {
            assert!(!cloud.iter().any(|n| n == name), "{name} in {cloud:?}");
        }
        assert!(cloud.iter().any(|n| n == "show:board"), "{cloud:?}");
        let listed = listed_names(Scope::Full, fl(false), true);
        if listed.iter().any(|n| n == "issue_write") {
            for name in ["issue_write", "board_read", "board_write", "forge_read", "post_thread", "start_run"] {
                assert!(cloud.iter().any(|n| n == name), "{name} not in {cloud:?}");
            }
        }
    }

    /// Every tool has its place on the card *What your agent can do here*:
    /// a line of its own, an "Ask it to …" and a prompt to copy, or a part
    /// of a tool that has one. A new tool without one fails here.
    #[test]
    fn every_tool_has_a_human_line() {
        let defs = all_defs();
        let lined = |name: &str| defs.iter().any(|d| d.name == name && matches!(d.human, Human::Line(_)));
        for d in &defs {
            match &d.human {
                Human::Line(a) => {
                    assert!(!a.ask.trim().is_empty(), "{} has no line for the person", d.name);
                    assert!(!a.example.trim().is_empty(), "{} has no example prompt", d.name);
                    assert!(
                        a.ask.chars().next().is_some_and(char::is_lowercase),
                        "{}: it reads after \"Ask it to\"",
                        d.name
                    );
                    assert!(!a.ask.ends_with('.'), "{}: a line, not a sentence", d.name);
                }
                Human::In(of) => assert!(lined(of), "{} is part of {of}, which has no line of its own", d.name),
            }
        }
    }
}
