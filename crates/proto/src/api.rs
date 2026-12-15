//! The HTTP API (`/api/...`), which the `arugula` CLI uses over the
//! daemon's Unix socket and remote agents can use over the tailnet.
//!
//! | method | path | body / query | answer |
//! |---|---|---|---|
//! | GET | `/api/panes` | | `[PaneSummary]` |
//! | POST | `/api/run` | `RunRequest` | `RunResponse`: `{"pane": N}` |
//! | POST | `/api/panes/N/send` | `SendRequest` | `Empty` |
//! | POST | `/api/panes/N/prompt` | `PromptRequest` | `PromptResult`: the agent's turn, waited through (#147) |
//! | POST | `/api/panes/N/keys` | `KeysRequest` | `Empty` |
//! | POST | `/api/panes/N/mouse` | `MouseRequest` | `Empty` |
//! | POST | `/api/panes/N/attention` | `AttentionRequest` | `Empty` |
//! | POST | `/api/panes/N/ask` | `AskRequest` (AskUserQuestion's, from `arugula ask`; on a browser or app block, whatever follows its page's agent, M35) | when answered, `AskAnswer`: `{action: accept\|decline\|terminal\|withdrawn, content?, output?, by?}` |
//! | POST | `/api/panes/N/ask/withdraw` | `WithdrawRequest` | `Empty`: the asker gave up |
//! | GET | `/api/attention` | | `[AttentionItem]`: every pane that wants you, and why (M24) |
//! | POST | `/api/attention/act` | `ActRequest` | `ActResponse`: one result per pane |
//! | POST | `/api/panes/N/permit` | `PermitRequest`: Claude Code's `PermissionRequest` hook input (`arugula hook`) | when answered, `PermitAnswer`: `{action: allow\|deny\|withdrawn, output?}` |
//! | POST | `/api/panes/N/hook` | any other Claude Code hook input | `Empty`: closes a permission card the terminal answered |
//! | POST | `/api/panes/N/inbox` | `Stop`/`SessionStart` hook input (`arugula inbox`) | `InboxAnswer`, a follow-up: `{action: follow_up\|replaced, text?, by?}` |
//! | POST | `/api/panes/N/followup` | `FollowUpRequest` | `FollowedUp`: the agent's next instruction, from whoever may drive it |
//! | GET, POST | `/api/notify` | POST `NotifyRequest` | `NotifyPref`: which agents' "needs you" notifications reach you (M29) |
//! | POST | `/api/invite` | `InviteRequest` | `Invited`: share a session and push that person alone (#233; the owner's) |
//! | GET, POST | `/api/team-pins` | POST `{pins: {team: "<founder>.<founder's root>"}}` | `{pins, checked}`: teams the owner's browser pinned, whose rosters this machine checked (#233; the owner's) |
//! | POST | `/api/panes/N/close` | | `Empty` (its output stays in history) |
//! | POST | `/api/blocks` | `OpenRequest` | `OpenResponse`: `{"block": N}` |
//! | POST | `/api/conversations/open` | `OpenConversationRequest` | `OpenConversationResponse`: a Claude Code conversation as an agent block (M33) |
//! | POST | `/api/conversations/view` | `ConversationsViewRequest` | `ConversationsView`: Your work folded, and the folders hidden from it (Arugula #2135; the owner's) |
//! | POST | `/api/conversations/continue` | `ContinueConversationRequest` | `ContinueConversationResponse`: a Claude Code or Codex conversation going on in a terminal pane, `claude --resume` or `codex resume`; `move_here` stops one running in another terminal first |
//! | GET | `/api/blocks/N` | | `Described`: `{info, state}`, `describe` |
//! | POST | `/api/blocks/N/call/METHOD` | JSON args | the method's answer |
//! | GET, POST, DELETE | `/api/studio` | POST `StudioLoginRequest` | `StudioStatus`: the studio and whether there's a token (never the token); POST logs in (`StudioLoggedIn`), DELETE forgets it (`Empty`, M35) |
//! | GET | `/api/studio/apps` | | `StudioApps`: `{studio, apps: [{name, title, url, status, blocks}]}` |
//! | PUT, DELETE | `/api/studio/followers/APP` | PUT `FollowerLinkRequest` | `Empty`: a hud follower link for the app's box |
//! | GET | `/api/machines` | | `[Machine]` |
//! | POST | `/api/machines/N/reset` | | `Empty`: delete and recreate it; its panes restart by policy |
//! | POST | `/api/panes/N/share-machine` | | `Empty`: the pane's machine now belongs to its tab |
//! | GET | `/api/panes/N/capture` | `format=text\|ansi\|html`, `scope=screen\|scrollback\|last-command` | text |
//! | GET | `/api/panes/N/process` | | `Process` |
//! | GET | `/api/panes/N/detection` | | `DetectionAnswer`: how its agent's screen reads, rule by rule (#145) |
//! | GET | `/api/panes/N/tail` | `from=OFFSET\|last-command`, `until=OFFSET`, `follow=1`, `text=1` | bytes (streamed with follow); other blocks: their text |
//! | GET | `/api/panes/N/wait` | `until=command-end\|exit\|match\|idle\|needs-input`, `re=`, `timeout=` secs | `WaitResult` |
//! | GET | `/api/panes/N/export.cast` | | asciicast v3 |
//! | GET | `/api/events` | `pane=`, `session=`, `type=a,b`, `follow=1`, `since=` secs | NDJSON `Event`s, each with an `id` (M112); a guest gets the panes they may read; a follow of one pane naming `attention` starts with its attention now (#895) |
//! | GET | `/api/history` | `pane=`, `session=`, `failed=1`, `since=` secs, `cwd=`, `match=`, `kind=`, `limit=` | `[HistoryEntry]`, each with a stable `id` (M112); a guest gets the panes they may read |
//! | GET | `/api/search` | `re=`, `since=` secs | `[SearchHit]`: lines of output |
//! | GET | `/api/docs` | | `[DocRow]`: the Docs in the library, newest first (#1493; the owner's) |
//! | POST | `/api/docs/open` | `DocOpenRequest`: a Doc `id` or a shared `link`'s id | `DocOpened`: the Doc's block, the one that has it open or a new one |
//! | POST | `/api/docs/ID/share` | `DocShareRequest`: `update` for a Doc that has a link | `DocLinkUrl`: the Doc's link, made or updated, whether or not a block shows it (the owner's, never an agent's) |
//! | DELETE | `/api/docs/ID` | | `Empty`: unshared first, then removed (the owner's, never an agent's) |
//! | POST | `/api/docs/ID/move` | `DocMoveRequest`: the `project` (a team's or the owner's personal one), else the current one | `DocMoved`: the team Doc it is now; the library keeps a hidden pointer (the owner's) |
//! | GET | `/api/docs/team` | | `DocTeams`: the team a Doc here would move to, if any (the owner's) |
//! | GET | `/api/agent-can` | | `[AgentCan]`: what an agent here can do for the person, in their words (the owner's) |
//! | GET | `/api/fs/…`, POST `/api/panes/N/cd` | | files on a host: see [`crate::fs`] |
//! | GET | `/api/host` | | `HostInfo`: this daemon's name, version and features; for the owner also its tailnet URL, whether the tailnet has reached it, the control and team it joined |
//! | GET | `/api/hosts/self/shell-env` | | `ShellEnv`: the shell environment blocks that run your tools get (#74) |
//! | POST | `/api/hosts/self/shell-env/refresh` | | the same, resolved again |
//! | GET, POST | `/api/hosts/self/agents`, `.../agents/refresh` | | `AgentsInventory`: the agents chant found configured here, and which screen rule sets run (#145) |
//! | GET | `/api/agents/adapters` | | `Adapters`: whether Claude Code's and Codex's adapters can start here (#111) |
//! | POST | `/api/agents/adapters/KIND/install` | optional `{split?, session?, from_pane?}` | `RunResponse`: the install, in a pane |
//! | GET, PUT | `/api/ide` | PUT `IdeDiffsRequest` | `IdeInfo` (PUT: `IdeDiffs`): arugulad as Claude Code's IDE (M28; the owner's) |
//! | POST | `/api/ide/mention` | `IdeMentionRequest` | `IdeMentioned` |
//! | POST | `/api/panes/N/nvim-plugin` | | `NvimPluginInstalled`: arugula.nvim installed into the nvim the pane runs, loaded and joined (#1733; the owner's) |
//! | POST | `/api/panes/N/nvim-block` | `NvimBlockRequest` | `NvimBlockOpened`: an nvim editor block beside the pane (#1734; the owner's) |
//! | POST | `/api/nvim/theme` | `NvimTheme` | `NvimThemed`: the page's colors for this machine's nvim blocks (#1734; the owner's) |
//! | GET, DELETE | `/api/nvim-plugin` | | `NvimPluginCopies` (DELETE: `NvimPluginRemoved`): the copies of arugula.nvim Arugula installed here; DELETE removes them (#1733; the owner's) |
//! | POST | `/api/panes/N/nvim/help` | `NvimHelpRequest` | `Empty`: `:help TAG` in the nvim the pane runs (#1735; the owner's) |
//! | GET, DELETE | `/api/rules`, `/api/rules/N` | | `Rules` (DELETE: `Empty`): the standing permission rules (#166; the owner's) |
//! | GET | `/api/panes/N/diff` | | `PaneDiff`: the edit its diff card shows (M28) |
//! | GET | `/api/sessions/N/secrets` | | `[SecretFinding]`: panes whose recent output looks like it holds a secret |
//! | GET | `/api/conversations` | `all`, `q=`, `cwd=`, `live`, `limit=` | `ConversationList` (M33) |
//! | GET | `/api/panes/N/conversation` | `rev=` | `PaneConversation`: the Claude Code conversation a terminal runs, as Markdown and an agent block's entries (Arugula #1591, #1793) |
//! | POST | `/api/panes/N/restart-agent` | `Empty` | `Empty`: the Claude Code at a terminal pane's prompt, stopped and started again there on its conversation, so it loads hooks installed since (Arugula #2164) |
//! | POST | `/api/push/subscribe`, `/api/push/test` | a browser's subscription | `PushSubscriptions` |
//! | GET | `/api/hosts` | | `HostList`: the daemons a client can switch between |
//! | POST | `/api/hosts` | `AddHost` | `Host` (replaces one with the same name) |
//! | DELETE | `/api/hosts/NAME` | | `{}` |
//! | POST | `/api/shares` | `ShareRequest` | `Share` (with its token, shown once) |
//! | GET | `/api/shares` | | `[Share]` (no tokens) |
//! | DELETE | `/api/shares/N` | | `{}`: revoked; open viewers are cut off |
//! | GET | `/share/TOKEN` | | the read-only viewer page |
//! | GET | `/share/TOKEN/ws` | | WebSocket: the shared pane's snapshot and output, nothing else |
//!
//! `/share/*` is reached without the owner's identity: the share token is
//! the credential there, and it grants nothing else.
//!
//! Errors are `{"error": "..."}` with a 4xx/5xx status.

use serde::{Deserialize, Serialize};

use crate::{Attention, PaneId, PaneInfo, Policy, SessionId, TabId};

/// A field an older daemon leaves out reads as true.
fn yes() -> bool {
    true
}

/// `GET /api/attention`: a pane that wants you (M24).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionItem {
    pub pane: PaneId,
    /// Its session; `None` for an editor that joined the swarm (M28),
    /// which isn't in one.
    #[serde(default)]
    pub session: Option<SessionId>,
    pub state: Attention,
    pub reason: crate::Reason,
}

/// `POST /api/attention/act`: do something about one pane's reason, or
/// several at once ("allow all 3", "dismiss all 11"). Each pane needs
/// editor on its session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ActRequest {
    pub action: crate::Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pane: Option<PaneId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panes: Vec<PaneId>,
    /// The ask it answers (`AskRef::id`); without one, whatever the pane
    /// asks now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub id: Option<String>,
    /// `answer`: the card's fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub content: Option<serde_json::Value>,
    /// `allow`: `once` (default) or `always`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub option: Option<String>,
    /// `allow` `always` for Claude Code in a terminal (M29): which of its
    /// suggestions to keep (default the first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub suggestion: Option<u64>,
    /// `deny`: why, for the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub message: Option<String>,
    /// `accept` (M28): the file as it should be saved, when someone
    /// changed the proposal first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub text: Option<String>,
}

impl ActRequest {
    /// The panes it names, once each.
    pub fn targets(&self) -> Vec<PaneId> {
        let mut out: Vec<PaneId> = self.pane.into_iter().chain(self.panes.iter().copied()).collect();
        let mut seen = std::collections::HashSet::new();
        out.retain(|p| seen.insert(*p));
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct ActResult {
    pub pane: PaneId,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ActResponse {
    #[serde(default)]
    pub results: Vec<ActResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneSummary {
    pub session: SessionId,
    pub session_name: String,
    pub tab: TabId,
    pub tab_name: Option<String>,
    #[serde(flatten)]
    pub info: PaneInfo,
}

/// `POST /api/blocks`: open a block of any type.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct OpenRequest {
    #[serde(rename = "type")]
    pub kind: crate::BlockType,
    /// What the type needs to make it (a URL, an agent command).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>", optional))]
    pub config: serde_json::Value,
    /// Session name or id, as for `run`.
    #[serde(default)]
    pub session: Option<String>,
    /// Split this block instead of opening a tab.
    #[serde(default)]
    pub split: Option<PaneId>,
    #[serde(default)]
    pub from_pane: Option<PaneId>,
    /// Run it on a new throwaway machine of its own.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub vm: bool,
    /// The new machine's image.
    #[serde(default)]
    pub image: Option<String>,
    /// Run it on this machine [default: the tab's, when splitting in a VM
    /// tab; else this host].
    #[serde(default)]
    pub host: Option<crate::MachineId>,
    /// On this host, even split in a VM tab.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub local: bool,
    /// The project it works in (`prj_…`): an agent's own, else its
    /// session's ([`crate::Session::work`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The card it works on (`#N` in `project`, or `iss_…`): an agent's
    /// own (`config.work`'s `issue`), else its session's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
}

impl OpenRequest {
    /// An agent's (or a chat's) typed `issue` and `project` as its
    /// `config.work`, where the block keeps them (a project alone is the
    /// one it works in); they win over what the config says. Another
    /// block's are its session's, and stay.
    pub fn work_into_config(&mut self) {
        if !matches!(self.kind, crate::BlockType::Agent | crate::BlockType::Chat) {
            return;
        }
        if self.issue.is_none() && self.project.is_none() {
            return;
        }
        if !self.config.is_object() {
            self.config = serde_json::json!({});
        }
        if !self.config["work"].is_object() {
            self.config["work"] = serde_json::json!({});
        }
        if let Some(i) = self.issue.take() {
            self.config["work"]["issue"] = i.into();
        }
        if let Some(p) = self.project.take() {
            self.config["work"]["project"] = p.into();
        }
    }
}

/// What opening a block answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OpenResponse {
    pub block: PaneId,
}

/// `POST /api/run`: a new terminal pane.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct RunRequest {
    /// Run with the pane's shell (`$SHELL -l -c COMMAND`); none for just a
    /// shell.
    #[serde(default)]
    pub command: Option<String>,
    /// Run it on a new throwaway machine owned by the pane.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub vm: bool,
    /// In a new tab whose panes all share a new throwaway machine.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub vm_tab: bool,
    /// The machine's image (the provider's default if none).
    #[serde(default)]
    pub image: Option<String>,
    /// On a sandbox that already exists (the provider's name for it), over
    /// a plain exec with no daemon there ("open shell", M4b). The sandbox
    /// isn't ours: closing the pane leaves it be.
    #[serde(default)]
    pub sandbox: Option<String>,
    /// Session name or id; created if no session has that name. Default: the
    /// session of `from_pane`, else the first.
    #[serde(default)]
    pub session: Option<String>,
    /// Split this pane instead of opening a tab.
    #[serde(default)]
    pub split: Option<PaneId>,
    /// With `split`: the new pane runs where the split pane does (its tab's
    /// machine, or the sandbox it has a shell on) instead of this host.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub join: bool,
    /// Where it starts. On a machine, a directory there.
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub policy: Option<Policy>,
    /// Where the request comes from (`$ARUGULA_PANE`): the default session
    /// and working directory.
    #[serde(default)]
    pub from_pane: Option<PaneId>,
    /// The project its session works in (`prj_…`; [`crate::Session::work`]).
    /// With `issue` and none, the session's own project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The card its session works on: `#N` in `project`, or `iss_…`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RunResponse {
    pub pane: PaneId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendRequest {
    pub text: String,
    /// Press Enter afterwards.
    #[serde(default)]
    pub enter: bool,
}

/// Prompt the agent in a pane (a terminal running one, or an agent block)
/// and wait for its turn, in one call (#147): the wait starts before the
/// prompt is typed, so it can't miss the agent starting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PromptRequest {
    pub text: String,
    /// It's waiting on an approval or a question, and this answers it.
    /// Without it, an agent that's waiting on someone isn't typed at.
    #[serde(default)]
    pub answering: bool,
    /// Seconds to wait for any sign of work before `stalled` (default 5).
    #[serde(default)]
    pub stall: Option<f64>,
    /// Seconds to wait in all before `still_running` (default 100).
    #[serde(default)]
    pub timeout: Option<f64>,
}

/// What prompting an agent came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum PromptResult {
    /// Its turn ended. `turn`: what it said and left behind, for an agent
    /// block (AR-1, #1475); named `turn` because `result` is the tag.
    Done {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn: Option<TurnResult>,
    },
    /// It asks for someone: an approval or a question.
    NeedsInput {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        question: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<Box<crate::ask::Ask>>,
    },
    /// It was already waiting on someone, so nothing was typed (typing
    /// would answer it); `answering` says it's meant to.
    Blocked {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        question: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<Box<crate::ask::Ask>>,
    },
    /// No sign of work within the stall window: no agent there, the
    /// prompt wasn't submitted, or the agent died. With the screen's last
    /// lines, to see which.
    Stalled {
        #[serde(default)]
        why: String,
        #[serde(default)]
        screen: String,
    },
    /// Still working at the timeout: wait until idle.
    StillRunning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeysRequest {
    /// tmux-style names: `C-c`, `M-x`, `Up`, `Enter`, `F5`, `Space`, or a
    /// single character.
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    #[default]
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MouseAction {
    /// Press and release.
    #[default]
    Click,
    Press,
    Release,
    /// Move with the button held.
    Drag,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseRequest {
    /// Cell column, from 1.
    pub x: u16,
    /// Cell row, from 1.
    pub y: u16,
    #[serde(default)]
    pub button: MouseButton,
    #[serde(default)]
    pub action: MouseAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionRequest {
    pub state: Attention,
    /// What it's about (a hook's message), for the reason's headline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The process id of the CLI that says it, when its pane came from its
    /// environment (Arugula #469): a terminal takes it only from a process
    /// in front of it ([`HOOK_PID`] says how). None: an older CLI, or a
    /// pane named outright, taken as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// Claude Code's `Notification` hook: what it waits on you for, an
    /// approval (`permission_prompt`) or a question (any other type), so the
    /// pane's reason says so (Arugula #1514). None: no hook, or an older
    /// CLI. An older daemon skips the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asks: Option<crate::AskWhat>,
}

/// `arugula mentions on|off %N` (#579): whether teammates' agents may mention
/// this session. Off lasts as long as the pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionsRequest {
    pub on: bool,
}

/// What Claude Code says about its session from inside it (#396, a spike):
/// the Claude Code mod in `plugins/claude-code/hooks/live.ts` sends one per event,
/// through `arugula session-signal`. `event` is `start`, `usage` (the
/// engine's `session.measure`: the window's fill), `step` (a model request:
/// its model and effort) or `compact` (a compaction, after it ran).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SessionSignal {
    pub event: String,
    /// Claude Code's session id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// A subagent's loop, when it's one of theirs; else the main loop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Input tokens the last response was answered over (the fill).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    /// The model's window, as the engine has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<u64>,
    /// A compaction's `manual`, `auto` or `plugin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_before: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_after: Option<u64>,
    /// What the session has cost so far, in US dollars (the engine's ledger).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// Claude Code's version, and the mod's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_version: Option<String>,
}

/// A [`SessionSignal`] for its conversation (#453): keyed by Claude Code's
/// session id (required here), with the pane optional. `arugula
/// session-signal` adds `pane` (its `ARUGULA_PANE`, if any) and `pid` (its
/// own process id): the session shows on that pane only when the CLI runs
/// in the pane's foreground job, so an editor or desktop app started from a
/// pane doesn't lump its sessions onto it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ConversationSignal {
    #[serde(flatten)]
    pub signal: SessionSignal,
    /// The pane Claude Code was started in, as its environment says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<PaneId>,
    /// The process id of whoever sent it (the CLI, Claude Code's child).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

/// What the daemon makes of a [`SessionSignal`]: the session's context, in
/// the agent block's `context` shape (#397), and its own version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionSignaled {
    pub daemon_version: String,
    #[serde(default)]
    pub context: serde_json::Value,
    /// The pane or agent block it shows on (#453), if any: else only its
    /// conversation does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<PaneId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    /// The foreground process (the shell when nothing else runs).
    #[serde(default)]
    pub foreground: u32,
    #[serde(default)]
    pub argv: Vec<String>,
    pub comm: String,
    pub exe: Option<String>,
    pub cwd: Option<String>,
}

/// `GET /api/panes/N/ports`'s query string: where to look, as *Open a
/// port…* would open it (`OpenRequest`'s `host` and `local`). Neither: the
/// pane's machine, or this host.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortsQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<crate::MachineId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local: Option<bool>,
}

/// One TCP port something listens on, reachable from loopback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ListeningPort {
    pub port: u16,
    /// The program listening (`node`), when it can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub process: Option<String>,
    /// Started from the pane asked about (it or a process under it).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub pane: bool,
}

/// `GET /api/panes/N/ports` (#150): what listens on the machine a port
/// would open on, the pane's own first, then by number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Ports {
    pub ports: Vec<ListeningPort>,
}

/// `GET /api/panes/N/wait`'s query string.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaitRequest {
    /// `command-end`, `exit`, `match`, `idle` or `needs-input`.
    pub until: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub re: Option<String>,
    /// Seconds; default forever.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum WaitResult {
    CommandEnd {
        text: Option<String>,
        exit: Option<i32>,
        start: u64,
        end: Option<u64>,
    },
    Exit {
        code: Option<i32>,
    },
    Match {
        text: String,
        offset: u64,
    },
    /// `until=idle` (no longer working) or `until=needs-input`: where it got,
    /// and the question it's waiting on, if that's why.
    Attention {
        state: Attention,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<Box<crate::ask::Ask>>,
    },
    Timeout,
}

/// What a history entry is. Only a command ran in a shell and has an exit
/// code worth counting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryKind {
    /// Ran in a shell.
    #[default]
    Command,
    /// An answer or an approval: who said what to a card or a gate.
    Answer,
    /// What an agent block did: a tool call that isn't a shell command,
    /// or a turn.
    Agent,
    /// Something done for a person through an integration: a forge action
    /// or an app prompt. Its exit code says whether it failed, but it ran
    /// no shell command.
    Action,
}

impl HistoryKind {
    pub fn is_command(&self) -> bool {
        *self == HistoryKind::Command
    }

    /// `command`, `answer`, `agent` or `action`.
    pub fn parse(s: &str) -> Option<HistoryKind> {
        match s {
            "command" => Some(HistoryKind::Command),
            "answer" => Some(HistoryKind::Answer),
            "agent" => Some(HistoryKind::Agent),
            "action" => Some(HistoryKind::Action),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub pane: PaneId,
    /// False for a pane that has been closed (its history is kept a while).
    #[serde(default = "yes")]
    pub open: bool,
    pub text: Option<String>,
    pub cwd: Option<String>,
    pub exit: Option<i32>,
    #[serde(default)]
    pub started_ms: u64,
    pub ended_ms: Option<u64>,
    /// Stream offsets of the output: `tail --from start`.
    pub start: u64,
    pub end: Option<u64>,
    /// Who typed it (M13).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Command, answer, agent or action. Older records have none: commands.
    #[serde(default)]
    pub kind: HistoryKind,
    /// Stable across reads and unique (M112): a client merges a refresh by
    /// it. Opaque; derived from the host, pane and output offset.
    #[serde(default)]
    pub id: String,
}

/// A handoff in a pane: from here on, `who` typed (`arugula log --who`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverEntry {
    #[serde(default)]
    pub at_ms: u64,
    #[serde(default)]
    pub offset: u64,
    #[serde(default)]
    pub who: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub pane: PaneId,
    pub open: bool,
    /// Stream offset of the line.
    pub offset: u64,
    #[serde(default)]
    pub line: String,
    /// The command whose output it is, if known.
    pub command: Option<String>,
    /// A line of a Doc in the library (#1493): its id. `pane` is the block
    /// that shows it now, or 0 when none does; `offset` is the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    /// About when the line was printed (the pane's last time mark before
    /// it), or when the Doc last changed. None for an agent's lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<u64>,
}

/// `POST /api/shares`: a read-only link to one terminal pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct ShareRequest {
    pub pane: PaneId,
    /// Seconds until it expires [default: an hour; at most a week].
    #[serde(default)]
    pub ttl_secs: Option<u64>,
}

/// A read-only share of one pane. `token`, `path` and `url` are only in the
/// answer that minted it; the daemon keeps a hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct Share {
    pub id: u32,
    pub pane: PaneId,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub expires_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// `/share/<token>`, on this daemon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The whole link, on this daemon's tailnet name when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// `POST /api/guests` (M65): an invite to one terminal pane for someone
/// with only OpenSSH.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct GuestInviteRequest {
    pub pane: PaneId,
    /// They may type (one driver per pane still applies).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub rw: bool,
    /// Good for any number of logins until it ends; else the first spends it.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub reusable: bool,
    /// Seconds until it expires [default: an hour; at most a day, or two
    /// hours with `rw`].
    #[serde(default)]
    pub ttl_secs: Option<u64>,
    /// What to call them, on their input [default: `guest`].
    #[serde(default)]
    pub label: Option<String>,
    /// The address to put in the command [default: the daemon's
    /// `--guest-ssh-host`, else its hostname].
    #[serde(default)]
    pub host: Option<String>,
    /// Through control's ssh jump host (`true`), or straight to this
    /// machine (`false`) [default: through control when the daemon is
    /// joined to one that has a jump host and no address is named].
    #[serde(default)]
    pub relay: Option<bool>,
}

/// An ssh invite to a pane (M65). `token`, `command` and the pinning lines
/// are only in the answer that made it; the daemon keeps a hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct GuestInvite {
    pub id: u32,
    pub pane: PaneId,
    #[serde(default)]
    pub rw: bool,
    #[serde(default)]
    pub reusable: bool,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub expires_ms: u64,
    /// A single-use invite someone has logged in with.
    #[serde(default)]
    pub used: bool,
    /// Guests connected with it now.
    #[serde(default)]
    pub sessions: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// What the guest pastes: `ssh` with the host key pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The pinned key as a known-hosts line, for an OpenSSH older than 8.5
    /// (no `KnownHostsCommand`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_hosts: Option<String>,
    /// The host key's SHA256 fingerprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Through control's ssh jump host (the daemon is behind NAT).
    #[serde(default)]
    pub relay: bool,
    /// The jump host, as `host[:port]` (with `command` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump: Option<String>,
}

/// `GET /api/access` (Arugula #681, the `access.get` operation): who can
/// reach this machine, and as what, from what the machine holds: its owner,
/// the roster it checked itself (team owners as owners, the others by their
/// team role), the session shares in `acl.json` with their floors, links and
/// when they end, ssh guests, and trust live now. The owner's, read-only, and
/// nothing an owner can't read from `GET /api/acl`, `/api/shares`,
/// `/api/guests` and the roster. Each row says whose word it is
/// ([`AccessRow::word`]). This machine's agents' powers are control's word
/// (`GET /api/grants`): the page and `arugula access` add them, labelled so.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct AccessView {
    /// `local` (joined to no control), `personal`, `team` or `hosted`.
    pub kind: String,
    /// A hosted machine's purpose: `people` (a workspace), `deploy` (one
    /// deploy's box: none of the project's people are admitted, and control
    /// routes nobody to it), `snapshot` (a box building a snapshot: its
    /// people are admitted, and control routes nobody to it) or `both`.
    #[serde(default)]
    pub purpose: Option<String>,
    /// The machine's name, and (joined) its device id in control's
    /// directory and that control's URL: what its agents' powers are
    /// listed under there, and where.
    pub name: String,
    #[serde(default)]
    pub machine: Option<String>,
    #[serde(default)]
    pub control: Option<String>,
    /// A team machine's team, or a hosted machine's project's.
    #[serde(default)]
    pub team: Option<AccessTeam>,
    /// Guest SSH access: the setting (`None`: this build has no guest ssh).
    #[serde(default)]
    pub guest_ssh: Option<bool>,
    /// The sessions, so a row's session has a name.
    #[serde(default)]
    pub sessions: Vec<AccessSession>,
    /// Who can reach it, the owner first.
    #[serde(default)]
    pub rows: Vec<AccessRow>,
    /// What holds for the whole machine, in sentences: a locked team, a
    /// hosted machine's editors having full use.
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AccessTeam {
    pub id: String,
    pub name: String,
    /// Locked: only its owners get in.
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AccessSession {
    pub id: SessionId,
    pub name: String,
}

/// One person, team, link or guest that reaches the machine, and as what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct AccessRow {
    /// `owner` (the machine's), `team_owner` (a team's other owner, an
    /// owner here), `team_role` (a team member by the roster), `share` (a
    /// session share), `team_share` (a member of a team a session was
    /// shared with), `link` (a read-only link: to a session, or to one
    /// pane), `guest` (an ssh invite), `trust` (minutes to type into one
    /// pane).
    pub kind: String,
    /// Whose word: `this_machine` (its own files and memory) or `roster`
    /// (the team's signed roster, checked by this machine).
    pub word: String,
    /// What to call them.
    pub who: String,
    /// Their principal id (`account:…`, `tailnet:…`, `team:…`, `link:…`),
    /// where there is one.
    #[serde(default)]
    pub principal: Option<String>,
    pub role: arugula_core::Role,
    /// Where they reach: one session, one pane (in `session`), or every
    /// session (neither).
    #[serde(default)]
    pub session: Option<SessionId>,
    #[serde(default)]
    pub pane: Option<PaneId>,
    /// A "from now" share: since when (ms), and nothing before it.
    #[serde(default)]
    pub from_ms: Option<u64>,
    /// When it ends (ms): a link, an invite, trust.
    #[serde(default)]
    pub until_ms: Option<u64>,
    /// A word more: "full use, as an owner" on a hosted machine's editor,
    /// how an invite may be used, which team a share came through.
    #[serde(default)]
    pub note: Option<String>,
}
/// `GET /api/doc-links/ID` (#1066): a shared Doc's URL, with its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocLinkUrl {
    pub url: String,
}

/// What `POST /api/panes/N/close` answers: `{}`, or, when the block owned
/// a git worktree (an agent started with a `worktree`, or on an issue),
/// what became of it (AR-2, #1476).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Closed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<WorktreeOutcome>,
    /// The display blocks it opened that closed with it (Arugula #1743).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opened: Vec<PaneId>,
}

/// What an agent block's last turn produced (AR-1, #1475): its final
/// message as clean text, and the work it left in the block's git repo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnResult {
    /// The agent's final message of the last turn (its last, by its ACP
    /// `messageId`, not the turn's earlier ones): no thoughts, tool calls
    /// or notes. Past [`TurnResult::MESSAGE_MAX`], its start is cut (and
    /// marked), since its end is the summary.
    pub message: String,
    /// Present when the block's directory is in a git repo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<Work>,
}

impl TurnResult {
    /// The most characters of `message` kept.
    pub const MESSAGE_MAX: usize = 8000;

    /// One line for a summary: the message's start, then the work, with
    /// uncommitted files first since they're what a reader must not miss.
    pub fn line(&self) -> String {
        let mut first: String = self.message.split_whitespace().collect::<Vec<_>>().join(" ");
        if first.chars().count() > 200 {
            first = first.chars().take(200).collect::<String>() + "…";
        }
        let mut out = format!("\"{first}\"");
        if let Some(w) = &self.work {
            out.push_str(" · ");
            out.push_str(&w.line());
        }
        out
    }
}

/// What a turn left in a git repo (AR-1, #1475).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    /// The worktree the agent block owns, absolute, when it owns one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    /// The checked-out branch, or `(detached)`.
    pub branch: String,
    /// HEAD, abbreviated.
    pub head: String,
    /// HEAD is in some remote-tracking branch.
    pub pushed: bool,
    /// Paths `git status --porcelain` lists: changed, staged or untracked.
    /// At most 50; `uncommitted_total` says how many there are.
    #[serde(default)]
    pub uncommitted: Vec<String>,
    #[serde(default)]
    pub uncommitted_total: u32,
    /// `"SHA subject"` for each commit since the turn began (newest first).
    /// Absent when HEAD at the turn's start isn't known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commits: Option<Vec<String>>,
    /// `git diff --stat` from the turn's start to HEAD; same condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diffstat: Option<String>,
}

impl Work {
    /// "branch foo at abc1234 (pushed), 2 uncommitted files, 1 commit (+10 -2)".
    pub fn line(&self) -> String {
        let mut out =
            format!("branch {} at {} ({})", self.branch, self.head, if self.pushed { "pushed" } else { "not pushed" });
        if self.uncommitted_total > 0 {
            let n = self.uncommitted_total;
            out.push_str(&format!(", UNCOMMITTED: {n} file{}", if n == 1 { "" } else { "s" }));
        }
        if let Some(c) = &self.commits {
            let n = c.len();
            out.push_str(&format!(", {n} commit{}", if n == 1 { "" } else { "s" }));
            if let Some(d) = self.diffstat.as_deref().and_then(|d| d.lines().last()) {
                let (plus, minus) = (count(d, "insertion"), count(d, "deletion"));
                out.push_str(&format!(" (+{plus} -{minus})"));
            }
        }
        out
    }
}

/// The number before `word` in a `--stat` summary line.
fn count(line: &str, word: &str) -> u32 {
    line.split(", ")
        .find(|p| p.contains(word))
        .and_then(|p| p.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// What closing a block did to its worktree: removed, or kept with the
/// reason. Arugula never removes one with uncommitted or unmerged work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WorktreeOutcome {
    /// The worktree, absolute.
    pub path: String,
    pub branch: String,
    pub outcome: WorktreeFate,
    /// Why it was kept (or a note on removing it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum WorktreeFate {
    /// The worktree and its local branch are gone.
    Removed,
    /// Both stay; `why` says what stopped it.
    Kept,
}

/// One line of the card *What your agent can do here*: `GET /api/agent-can`
/// (the `agent_can.get` operation). The daemon's MCP tools each have one,
/// or are part of another's, and only those this machine offers are sent:
/// their Labs flags, a forge login here, control and its grants, as the
/// agent's `capabilities` says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AgentCan {
    /// The MCP tool it is (`show`, `doc`).
    pub tool: String,
    /// The rest of "Ask it to …".
    pub ask: String,
    /// A prompt to copy.
    pub example: String,
}

/// How a Doc is laid out: one page (`doc`), its sections as tabs (`tabs`),
/// or a prototype alone (`prototype`). A Doc that doesn't say is `doc`. A
/// layout this build doesn't know (a newer peer's) reads as `doc`, never as
/// an error. A Doc's tabs are its sections; "tab" elsewhere is a session's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum DocLayout {
    #[default]
    Doc,
    Tabs,
    Prototype,
}

impl DocLayout {
    pub fn is_doc(&self) -> bool {
        *self == DocLayout::Doc
    }

    /// The name it has on the wire and in `meta.json`.
    pub fn as_str(&self) -> &'static str {
        match self {
            DocLayout::Doc => "doc",
            DocLayout::Tabs => "tabs",
            DocLayout::Prototype => "prototype",
        }
    }

    /// The layout named `s`; one this build doesn't know is `doc`.
    pub fn from_name(s: &str) -> DocLayout {
        match s {
            "tabs" => DocLayout::Tabs,
            "prototype" => DocLayout::Prototype,
            _ => DocLayout::Doc,
        }
    }
}

impl<'de> Deserialize<'de> for DocLayout {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(DocLayout::from_name(&String::deserialize(d)?))
    }
}

/// One Doc in the library (#1493): `GET /api/docs`. `open` is the block
/// that shows it now, `shared` its link's dates and id (never its key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct DocRow {
    pub id: String,
    pub title: String,
    pub made: u64,
    pub updated: u64,
    /// Who made it: an agent (`mcp:NAME`), a person's driver name, or
    /// `migrated` for a Doc that predates the library.
    pub by: String,
    #[serde(default)]
    pub open: Option<PaneId>,
    #[serde(default)]
    pub shared: Option<DocShared>,
    /// Its opening line, as plain text (#588). Empty until it has one.
    #[serde(default)]
    pub summary: String,
    /// Its sections, for the list's picture of its shape and its outline.
    #[serde(default)]
    pub sections: Vec<DocSectionShape>,
    /// How it is laid out; `doc` for a Doc that never said, and from a
    /// daemon from before layouts.
    #[serde(default)]
    pub layout: DocLayout,
}

/// One section of a Doc, as the Docs list shows it (#588). A fenced block is
/// a figure and not words, or a prototype's code reads as a long essay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocSectionShape {
    pub heading: String,
    pub words: u32,
    pub figures: u32,
}

/// `GET /api/docs/ID/preview` (#588): a Doc's first paragraphs, as plain
/// text, without opening it in a block.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocPreview {
    pub opening: Vec<String>,
}

/// One section of a Doc as `GET /api/docs/ID/content` has it: the Doc block's
/// entry. `body` is null while the section is pending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocContentEntry {
    pub id: String,
    pub heading: String,
    pub intent: String,
    pub body: Option<String>,
    pub rev: u64,
}

/// A picture a Doc keeps, as its state lists it; `doc.asset` has the bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocContentAsset {
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub rev: u64,
}

/// `GET /api/docs/ID/content` (#608): the Doc read from its files, without
/// opening it in a block, in the shape the Doc block's state has, so the
/// same renderer draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct DocContent {
    pub title: String,
    pub entries: Vec<DocContentEntry>,
    #[serde(default)]
    pub assets: Vec<DocContentAsset>,
    pub rev: u64,
    /// The Doc's id in the library.
    #[serde(default)]
    pub doc: Option<String>,
    /// The folder couldn't be read back: what to tell the person.
    #[serde(default)]
    pub error: Option<String>,
}

/// `GET /api/docs/ID/assets/NAME` (#608): a picture, as the Doc block's
/// `doc_asset` answers it. The type is what the bytes say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocAsset {
    pub mime: String,
    /// Base64.
    pub data: String,
}

/// When a Doc was shared with a link, and last updated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocShared {
    pub made: u64,
    pub updated: u64,
    /// The link's id, as control's list of shared Docs names it (never the
    /// key): that list titles its rows from it (UI audit #174).
    #[serde(default)]
    pub link: String,
}

/// `POST /api/docs/open` (#1493): a Doc from the library in a block. Exactly
/// one of `id` and `link` names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct DocOpenRequest {
    /// The Doc's id (`docs.list` has them).
    #[serde(default)]
    pub id: Option<String>,
    /// A link's id, as control's Shared Docs lists it (#1494): the Doc that
    /// link shares.
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub split: Option<PaneId>,
}

/// `POST /api/docs/ID/share`: `update` makes the Doc's link show it as it is
/// now (it has one already); otherwise the Doc gets a link.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocShareRequest {
    #[serde(default)]
    pub update: bool,
}

/// The block that shows the Doc: the one that had it open, or a new one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocOpened {
    pub pane: PaneId,
}

/// `POST /api/docs/ID/move` (Arugula #863): give a Doc to a team. The team
/// Doc is made from it, and the library keeps only a pointer to it. With no
/// `project`, the current one (the one rule MCP's tools choose by), which
/// must be a team's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct DocMoveRequest {
    #[serde(default)]
    pub project: Option<String>,
}

/// Where a Doc went: the team's project and the team Doc there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct DocMoved {
    /// The project's id (`prj_…`) and name.
    pub project: String,
    pub name: String,
    /// The team Doc's id (`pdc_…`), and its page on the platform.
    pub id: String,
    #[serde(default)]
    pub link: Option<String>,
}

/// A team's project a Doc can move to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocTeam {
    pub project: String,
    pub name: String,
}

/// `GET /api/docs/team` (Arugula #863): the team a Doc here would move to
/// with no project named, so the Docs page can offer Move to <team>. Null
/// when the current project is a personal one, or control can't say (`why`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct DocTeams {
    #[serde(default)]
    pub team: Option<DocTeam>,
    #[serde(default)]
    pub why: Option<String>,
}

/// What a route answers when it has nothing to say: `{}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Empty {}

/// `POST /api/invite`: share a session with someone and tell them, and only
/// them (#233; the owner's).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct InviteRequest {
    pub session: SessionId,
    /// `tailnet:<login>`, `account:<id>`, or a name: someone shared with,
    /// or in a checked roster.
    pub who: String,
    #[serde(default)]
    pub role: Option<arugula_core::Role>,
    #[serde(default)]
    pub note: Option<String>,
    /// Where it opens (default: the session's first pane).
    #[serde(default)]
    pub pane: Option<PaneId>,
    /// With history (default: from now on), for a new grant.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub history: bool,
    /// An editor may also type on this machine's pane for so long (M14).
    #[serde(default)]
    pub drive_minutes: Option<u32>,
    /// For an `account:` no grant or pin vouches for: their root device,
    /// whose fingerprint the owner checked with them.
    #[serde(default)]
    pub root: Option<String>,
    /// Their window follows the inviter's: to watch (#1473). Opening the
    /// invite starts following whichever of the owner's windows is there.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub follow: bool,
}

/// How an invite's push went: `sent` once a subscription took it,
/// `pending` while control can't reach them yet, else `unreachable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum InviteDelivery {
    Sent,
    Pending,
    Unreachable,
}

impl InviteDelivery {
    /// `sent`, `pending` or `unreachable`.
    pub fn as_str(self) -> &'static str {
        match self {
            InviteDelivery::Sent => "sent",
            InviteDelivery::Pending => "pending",
            InviteDelivery::Unreachable => "unreachable",
        }
    }
}

/// What an invite granted: the role they hold now, and whether this invite
/// gave it (`false`: they held it already).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InviteGrant {
    pub session: SessionId,
    pub principal: String,
    #[serde(default)]
    pub name: String,
    pub role: arugula_core::Role,
    #[serde(default)]
    pub granted: bool,
}

/// What an invite answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Invited {
    pub invite: String,
    pub grant: InviteGrant,
    pub pane: PaneId,
    pub delivery: InviteDelivery,
    /// Why it isn't `sent`.
    pub reason: Option<String>,
    /// Whether they may drive (`drive_minutes`), when that was asked.
    pub drive: Option<bool>,
}

/// `POST /api/conversations/open` (M33): a Claude Code conversation as an
/// agent block.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct OpenConversationRequest {
    /// Its id, or a unique prefix.
    pub id: String,
    /// Then `continue` or `fork` it.
    #[serde(default)]
    pub then: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub split: Option<PaneId>,
    #[serde(default)]
    pub from_pane: Option<PaneId>,
    /// With `then` `continue` (Arugula #1466): the first prompt it goes on
    /// with. An older daemon ignores it and only continues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
}

/// What opening a conversation answers: its block (`opened`: made now, not
/// there already), and why `then` didn't go through, if it didn't.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct OpenConversationResponse {
    pub block: PaneId,
    pub opened: bool,
    pub conversation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `POST /api/conversations/continue`: a Claude Code or Codex conversation
/// going on in a terminal pane, the person's own `claude --resume <id>` (or
/// `codex resume <id>`) in its folder, in a new tab named after it: no
/// adapter to install. The pane
/// or block that has it already, if one of ours does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct ContinueConversationRequest {
    /// Its id, or a unique prefix.
    pub id: String,
    /// Its folder is gone: run it in home instead.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub home: bool,
    /// The new tab's session (name or id). Default: `from_pane`'s, else
    /// the first.
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub from_pane: Option<PaneId>,
    /// It's running in a terminal outside Arugula: stop it there first
    /// (Move here; SIGINT, then SIGTERM, never SIGKILL), then continue it.
    /// Refused if it won't stop or isn't the owner's.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub move_here: bool,
}

/// What continuing a conversation answers: the pane it goes on in
/// (`opened`: made now, not there already), or, with none, that its folder
/// is gone (`folder_gone`: ask again with `home`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct ContinueConversationResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<PaneId>,
    pub opened: bool,
    pub conversation: String,
    /// The folder it runs in, or would have.
    pub cwd: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub folder_gone: bool,
}

/// `POST /api/team-pins`: the teams the owner's browser pinned, and those
/// it left (#233; the owner's). Their rosters are checked against these.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct TeamPinsRequest {
    /// Team id to `<founder device>.<founder's root>`, as the owner's
    /// browser pinned it.
    #[serde(default)]
    pub pins: std::collections::BTreeMap<String, String>,
    /// Teams pinned here that the owner's account is no longer in: their
    /// members stop being nameable.
    #[serde(default)]
    pub drop: Vec<String>,
}

/// `GET` and `POST /api/team-pins`: the teams pinned here, and those whose
/// rosters this machine checked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TeamPins {
    pub pins: std::collections::BTreeMap<String, String>,
    pub checked: Vec<String>,
}

/// `POST /api/acl`: give someone a role on a session, or take it away
/// (`role` null). The owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AclSetRequest {
    pub session: SessionId,
    /// `tailnet:<login>` (or `account:<id>` from control).
    pub principal: String,
    #[serde(default)]
    pub name: Option<String>,
    /// `null` revokes.
    pub role: Option<arugula_core::Role>,
    /// False: "from now", no history from before this (M13).
    #[serde(default = "acl_history")]
    pub history: bool,
    /// For `account:<id>` (M19): their root device, as the owner saw it
    /// (they compare its fingerprint with the person). For `team:<id>`
    /// (M30): `<founder device>.<founder's root>`, as the owner's browser
    /// pinned the team.
    #[serde(default)]
    pub root: Option<String>,
}

fn acl_history() -> bool {
    true
}

/// `POST /api/links`: a read-only link to one session (M19), live until it
/// expires. The owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkRequest {
    pub session: SessionId,
    /// The link's X25519 public key, hex (its private half travels in the
    /// link's fragment and never reaches the daemon).
    pub key: String,
    #[serde(default = "link_ttl")]
    pub ttl_secs: u64,
    /// With history (default: from now on).
    #[serde(default)]
    pub history: bool,
}

/// `GET /api/links`'s query string: one session's links, or every session's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinksQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
}

/// One row of `GET /api/links`: a read-only link to a session that still
/// works. Its key stays out: the private half never reached the machine, so
/// a link can't be read back from here, only ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionLink {
    /// What `DELETE /api/links/ID` takes: the hash in its `link:<hash>`
    /// principal.
    pub id: String,
    pub session: SessionId,
    #[serde(default)]
    pub made_ms: u64,
    #[serde(default)]
    pub expires_ms: u64,
}

fn link_ttl() -> u64 {
    3600
}

/// What an MCP client token may do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenScope {
    /// Everything the owner may.
    #[default]
    Full,
    /// The read-only tools.
    Read,
}

/// `POST /api/mcp/tokens`: a token for an MCP client that reaches `/mcp`
/// over HTTP. The owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpTokenRequest {
    pub name: String,
    #[serde(default)]
    pub scope: TokenScope,
}

/// A client token as listed (never the token itself).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenInfo {
    pub name: String,
    pub scope: TokenScope,
    pub created_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_ms: Option<u64>,
    /// Only when it was just made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

/// `GET /api/signin-link`: the link that signs a browser in on this
/// machine (`arugula web`). Over the socket only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SigninLink {
    pub url: String,
}

/// What "needs you" notifications someone other than the owner gets (M29):
/// agents in these sessions, or everything they may edit here ("this team's
/// agents" on a team daemon). The owner always is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NotifyPref {
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub sessions: std::collections::BTreeSet<SessionId>,
}

/// `POST /api/notify`: opt in or out of a session's agents, or all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct NotifyRequest {
    /// One session; none: everything you may edit here.
    #[serde(default)]
    pub session: Option<SessionId>,
    pub on: bool,
}

// ---- the routes the web client doesn't call (#446): the CLI's, agents' and
// hooks'. Where a body or answer holds a shape another crate owns (a Claude
// Code hook's input, a block's config, the daemon's own inventory records),
// that part stays a `serde_json::Value`, and the type around it says the rest.

/// `POST /api/panes/N/ask` (`arugula ask`): AskUserQuestion's questions, to
/// show beside a terminal (or a browser or app block, M35) and wait for the
/// answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct AskRequest {
    /// AskUserQuestion's `questions`, as the hook got them.
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub questions: serde_json::Value,
    /// The tool use's id, so asking again (after a daemon restart) is the
    /// same question.
    #[serde(default)]
    pub id: Option<String>,
    /// What raised it, when that isn't Claude Code's hook (M35: `hud`, for
    /// a studio box's agent asking on a browser or app block).
    #[serde(default)]
    pub source: Option<String>,
    /// Who asks, as the card names it ("hud asks").
    #[serde(default)]
    pub agent: Option<String>,
    /// The asking CLI's process id (`arugula ask`, Arugula #469): the card
    /// goes beside a terminal only when that process is in front of it
    /// ([`HOOK_PID`] says how); otherwise the answer is `terminal` at once.
    /// None: an older CLI, or not a hook, taken as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

/// How a question was answered: `accept` with the card's fields, the hook's
/// `output` for Claude Code and who answered; `decline` (skipped);
/// `terminal` (answer in the terminal); `withdrawn`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum AskAnswer {
    Accept {
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(type = "unknown"))]
        content: serde_json::Value,
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(type = "unknown"))]
        output: serde_json::Value,
        by: Option<crate::Driver>,
    },
    Decline {
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(type = "unknown"))]
        output: serde_json::Value,
        by: Option<crate::Driver>,
    },
    Terminal,
    Withdrawn,
}

/// `POST /api/panes/N/ask/withdraw`: the asker gave up (the question with
/// this `id`, else whatever the pane asks).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct WithdrawRequest {
    #[serde(default)]
    pub id: Option<String>,
    /// The CLI's process id, as its question or permission sent it (Arugula
    /// #469): one not in front of the terminal takes nothing back there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

/// `POST /api/panes/N/permit` (`arugula hook`): Claude Code's
/// `PermissionRequest` hook input, of which the daemon reads these. A field
/// that is missing or isn't what Claude Code sends reads as absent, as it
/// always did.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct PermitRequest {
    #[serde(default, deserialize_with = "string_or_none")]
    pub tool_name: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub tool_input: serde_json::Value,
    #[serde(default, deserialize_with = "string_or_none")]
    pub session_id: Option<String>,
    #[serde(default, deserialize_with = "string_or_none")]
    pub agent_id: Option<String>,
    /// Claude Code's suggestions for rules to keep (an array, else ignored).
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub permission_suggestions: Option<serde_json::Value>,
    /// [`HOOK_PID`]: the CLI's process id (Arugula #469). A permission
    /// from one not in front of the terminal is `withdrawn` at once, which
    /// leaves it to Claude Code's own dialog.
    #[serde(default, rename = "arugula_pid", skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

/// A string where there is one; anything else is none.
fn string_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => Some(s),
        _ => None,
    })
}

/// How a permission card was answered: `allow` or `deny` with the hook's
/// `output`, or `withdrawn`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PermitAnswer {
    Allow {
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(type = "unknown"))]
        output: serde_json::Value,
    },
    Deny {
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(type = "unknown"))]
        output: serde_json::Value,
    },
    Withdrawn,
}

/// The field `arugula hook` adds to a `PostToolUse` of a session a person
/// drives (#644): it wants a mention that's waiting, if there is one.
pub const HOOK_TAKES_MENTION: &str = "arugula_takes_mention";

/// Set in the hook's input by a CLI that acks each follow-up it's given
/// once it printed it (#630, [`PaneFollowUpAck`](crate::op::ops::PaneFollowUpAck)):
/// until then the daemon keeps it, and offers it again if no ack comes.
pub const HOOK_ACKS: &str = "arugula_acks";

/// The field `arugula hook` adds to a `SessionStart` whose session was told
/// how a mid-turn mention arrives (`flags::MENTIONS_STEERING`, #644). Only
/// those sessions take one at a tool call: a session that started before
/// could read it as injected text, so it keeps getting them between turns.
pub const HOOK_MENTIONS_TOLD: &str = "arugula_mentions_told";

/// The field `arugula hook` and `arugula inbox` add to a hook's input
/// (Arugula #469): the CLI's own process id. Their pane comes from
/// `ARUGULA_PANE`, which an editor or the desktop app started from a pane
/// inherits, so a terminal takes a hook only from a process in front of it:
/// in its foreground job, or in the pane a `tmux` client there shows
/// (`procinfo::in_front`, as live signals do since #453). A hook from
/// anywhere else goes to no pane: it changes nothing there, puts no card
/// there and waits for nothing, so Claude Code asks in its own dialog. One
/// without it (an older CLI) is taken as it always was.
pub const HOOK_PID: &str = "arugula_pid";

/// What `POST /api/panes/N/hook` answers. Empty, unless the hook asked
/// ([`HOOK_TAKES_MENTION`]) and a mention was waiting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookAnswer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up: Option<HookFollowUp>,
}

/// A mention taken at a tool call (#644): its framed text, and who sent it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookFollowUp {
    pub text: String,
    pub by: crate::Driver,
    /// What to ack once it's printed (#630), for a CLI that acks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
}

/// `POST /api/panes/N/inbox` (`arugula inbox`): a follow-up for the agent,
/// or `replaced` when a newer waiter took over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum InboxAnswer {
    FollowUp {
        #[serde(default)]
        text: String,
        #[serde(default)]
        by: crate::Driver,
        /// What to ack once it's printed (#630), for a CLI that acks.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        id: Option<u64>,
    },
    Replaced,
}

/// `POST /api/panes/N/followup-ack` (#630): the follow-up `id` the CLI was
/// given is printed for Claude Code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FollowUpAck {
    pub id: u64,
}

/// `POST /api/panes/N/followup`: the agent's next instruction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FollowUpRequest {
    pub text: String,
}

/// What a follow-up answers: `delivered` it went straight in (else it waits
/// for the agent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FollowedUp {
    pub delivered: bool,
    /// It waits for Claude Code in a terminal whose hooks aren't installed
    /// (#630): it goes in once they are, or when the pane's owner delivers
    /// it from its card.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
}

/// What answering a question or permission card on a terminal or block
/// says: the id of what was answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Answered {
    pub answered: String,
}

/// `GET /api/sessions/N/secrets`: a pane of the session whose recent output
/// looks like it holds a secret, and what kinds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SecretFinding {
    pub pane: PaneId,
    pub kinds: Vec<String>,
}

/// `GET /api/panes/N/diff` (M28): the edit a pane's diff card shows, before
/// and after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PaneDiff {
    pub diff: crate::DiffInfo,
    pub old: String,
    pub new: String,
}

/// `GET /api/blocks/N`: where a block is and what it's doing. `state` is
/// the block's own (each type has its shape).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Described {
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub info: PaneSummary,
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub state: serde_json::Value,
}

/// `GET /api/conversations` (M33): Claude Code conversations on this
/// machine, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConversationList {
    #[serde(default)]
    pub conversations: Vec<ConversationRow>,
    /// How many there are, before `limit`.
    #[serde(default)]
    pub total: usize,
    /// The owner folded Your work to one line (Arugula #2135). Always
    /// sent, so a page knows this daemon keeps it: one before had neither.
    #[serde(default)]
    pub folded: bool,
    /// The folders the owner hid from Your work, by path (Arugula #2135).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<String>>", optional))]
    pub hidden: Vec<String>,
}

/// `POST /api/conversations/view` (Arugula #2135): how the owner keeps Your
/// work on this machine, for every browser, phone and app that reaches it.
/// Each field left out stays as it was.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct ConversationsViewRequest {
    /// Fold Your work to one line, or open it.
    #[serde(default)]
    pub folded: Option<bool>,
    /// Hide this folder.
    #[serde(default)]
    pub hide: Option<String>,
    /// Show this hidden folder again.
    #[serde(default)]
    pub show: Option<String>,
}

/// How the owner keeps Your work on this machine, as it is now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConversationsView {
    #[serde(default)]
    pub folded: bool,
    /// Hidden folders, in the order they were hidden.
    #[serde(default)]
    pub hidden: Vec<String>,
}

/// A conversation as the daemon's index has it (its own record, kept as
/// JSON here), with the agent block that has it open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(type = "Record<string, unknown> & { block: number | null }"))]
pub struct ConversationRow {
    #[serde(flatten)]
    pub conversation: serde_json::Value,
    pub block: Option<PaneId>,
}

/// What `GET /api/conversations` takes as its query string (M33). It is
/// written as `limit`, `all`, `live`, `cwd` and `q` in that order, a flag
/// as `1` and left out when off, as `arugula claude ls` always wrote it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationsQuery {
    pub limit: Option<usize>,
    /// Everything: other sources, archived ones, ones whose folder is gone.
    #[serde(default, deserialize_with = "flag", serialize_with = "on", skip_serializing_if = "is_off")]
    pub all: bool,
    /// Only ones a process holds now.
    #[serde(default, deserialize_with = "flag", serialize_with = "on", skip_serializing_if = "is_off")]
    pub live: bool,
    /// Under this folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Words in the title, prompts or folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
}

/// What `GET /api/panes/N/conversation` takes as its query string
/// (Arugula #1591): the `rev` the caller has, so an unchanged conversation
/// answers without its Markdown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneConversationQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
}

/// `GET /api/panes/N/conversation` (Arugula #1591): the Claude Code
/// conversation a terminal pane runs, read from its transcript file, as an
/// agent block's Markdown (`capture --text`'s). `session` is None when no
/// conversation was found, and `why` says why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PaneConversation {
    #[serde(default)]
    pub session: Option<String>,
    /// What it was read at: the same rev, the same Markdown.
    #[serde(default)]
    pub rev: String,
    /// None when it's the rev asked for (or none was found).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub markdown: Option<String>,
    /// The same conversation as an agent block's entries (its state's
    /// `entries`), with the Markdown: the agent panel draws them as the
    /// block does (Arugula #1793).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional, type = "unknown[]"))]
    pub entries: Option<Vec<serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// A query flag: `1`, `true`, `yes` or empty (`?all`) are on.
fn flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let s = String::deserialize(d)?;
    Ok(matches!(s.as_str(), "" | "1" | "true" | "yes" | "on"))
}

fn on<S: serde::Serializer>(_: &bool, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str("1")
}

fn is_off(b: &bool) -> bool {
    !b
}

/// One of this machine's named ACP agents (Arugula #1598): a short name an
/// approval card can start, and the command line it runs. Kept by the
/// daemon in its own settings, owner only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AcpAgent {
    /// Lowercase `a-z`, `0-9` and `-`, 1 to 32 characters; never `claude`
    /// or `codex`.
    pub name: String,
    /// The command line, split on whitespace with simple quotes.
    pub command: String,
}

/// `GET /api/agents/acp` (Arugula #1598): this machine's named ACP agents,
/// by name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AcpAgents {
    pub agents: Vec<AcpAgent>,
}

/// What `POST /api/agents/adapters/KIND/install` takes, all of it optional
/// (a call with no body is `Default`): where its pane goes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallAdapterRequest {
    #[serde(default)]
    pub split: Option<PaneId>,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub from_pane: Option<PaneId>,
}

/// `GET /api/agents/adapters` (#111): whether Claude Code's and Codex's
/// adapters can start here (each one's own record).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Adapters {
    #[cfg_attr(feature = "ts", ts(type = "Array<unknown>"))]
    pub adapters: Vec<serde_json::Value>,
}

/// `GET /api/ide` (M28): arugulad as Claude Code's IDE, and the other IDEs
/// registered beside it. Off, it's only `on: false`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct IdeInfo {
    #[serde(default)]
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub lock_dir: Option<std::path::PathBuf>,
    /// Which IDE gets diffs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diffs: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub others: Option<Vec<IdeOther>>,
}

/// Another IDE registered with Claude Code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IdeOther {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub port: u16,
    pub pid: Option<u32>,
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub alive: bool,
}

/// `PUT /api/ide`: which IDE gets Claude Code's diffs (`arugula`, or
/// another's name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IdeDiffsRequest {
    pub diffs: String,
}

/// What `PUT /api/ide` answers: the IDE that gets diffs now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IdeDiffs {
    pub diffs: String,
}

/// `POST /api/ide/mention` (M28): put `@file#Lstart-end` in Claude Code's
/// prompt in a pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IdeMentionRequest {
    /// The terminal Claude Code runs in.
    pub pane: PaneId,
    pub file: String,
    /// Lines, from 1.
    pub start: u32,
    pub end: u32,
}

/// What a mention answers: how many Claude Code connections it went to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IdeMentioned {
    pub sent: usize,
}

/// `POST /api/panes/N/nvim` (#1731): Open in editor, with the Editor
/// preference nvim. A file at its line in the nvim already running in pane
/// N, else in another pane of its tab, else in a new pane beside N running
/// `nvim +LINE FILE` in the file's directory, on N's machine. No file: the
/// nvim already there, else a new one in N's directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct NvimOpenRequest {
    /// The file: whole, or relative to the pane's directory.
    #[serde(default)]
    pub file: Option<String>,
    /// Its line, from 1.
    #[serde(default)]
    pub line: Option<u32>,
}

/// Where Open in editor put the file, for the page to show that pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimOpened {
    /// The pane whose nvim has it.
    pub pane: PaneId,
    pub how: NvimWhere,
}

/// Which nvim [`NvimOpened`] went to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum NvimWhere {
    /// The one running in the pane it was asked for.
    Pane,
    /// One running in another pane of its tab.
    Tab,
    /// None ran there: a new pane beside it runs one.
    New,
}

/// `POST /api/panes/N/nvim-plugin` (#1733): what installing arugula.nvim
/// into the nvim a pane runs did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimPluginInstalled {
    /// Where it is: `stdpath("data")/site/pack/arugula/start/arugula.nvim`
    /// of that nvim, on the pane's machine.
    pub dir: String,
    /// The copy's version stamp: the daemon's release and its files' hash.
    pub version: String,
    /// The plugin loaded and joined as the pane within a few seconds. When
    /// it didn't, the copy is still there and nvim loads it next start.
    pub joined: bool,
}

/// `GET /api/nvim-plugin` (#1733): the copies of arugula.nvim this daemon
/// installed, and the version it carries now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimPluginCopies {
    /// The version stamp the daemon would install now.
    pub version: String,
    #[serde(default)]
    pub copies: Vec<NvimPluginCopy>,
}

/// One copy of arugula.nvim that Arugula installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimPluginCopy {
    pub dir: String,
    /// The version stamp its marker file says.
    pub version: String,
}

/// `POST /api/panes/N/nvim/help` (#1735): the `:help` tag to open in the
/// pane's nvim, exactly as `:help` takes it (`gv`, `CTRL-O`, `]<Space>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimHelpRequest {
    pub tag: String,
}

/// `DELETE /api/nvim-plugin` (#1733): the copies Arugula installed that
/// it deleted. A copy without Arugula's marker file is never touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimPluginRemoved {
    #[serde(default)]
    pub removed: Vec<String>,
}

/// `POST /api/panes/N/nvim-block` (#1734): "New editor block" with nvim,
/// beside pane N: a terminal typed as an editor, running nvim with
/// arugula.nvim and the page's colors, in a folder or at a file and line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct NvimBlockRequest {
    /// The folder it opens in (none: the file's, else pane N's).
    #[serde(default)]
    pub dir: Option<String>,
    /// A file to open: whole, or relative to the folder.
    #[serde(default)]
    pub file: Option<String>,
    /// Its line, from 1.
    #[serde(default)]
    pub line: Option<u32>,
    /// On this host even when pane N's tab is a machine's (a VM tab).
    #[serde(default)]
    pub local: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimBlockOpened {
    pub pane: PaneId,
}

/// `POST /api/nvim/theme` (#1734): the page's palette as nvim's colors,
/// for every nvim block on this machine, now and when one starts. The
/// latest wins, as with an editor block's VS Code colors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimTheme {
    /// `background` is `light`.
    pub light: bool,
    /// Highlight groups by name (`Normal`, `@string`), as `nvim_set_hl`
    /// takes them.
    pub groups: std::collections::BTreeMap<String, NvimHl>,
    /// `g:terminal_color_0` to `_15`.
    #[serde(default)]
    pub terminal: Vec<String>,
}

/// One highlight group: colors as `#rrggbb`, or a link to another group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields = nullable))]
pub struct NvimHl {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub undercurl: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub reverse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NvimThemed {
    /// The nvim blocks it went to now (the rest get it when they start).
    pub blocks: u32,
}

/// `GET /api/rules` (#166): the standing permission rules agent blocks
/// answer from, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Rules {
    #[serde(default)]
    pub rules: Vec<StandingRule>,
}

/// One standing permission rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct StandingRule {
    pub tool: String,
    /// Only titles starting with this (word for word); the whole tool
    /// without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// Blocks working in this directory or under it; every block without
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The VM (sprite) the directory is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    /// When it was made (ms since the epoch), and the request that made it.
    #[serde(default)]
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Its place in the list: what `DELETE /api/rules/{index}` names.
    pub index: usize,
    /// How it reads.
    #[serde(default)]
    pub text: String,
}

/// `GET /api/hosted/setup` (M183): a hosted machine's setup as its daemon
/// ran it on the box's first boot, and where each repo it cloned stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HostedSetup {
    /// `setting_up`, `ready` or `failed`; none when this isn't a hosted
    /// machine, or its setup hasn't started.
    pub status: Option<String>,
    /// The step it's on, or the one that failed.
    #[serde(default)]
    pub step: String,
    /// The pane it runs in.
    pub pane: Option<PaneId>,
    /// A failed setup's last lines.
    #[serde(default)]
    pub tail: String,
    /// The hash of the spec it ran.
    #[serde(default)]
    pub spec_hash: String,
    /// The repos it cloned, then any other repo in the box's homes with
    /// work a rebuild would lose (Arugula #932).
    #[serde(default)]
    pub repos: Vec<HostedRepo>,
    /// Where it looked for work a rebuild would lose. None from a daemon
    /// before Arugula #932, which looked only at the cloned repos'
    /// checked-out branches and their files.
    #[serde(default)]
    pub check: Option<HostedCheck>,
}

/// Where a hosted machine looked for work a rebuild would lose (Arugula
/// #932): every git repo in its homes, each local branch and stash.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HostedCheck {
    /// The homes it looked through: the box's user's and each session
    /// user's.
    #[serde(default)]
    pub homes: Vec<String>,
    /// What it couldn't look at, and why: work there may be lost.
    #[serde(default)]
    pub missed: Vec<HostedMissed>,
}

/// A home or repo a hosted machine couldn't look at.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HostedMissed {
    pub dir: String,
    pub why: String,
}

/// A repo on a hosted machine (one its setup cloned, or one found in its
/// homes), and what isn't pushed from it. A repo's linked worktree is one
/// of these too, with its own files; its branches and stashes are on the
/// repo's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HostedRepo {
    /// Where it is on the box.
    pub dir: String,
    pub url: String,
    /// Its branch (empty: detached).
    #[serde(default)]
    pub branch: String,
    /// Files changed or not tracked (ignored ones aside).
    #[serde(default)]
    pub changed: u32,
    /// Commits on no remote branch: on any local branch (only the
    /// checked-out one before Arugula #932), or a detached HEAD.
    #[serde(default)]
    pub unpushed: u32,
    /// Each local branch with commits on no remote branch (Arugula #932),
    /// and a detached HEAD's as `HEAD`.
    #[serde(default)]
    pub branches: Vec<HostedBranch>,
    /// Its `git stash` entries.
    #[serde(default)]
    pub stashes: u32,
    /// Why it couldn't be read (not cloned, not a repo).
    pub error: Option<String>,
}

/// A local branch with commits on no remote branch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HostedBranch {
    pub name: String,
    pub commits: u32,
}

impl HostedRepo {
    /// It holds work a rebuild would lose.
    pub fn dirty(&self) -> bool {
        self.changed > 0 || self.unpushed > 0 || self.stashes > 0
    }
}

/// `GET /api/hosts/self/shell-env` (#74): the shell environment blocks that
/// run your tools get: its `PATH` and the names of the rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ShellEnv {
    #[serde(default)]
    pub shell: String,
    pub ok: bool,
    pub error: Option<String>,
    #[serde(default)]
    pub ms: u64,
    pub path: Option<String>,
    #[serde(default)]
    pub vars: Vec<String>,
}

/// `GET /api/hosts/self/agents` (#145): the agents configured on this
/// machine, as chant last found them (the daemon's inventory record, kept
/// as JSON here), and which screen rule sets run here because of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(type = "Record<string, unknown> & { rules: AgentRules }"))]
pub struct AgentsInventory {
    #[serde(flatten)]
    pub inventory: serde_json::Value,
    #[serde(default)]
    pub rules: AgentRules,
}

/// Which agents' screens are read here (`run`) and which aren't (`off`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AgentRules {
    #[serde(default)]
    pub run: Vec<String>,
    #[serde(default)]
    pub off: Vec<String>,
}

/// `GET /api/panes/N/detection` (#145): how the screen of the agent in a
/// pane reads, rule by rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum DetectionAnswer {
    Read(Detection),
    /// No agent's screen is read there.
    NoAgent(NoDetection),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Detection {
    pub agent: String,
    #[serde(default)]
    pub name: String,
    /// What was last reported (after the debounce).
    pub shown: Option<String>,
    /// The rule that matches now, if any.
    pub fired: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub rules: Vec<DetectionRule>,
    /// Its screen isn't read: chant's inventory doesn't list it here. No
    /// rules, then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
    /// When unread: the runtimes chant found configured instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub configured: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DetectionRule {
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub priority: u16,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub text: Vec<String>,
    #[serde(default)]
    pub matched: bool,
}

/// `agent: null`, and the command that runs there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NoDetection {
    pub agent: Option<String>,
    pub command: Option<String>,
}

/// `GET /api/studio` (M35): which studio, whether there's a token, and which
/// apps have a follower link. Never the token or a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StudioStatus {
    pub url: Option<String>,
    #[serde(default)]
    pub logged_in: bool,
    #[serde(default)]
    pub followers: Vec<String>,
}

/// `POST /api/studio` (`arugula studio login`): keep a studio token, once
/// studio takes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StudioLoginRequest {
    pub url: String,
    pub token: String,
}

/// What a studio login answers: the person's apps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StudioLoggedIn {
    pub apps: Vec<StudioApp>,
}

/// One of the person's apps, as studio lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StudioApp {
    #[serde(default)]
    pub name: String,
    pub title: Option<String>,
    /// The box's origin (`https://name.studio.example`).
    #[serde(default)]
    pub url: String,
    pub status: Option<String>,
}

/// `GET /api/studio/apps`: the person's apps, from studio, with the app
/// blocks that show them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StudioApps {
    pub studio: Option<String>,
    pub apps: Vec<StudioAppRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StudioAppRow {
    #[serde(flatten)]
    pub app: StudioApp,
    #[serde(default)]
    pub blocks: Vec<PaneId>,
}

/// `PUT /api/studio/followers/APP`: a hud follower link for the app's box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FollowerLinkRequest {
    pub link: String,
}

/// `GET /api/push/key`: the daemon's public VAPID key, which a browser
/// subscribes with. It is not a credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushKey {
    pub key: String,
}

/// A browser's subscription, as `PushSubscription.toJSON()` gives it
/// (`POST /api/push/subscribe`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscription {
    pub endpoint: String,
    pub keys: SubscriptionKeys,
    /// Whose it is (M29): a principal id; none is the owner's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscriptionKeys {
    pub p256dh: String,
    pub auth: String,
}

/// What `POST /api/push/subscribe` and `/api/push/test` answer: how many
/// browsers are subscribed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PushSubscriptions {
    pub subscriptions: usize,
}

/// Each typed answer against the `json!` literal the daemon built before
/// the type existed (#445): the bytes on the wire don't change. The
/// literals are copied from those handlers.
#[cfg(test)]
mod wire {
    use serde_json::{Value, json};

    use super::*;
    use crate::hosts::*;

    /// `invite::run`'s answer.
    #[test]
    fn an_invite_answers_as_it_did() {
        for (delivery, old_delivery, reason, drive) in [
            (InviteDelivery::Sent, "sent", None, None),
            (
                InviteDelivery::Pending,
                "pending",
                Some("control hasn't answered yet; it goes out once it does"),
                Some(true),
            ),
            (InviteDelivery::Unreachable, "unreachable", Some("they haven't turned on notifications"), Some(false)),
        ] {
            let typed = Invited {
                invite: "a1b2c3d4".into(),
                grant: InviteGrant {
                    session: 1,
                    principal: "tailnet:sam@x".into(),
                    name: "sam@x".into(),
                    role: arugula_core::Role::Editor,
                    granted: true,
                },
                pane: 4,
                delivery,
                reason: reason.map(str::to_owned),
                drive,
            };
            let (id, session, principal, name, granted, pane) = ("a1b2c3d4", 1, "tailnet:sam@x", "sam@x", true, 4);
            let role = arugula_core::Role::Editor;
            let old = json!({
                "invite": id,
                "grant": { "session": session, "principal": principal, "name": name, "role": role, "granted": granted },
                "pane": pane,
                "delivery": old_delivery,
                "reason": reason.map(str::to_owned),
                "drive": drive,
            });
            assert_eq!(serde_json::to_value(&typed).unwrap(), old);
            assert_eq!(delivery.as_str(), old_delivery);
        }
        let req: InviteRequest = serde_json::from_value(json!({ "session": 1, "who": "sam" })).unwrap();
        assert_eq!((req.role, req.history, req.follow), (None, false, false));
        // A follow invite keeps `follow`; an older body has none (#1473).
        let req: InviteRequest = serde_json::from_value(json!({ "session": 1, "who": "sam", "follow": true })).unwrap();
        assert!(req.follow);
        assert_eq!(serde_json::to_value(&req).unwrap()["follow"], json!(true));
    }

    /// `run`, `open_block`, `open_conversation` and `close`.
    #[test]
    fn blocks_answer_as_they_did() {
        assert_eq!(serde_json::to_value(RunResponse { pane: 7 }).unwrap(), json!({ "pane": 7 }));
        let block = 9;
        assert_eq!(serde_json::to_value(OpenResponse { block }).unwrap(), json!({ "block": block }));

        // A conversation opened now, or there already; `error` only when
        // `then` failed (`out["error"] = ...`).
        for (opened, error) in [(true, None), (false, None), (true, Some("it won't start"))] {
            let typed = OpenConversationResponse {
                block,
                opened,
                conversation: "abc-123".into(),
                error: error.map(str::to_owned),
            };
            let mut old = json!({ "block": block, "opened": opened, "conversation": "abc-123" });
            if let Some(e) = error {
                old["error"] = json!(e);
            }
            assert_eq!(serde_json::to_value(&typed).unwrap(), old);
        }

        // Continued: the pane, or none and `folder_gone`.
        let going = ContinueConversationResponse {
            pane: Some(block),
            opened: true,
            conversation: "abc-123".into(),
            cwd: "/home/sam/x".into(),
            folder_gone: false,
        };
        assert_eq!(
            serde_json::to_value(&going).unwrap(),
            json!({ "pane": block, "opened": true, "conversation": "abc-123", "cwd": "/home/sam/x" })
        );
        let gone = ContinueConversationResponse { pane: None, opened: false, folder_gone: true, ..going };
        assert_eq!(
            serde_json::to_value(&gone).unwrap(),
            json!({ "opened": false, "conversation": "abc-123", "cwd": "/home/sam/x", "folder_gone": true })
        );
        let req: ContinueConversationRequest = serde_json::from_value(json!({ "id": "abc" })).unwrap();
        assert!(!req.home && !req.move_here && req.session.is_none() && req.from_pane.is_none());

        // `close` answered `json!({})`.
        assert_eq!(serde_json::to_value(Empty {}).unwrap(), json!({}));
        let open: OpenRequest = serde_json::from_value(json!({ "type": "browser" })).unwrap();
        assert!(open.config.is_null() && !open.vm && !open.local);
        let conv: OpenConversationRequest = serde_json::from_value(json!({ "id": "abc" })).unwrap();
        assert_eq!((conv.then, conv.split), (None, None));
    }

    /// `notify_get` and `notify_set` answered the pref as it was.
    #[test]
    fn notify_answers_as_it_did() {
        // `NotifyPref { all: true, ..Default::default() }`: the owner's.
        let owner = NotifyPref { all: true, ..Default::default() };
        assert_eq!(serde_json::to_value(&owner).unwrap(), json!({ "all": true, "sessions": [] }));
        let some = NotifyPref { all: false, sessions: [3, 1].into() };
        assert_eq!(serde_json::to_value(&some).unwrap(), json!({ "all": false, "sessions": [1, 3] }));
        let req: NotifyRequest = serde_json::from_value(json!({ "on": true })).unwrap();
        assert_eq!((req.session, req.on), (None, true));
    }

    /// `team-pins` answered `json!({ "pins": ..., "checked": ... })`.
    #[test]
    fn team_pins_answer_as_they_did() {
        let pins: std::collections::BTreeMap<String, String> = [("t1".to_owned(), "dev.root".to_owned())].into();
        let checked = vec!["t1".to_owned(), "t2".to_owned()];
        let typed = TeamPins { pins: pins.clone(), checked: checked.clone() };
        assert_eq!(serde_json::to_value(&typed).unwrap(), json!({ "pins": pins, "checked": checked }));
        let none = TeamPins::default();
        assert_eq!(serde_json::to_value(&none).unwrap(), json!({ "pins": {}, "checked": [] }));
        let req: TeamPinsRequest = serde_json::from_value(json!({})).unwrap();
        assert!(req.pins.is_empty() && req.drop.is_empty());
        // What an act answers: `error` only when a pane refused.
        let act = ActResponse {
            results: vec![
                ActResult { pane: 1, ok: true, error: None },
                ActResult { pane: 2, ok: false, error: Some("no".into()) },
            ],
        };
        assert_eq!(
            serde_json::to_value(&act).unwrap(),
            json!({ "results": [{ "pane": 1, "ok": true }, { "pane": 2, "ok": false, "error": "no" }] })
        );
    }

    /// `GET /api/host`: `None`s are left out, as its derive always did.
    #[test]
    fn host_answers_as_it_did() {
        let bare = HostInfo {
            name: "box".into(),
            version: "1.2.3".into(),
            protocol: None,
            tailnet_url: None,
            tailnet_seen: false,
            control: None,
            team: None,
            features: None,
        };
        assert_eq!(serde_json::to_value(&bare).unwrap(), json!({ "name": "box", "version": "1.2.3" }));
        let full = HostInfo {
            protocol: Some(2),
            tailnet_url: Some("https://box.ts.net".into()),
            tailnet_seen: true,
            control: Some("https://control".into()),
            team: Some("acme".into()),
            features: Some(HostFeatures { labs: true, blocks: true, ..Default::default() }),
            ..bare
        };
        assert_eq!(
            serde_json::to_value(&full).unwrap(),
            json!({
                "name": "box", "version": "1.2.3", "protocol": 2, "tailnet_url": "https://box.ts.net",
                "tailnet_seen": true, "control": "https://control", "team": "acme",
                // `dev` came with flags (#665); `flags` is left out when unsaid;
                // `block_channels` came with blocks through control (#150),
                // `block_grants` with the hub's grants for them (#1001);
                // `calls` went with huddles, `fountain` with daemon-side Managoat,
                // `threads` with the daemon's chat (M125).
                "features": { "labs": true, "dev": false, "blocks": true, "vms": false, "studio": false,
                              "block_channels": false, "block_grants": false },
            })
        );
    }

    /// What each typed value serializes to, against the literal the daemon
    /// built before (#446).
    fn same<T: Serialize>(typed: &T, old: Value) {
        assert_eq!(serde_json::to_value(typed).unwrap(), old);
    }

    fn driver(name: &str) -> crate::Driver {
        crate::Driver { who: format!("tailnet:{name}"), name: name.into() }
    }

    /// `ask`: `by` is `null` when nobody is named, as `json!` wrote it.
    #[test]
    fn ask_answers_as_it_did() {
        let content = json!({ "Which?": "A" });
        let output = json!({ "hookSpecificOutput": { "decision": "x" } });
        let by = Some(driver("sam"));
        same(
            &AskAnswer::Accept { content: content.clone(), output: output.clone(), by: by.clone() },
            json!({ "action": "accept", "content": content, "output": output, "by": by }),
        );
        same(
            &AskAnswer::Accept { content: content.clone(), output: output.clone(), by: None },
            json!({ "action": "accept", "content": content, "output": output, "by": null }),
        );
        same(
            &AskAnswer::Decline { output: output.clone(), by: by.clone() },
            json!({ "action": "decline", "output": output, "by": by }),
        );
        same(
            &AskAnswer::Decline { output: output.clone(), by: None },
            json!({ "action": "decline", "output": output, "by": null }),
        );
        same(&AskAnswer::Terminal, json!({ "action": "terminal" }));
        same(&AskAnswer::Withdrawn, json!({ "action": "withdrawn" }));
        // The CLI reads them back.
        let back: AskAnswer = serde_json::from_value(json!({ "action": "terminal" })).unwrap();
        assert_eq!(back, AskAnswer::Terminal);
    }

    /// `ask`'s body: a recorded one, and an old client's with only the
    /// questions.
    #[test]
    fn ask_requests_parse_as_they_did() {
        let recorded = json!({
            "questions": [{ "question": "Which?", "options": [{ "label": "A" }] }],
            "id": "toolu_1", "source": "hud", "agent": "hud",
        });
        let req: AskRequest = serde_json::from_value(recorded.clone()).unwrap();
        assert_eq!(req.questions, recorded["questions"]);
        assert_eq!(
            (req.id.as_deref(), req.source.as_deref(), req.agent.as_deref()),
            (Some("toolu_1"), Some("hud"), Some("hud"))
        );
        let old: AskRequest = serde_json::from_value(json!({ "questions": [] })).unwrap();
        assert_eq!((old.id, old.source, old.agent), (None, None, None));
        // Without questions it never parsed.
        assert!(serde_json::from_value::<AskRequest>(json!({ "id": "x" })).is_err());
        // Nor withdraw's: its `id` is optional.
        let w: WithdrawRequest = serde_json::from_value(json!({})).unwrap();
        assert_eq!(w.id, None);
        let w: WithdrawRequest = serde_json::from_value(json!({ "id": "q1" })).unwrap();
        assert_eq!(w.id.as_deref(), Some("q1"));
        // The CLI sends `{"id": null}` for none; that parsed too.
        let w: WithdrawRequest = serde_json::from_value(json!({ "id": null })).unwrap();
        assert_eq!(w.id, None);
    }

    /// `permit`: the answers, and what its body read (the daemon read
    /// `hook["tool_name"].as_str()` and the like, from any JSON).
    #[test]
    fn permit_answers_and_requests_as_they_did() {
        let allow = json!({ "hookSpecificOutput": { "decision": { "behavior": "allow" } } });
        same(&PermitAnswer::Allow { output: allow.clone() }, json!({ "action": "allow", "output": allow }));
        let deny = json!({ "hookSpecificOutput": { "decision": { "behavior": "deny", "message": "no" } } });
        same(&PermitAnswer::Deny { output: deny.clone() }, json!({ "action": "deny", "output": deny }));
        same(&PermitAnswer::Withdrawn, json!({ "action": "withdrawn" }));

        let recorded = json!({
            "session_id": "abc", "transcript_path": "/t.jsonl", "cwd": "/w", "hook_event_name": "PermissionRequest",
            "tool_name": "Bash", "tool_input": { "command": "ls" },
            "permission_suggestions": [{ "type": "addRules" }],
        });
        let req: PermitRequest = serde_json::from_value(recorded).unwrap();
        assert_eq!(req.tool_name.as_deref(), Some("Bash"));
        assert_eq!(req.tool_input, json!({ "command": "ls" }));
        assert_eq!((req.session_id.as_deref(), req.agent_id.as_deref()), (Some("abc"), None));
        assert_eq!(req.permission_suggestions, Some(json!([{ "type": "addRules" }])));
        // Each field was optional but `tool_name`, which the daemon refused
        // with a 400 of its own; a field of another type read as absent.
        let bare: PermitRequest = serde_json::from_value(json!({})).unwrap();
        assert_eq!(bare, PermitRequest::default());
        assert_eq!(bare.tool_input, Value::Null);
        let odd: PermitRequest = serde_json::from_value(
            json!({ "tool_name": 3, "session_id": null, "agent_id": ["x"], "permission_suggestions": null }),
        )
        .unwrap();
        assert_eq!(odd, PermitRequest::default());
    }

    /// `inbox`, `followup`, `hook` and the answer to a card on a block.
    #[test]
    fn inbox_followup_and_answers_as_they_did() {
        let by = driver("sam");
        same(
            &InboxAnswer::FollowUp { text: "go on".into(), by: by.clone(), id: None },
            json!({ "action": "follow_up", "text": "go on", "by": by }),
        );
        same(&InboxAnswer::Replaced, json!({ "action": "replaced" }));
        same(&FollowedUp { delivered: true, held: false }, json!({ "delivered": true }));
        same(&FollowedUp { delivered: false, held: false }, json!({ "delivered": false }));
        same(&FollowedUp { delivered: false, held: true }, json!({ "delivered": false, "held": true }));
        let req: FollowUpRequest = serde_json::from_value(json!({ "text": "hi" })).unwrap();
        assert_eq!(req.text, "hi");
        assert!(serde_json::from_value::<FollowUpRequest>(json!({})).is_err());
        same(&Answered { answered: "q1".into() }, json!({ "answered": "q1" }));
        // `send`, `keys`, `mouse`, `attention`, `hook`, `ask/withdraw`.
        same(&Empty {}, json!({}));
    }

    /// `secrets`, `diff` and `detection`.
    #[test]
    fn pane_reads_answer_as_they_did() {
        same(&Vec::<SecretFinding>::new(), json!([]));
        same(
            &vec![SecretFinding { pane: 4, kinds: vec!["a GitHub token".into(), "a password".into()] }],
            json!([{ "pane": 4, "kinds": ["a GitHub token", "a password"] }]),
        );
        let info = crate::DiffInfo {
            id: "d1".into(),
            file: "/w/a.rs".into(),
            added: 2,
            removed: 1,
            text: "@@".into(),
            new: false,
            at_ms: 5,
            ide: "arugula".into(),
            nvim: None,
        };
        same(
            &PaneDiff { diff: info.clone(), old: "a".into(), new: "b".into() },
            json!({ "diff": info, "old": "a", "new": "b" }),
        );
        let rule = |matched| DetectionRule {
            rule: "claude.idle".into(),
            state: "idle".into(),
            priority: 10,
            region: "bottom".into(),
            text: vec!["> ".into()],
            matched,
        };
        let old_rule = |matched| json!({ "rule": "claude.idle", "state": "idle", "priority": 10, "region": "bottom", "text": ["> "], "matched": matched });
        let read = Detection {
            agent: "claude".into(),
            name: "Claude Code".into(),
            shown: Some("idle".into()),
            fired: None,
            title: "t".into(),
            rules: vec![rule(true), rule(false)],
            unread: false,
            configured: None,
        };
        same(
            &DetectionAnswer::Read(read.clone()),
            json!({ "agent": "claude", "name": "Claude Code", "shown": "idle", "fired": null, "title": "t",
                    "rules": [old_rule(true), old_rule(false)] }),
        );
        // Not read here: `unread`, and what chant found configured.
        let unread = Detection {
            shown: None,
            fired: Some("r".into()),
            rules: vec![],
            unread: true,
            configured: Some(vec!["codex".into()]),
            ..read
        };
        same(
            &DetectionAnswer::Read(unread),
            json!({ "agent": "claude", "name": "Claude Code", "shown": null, "fired": "r", "title": "t",
                    "rules": [], "unread": true, "configured": ["codex"] }),
        );
        same(
            &DetectionAnswer::NoAgent(NoDetection { agent: None, command: Some("vim".into()) }),
            json!({ "agent": null, "command": "vim" }),
        );
        same(
            &DetectionAnswer::NoAgent(NoDetection { agent: None, command: None }),
            json!({ "agent": null, "command": null }),
        );
        // Both read back as what they were.
        for a in [
            DetectionAnswer::NoAgent(NoDetection { agent: None, command: Some("vim".into()) }),
            DetectionAnswer::Read(Detection {
                agent: "claude".into(),
                name: "n".into(),
                shown: None,
                fired: None,
                title: String::new(),
                rules: vec![],
                unread: true,
                configured: Some(vec![]),
            }),
        ] {
            let back: DetectionAnswer = serde_json::from_value(serde_json::to_value(&a).unwrap()).unwrap();
            assert_eq!(back, a);
        }
    }

    /// `conversations` (a record kept as the daemon's JSON, and the block
    /// that has it open) and `describe`.
    #[test]
    fn conversations_and_blocks_answer_as_they_did() {
        let c = json!({ "id": "abc", "cwd": "/w", "title": "t", "live": null });
        // The old code set `block` on the conversation's own object.
        let with = |block: Option<PaneId>| {
            let mut v = c.clone();
            v["block"] = json!(block);
            v
        };
        let rows = vec![
            ConversationRow { conversation: c.clone(), block: Some(3) },
            ConversationRow { conversation: c.clone(), block: None },
        ];
        same(
            &ConversationList { conversations: rows, total: 7, folded: false, hidden: vec![] },
            json!({ "conversations": [with(Some(3)), with(None)], "total": 7, "folded": false }),
        );
        same(
            &ConversationList { conversations: vec![], total: 0, folded: false, hidden: vec![] },
            json!({ "conversations": [], "total": 0, "folded": false }),
        );
        same(
            &ConversationList { conversations: vec![], total: 0, folded: true, hidden: vec!["/src/a".into()] },
            json!({ "conversations": [], "total": 0, "folded": true, "hidden": ["/src/a"] }),
        );
        let back: ConversationRow = serde_json::from_value(with(Some(3))).unwrap();
        assert_eq!((back.block, &back.conversation), (Some(3), &c));

        let info: PaneSummary = serde_json::from_value(json!({
            "session": 1, "session_name": "s", "tab": 2, "tab_name": null,
            "id": 5, "epoch": 1, "cwd": null, "command": null, "running": true, "policy": { "kind": "shell" },
        }))
        .unwrap();
        let state = json!({ "cwd": "/w", "busy": false, "end": 10, "exited": null, "current": null, "last": null });
        same(&Described { info: info.clone(), state: state.clone() }, json!({ "info": info, "state": state }));
    }

    /// `ide`, `rules`, `shell-env`, `agents` and `adapters`.
    #[test]
    fn ide_rules_and_hosts_answer_as_they_did() {
        same(
            &IdeInfo { on: false, name: None, port: None, lock_dir: None, diffs: None, others: None },
            json!({ "on": false }),
        );
        let others = vec![
            IdeOther { name: "VS Code".into(), port: 5000, pid: Some(9), folders: vec!["/w".into()], alive: true },
            IdeOther { name: "nvim".into(), port: 5001, pid: None, folders: vec![], alive: false },
        ];
        same(
            &IdeInfo {
                on: true,
                name: Some("arugula".into()),
                port: Some(4000),
                lock_dir: Some("/home/u/.claude/ide".into()),
                diffs: Some("arugula".into()),
                others: Some(others.clone()),
            },
            json!({
                "on": true, "name": "arugula", "port": 4000, "lock_dir": "/home/u/.claude/ide", "diffs": "arugula",
                "others": [
                    { "name": "VS Code", "port": 5000, "pid": 9, "folders": ["/w"], "alive": true },
                    { "name": "nvim", "port": 5001, "pid": null, "folders": [], "alive": false },
                ],
            }),
        );
        same(&IdeDiffs { diffs: "nvim".into() }, json!({ "diffs": "nvim" }));
        let set: IdeDiffsRequest = serde_json::from_value(json!({ "diffs": "nvim" })).unwrap();
        assert_eq!(set.diffs, "nvim");
        let m: IdeMentionRequest =
            serde_json::from_value(json!({ "pane": 2, "file": "a.rs", "start": 3, "end": 5 })).unwrap();
        assert_eq!((m.pane, m.file.as_str(), m.start, m.end), (2, "a.rs", 3, 5));
        assert!(serde_json::from_value::<IdeMentionRequest>(json!({ "pane": 2, "file": "a.rs", "start": 3 })).is_err());
        same(&IdeMentioned { sent: 2 }, json!({ "sent": 2 }));

        // A rule is its record (what is `None` is left out), then its index
        // and how it reads.
        let rule = |prefix: Option<&str>, cwd: Option<&str>, sprite: Option<&str>, from: Option<&str>| StandingRule {
            tool: "Bash".into(),
            prefix: prefix.map(Into::into),
            cwd: cwd.map(Into::into),
            sprite: sprite.map(Into::into),
            at_ms: 12,
            from: from.map(Into::into),
            index: 1,
            text: "Bash (any)".into(),
        };
        same(
            &Rules {
                rules: vec![rule(None, None, None, None), rule(Some("git"), Some("/w"), Some("sp"), Some("req"))],
            },
            json!({ "rules": [
                { "tool": "Bash", "at_ms": 12, "index": 1, "text": "Bash (any)" },
                { "tool": "Bash", "prefix": "git", "cwd": "/w", "sprite": "sp", "at_ms": 12, "from": "req",
                  "index": 1, "text": "Bash (any)" },
            ] }),
        );
        same(&Rules { rules: vec![] }, json!({ "rules": [] }));

        same(
            &ShellEnv {
                shell: "/bin/zsh".into(),
                ok: true,
                error: None,
                ms: 40,
                path: Some("/bin".into()),
                vars: vec!["A".into(), "B".into()],
            },
            json!({ "shell": "/bin/zsh", "ok": true, "error": null, "ms": 40, "path": "/bin", "vars": ["A", "B"] }),
        );
        same(
            &ShellEnv {
                shell: "sh".into(),
                ok: false,
                error: Some("timed out".into()),
                ms: 0,
                path: None,
                vars: vec![],
            },
            json!({ "shell": "sh", "ok": false, "error": "timed out", "ms": 0, "path": null, "vars": [] }),
        );

        // The snapshot is the daemon's own; `rules` goes beside it.
        let snapshot = json!({ "state": "read", "chant": "chant", "sites": [], "notes": [] });
        let mut old = snapshot.clone();
        old["rules"] = json!({ "run": ["claude"], "off": ["codex"] });
        same(
            &AgentsInventory {
                inventory: snapshot,
                rules: AgentRules { run: vec!["claude".into()], off: vec!["codex".into()] },
            },
            old,
        );
        let list = vec![json!({ "kind": "claude", "state": "ready" })];
        same(&Adapters { adapters: list.clone() }, json!({ "adapters": list }));
    }

    /// `studio`, `studio/apps` and the follower link.
    #[test]
    fn studio_answers_as_it_did() {
        same(
            &StudioStatus {
                url: Some("https://s.example".into()),
                logged_in: true,
                followers: vec!["pinboard".into()],
            },
            json!({ "url": "https://s.example", "logged_in": true, "followers": ["pinboard"] }),
        );
        same(
            &StudioStatus { url: None, logged_in: false, followers: vec![] },
            json!({ "url": null, "logged_in": false, "followers": [] }),
        );
        let login: StudioLoginRequest = serde_json::from_value(json!({ "url": "u", "token": "t" })).unwrap();
        assert_eq!((login.url.as_str(), login.token.as_str()), ("u", "t"));
        assert!(serde_json::from_value::<StudioLoginRequest>(json!({ "url": "u" })).is_err());
        let a = StudioApp {
            name: "pinboard".into(),
            title: Some("Pinboard".into()),
            url: "https://p.example".into(),
            status: None,
        };
        let old_a = json!({ "name": "pinboard", "title": "Pinboard", "url": "https://p.example", "status": null });
        let bare = StudioApp { name: "b".into(), title: None, url: "u".into(), status: Some("running".into()) };
        let old_bare = json!({ "name": "b", "title": null, "url": "u", "status": "running" });
        same(&StudioLoggedIn { apps: vec![a.clone(), bare.clone()] }, json!({ "apps": [old_a, old_bare] }));
        same(&StudioLoggedIn { apps: vec![] }, json!({ "apps": [] }));
        // Each app, as the old code made it: its record and its `blocks`.
        let row = |mut v: Value, blocks: Vec<PaneId>| {
            v["blocks"] = json!(blocks);
            v
        };
        same(
            &StudioApps {
                studio: Some("https://studio.example".into()),
                apps: vec![StudioAppRow { app: a, blocks: vec![3, 4] }, StudioAppRow { app: bare, blocks: vec![] }],
            },
            json!({ "studio": "https://studio.example", "apps": [row(old_a, vec![3, 4]), row(old_bare, vec![])] }),
        );
        same(&StudioApps { studio: None, apps: vec![] }, json!({ "studio": null, "apps": [] }));
        let link: FollowerLinkRequest = serde_json::from_value(json!({ "link": "https://p.example/join" })).unwrap();
        assert_eq!(link.link, "https://p.example/join");
    }

    /// `push/subscribe` and `push/test`.
    #[test]
    fn push_answers_as_it_did() {
        same(&PushSubscriptions { subscriptions: 0 }, json!({ "subscriptions": 0 }));
        same(&PushSubscriptions { subscriptions: 3 }, json!({ "subscriptions": 3 }));
    }

    /// `machines/N/reset` and `panes/N/share-machine` answer `{}`.
    #[test]
    fn machine_routes_answer_empty() {
        same(&Empty {}, json!({}));
        let back: Empty = serde_json::from_value(json!({})).unwrap();
        assert_eq!(back, Empty {});
    }

    /// A Doc's layout (Arugula #827): `doc` when it's missing, and a name
    /// from a newer peer reads as `doc` rather than failing the row.
    #[test]
    fn a_doc_layout_defaults_and_forgives() {
        let row = |extra: serde_json::Value| -> DocRow {
            let mut v = json!({ "id": "a", "title": "T", "made": 1, "updated": 2, "by": "me" });
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            serde_json::from_value(v).unwrap()
        };
        assert_eq!(row(json!({})).layout, DocLayout::Doc);
        assert_eq!(row(json!({ "layout": "tabs" })).layout, DocLayout::Tabs);
        assert_eq!(row(json!({ "layout": "prototype" })).layout, DocLayout::Prototype);
        assert_eq!(row(json!({ "layout": "gallery" })).layout, DocLayout::Doc);
        assert_eq!(serde_json::to_value(DocLayout::Prototype).unwrap(), json!("prototype"));
    }
}

#[cfg(test)]
mod work_tests {
    use super::*;
    use serde_json::json;

    /// An agent's typed issue and project are its `config.work`; another
    /// block's stay for its session.
    #[test]
    fn an_agents_typed_work_is_its_config() {
        let typed = |kind| OpenRequest {
            kind,
            config: json!({ "agent": "claude", "work": { "issue": "#1", "take": true } }),
            project: Some("prj_1".into()),
            issue: Some("#2".into()),
            ..Default::default()
        };
        let mut agent = typed(crate::BlockType::Agent);
        agent.work_into_config();
        assert_eq!(agent.config["work"], json!({ "issue": "#2", "project": "prj_1", "take": true }));
        assert_eq!((agent.project, agent.issue), (None, None));
        let mut browser = typed(crate::BlockType::Browser);
        browser.work_into_config();
        assert_eq!(browser.config["work"]["issue"], "#1");
        assert_eq!(browser.issue.as_deref(), Some("#2"));
    }
}

/// Sign in with Claude on a cloud workspace (Arugula #2203): the claude.ai
/// link its box's `claude setup-token` printed, for the person to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ClaudeLoginLink {
    pub url: String,
}

/// The code claude.ai showed after the sign-in, for the box's login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ClaudeLoginCode {
    pub code: String,
}

/// The Claude plan's token the login printed, for the page to set as the
/// project's Anthropic key. Its `Debug` never says it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ClaudeLoginToken {
    pub token: String,
}

impl std::fmt::Debug for ClaudeLoginToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudeLoginToken").field("token", &"…").finish()
    }
}
