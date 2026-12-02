//! A person's **Approve** on their agent's card (Arugula #1417): the chief
//! of staff on this machine asked them (MCP's `ask_approval`, a card in
//! their staff room through control), they approved it, and control asks
//! this machine `agents.approved` ([`AskApproved`]) to do it, as its owner.
//! The agent never does it itself, and nothing said in chat gets here.
//!
//! - **`start`:** one agent block on the issue, as `start_agent {issue,
//!   worktree}` makes one: Claude Code with the person's own settings, in a
//!   worktree of the repo the asking agent works in, on a branch named for
//!   the issue (Arugula #1776: not in a repo, as a chief of staff in its
//!   home folder isn't, a worktree of this machine's clone of the project's
//!   linked repo; with no clone, `ask_approval` refuses the card), in a tab
//!   of its own, attached to the issue's row. A row another agent holds refuses it, and so does
//!   an asking agent that's gone (moved or closed). Only on this
//!   machine: a start on another of the person's machines is a ladder
//!   start's, with control's start ticket (aru-143, #1415).
//!   `agent: codex` (Arugula #1586) opens Codex there instead, in mode
//!   `auto` (Codex's own `agent`) with no allow list: that is Claude's.
//!   `agent: <name>` (Arugula #1598) opens the ACP agent of that name in
//!   this machine's Settings, in mode `auto`, with the command it has
//!   *now*: removed since the card was asked, the card fails.
//! - **`task`** (Arugula #1586): a prompt-only job, one agent block (Claude
//!   or Codex) with no issue, in a worktree of its own of the asking
//!   agent's repo (branch `task/<card>`; no repo: its directory), so it
//!   never edits the asker's checkout, in mode `auto`, in a tab of its own
//!   (`task-<card>`). `close` removes the worktree if nothing is in it. It's
//!   told its board or Doc, then the card's prompt, then to post its
//!   result where its asker sees it.
//! - **`close`:** each agent block named, as its `close` does (a worktree
//!   is removed only if nothing would be lost). One that's gone is said
//!   so; a pane that isn't an agent block is refused.
//! - **`run_board`** (Arugula #1416): the board's lead, here. Control wrote
//!   the board's grant on Approve and sends this to the grant's lead
//!   machine, whichever asked; the lead starts as a ladder start does
//!   (`ladder.rs`: a start ticket under the grant, then the board's lead),
//!   in a worktree of this machine's clone of the project's repo (the
//!   board's own first, Arugula #1458), in mode `auto` with [`LEAD_ALLOW`]
//!   and the person's own settings. A machine with no clone of any refuses
//!   it, saying so; a project that links no repo starts it in home.
//!
//! - **`agents.checkouts`** (Arugula #1458): before the person approves a
//!   "Run this board" card, control asks each machine it offers which of
//!   the project's repos it has a clone of, and the card says where none is.
//!
//! Remote input off here refuses an approved card, as it refuses a ladder
//! start: they type into terminals on this machine through control.

use std::sync::Arc;

use arugula_control_wire::forge::{AskApproved, CheckoutsAsk, OpAnswer};
use arugula_proto::{BlockType, PaneId, api::OpenRequest};
use serde_json::json;
use tracing::{info, warn};

use crate::{board_attach::NotKept, mux::Api, server::App};

/// `agents.approved`: `approved` with what it did, or `failed` with why
/// not, in a line for the card.
pub async fn approved(app: &Arc<App>, a: &AskApproved) -> OpAnswer {
    if !arugula_proto::sharing::remote_input(app.control.state_dir()) {
        let why = "remote input is off on this machine, so nothing starts or stops here through Arugula cloud";
        return OpAnswer::Failed { error: why.into() };
    }
    let done = match a.action.as_str() {
        "start" => start(app, a).await,
        "task" => task(app, a).await,
        "close" => close(app, &a.blocks).await.map(|said| (said, None)),
        "run_board" => run_board(app, a).await,
        other => Err(format!("this machine doesn't do {other:?}: start, task, close or run_board")),
    };
    match done {
        Ok((said, block)) => {
            info!(ask = a.ask, action = a.action, block, "an approved card done");
            OpAnswer::Approved { said, block }
        }
        Err(error) => OpAnswer::Failed { error },
    }
}

/// `agents.checkouts` (Arugula #1458): the first of the project's repos
/// this machine has a clone of, as a "Run this board" card shows it before
/// the person approves; found as the lead's start finds it.
pub async fn checkouts(app: &Arc<App>, c: &CheckoutsAsk) -> OpAnswer {
    let repos: Vec<String> = c.repos.iter().map(|r| r.trim().to_owned()).filter(|r| !r.is_empty()).collect();
    OpAnswer::Checkout { repo: crate::ladder::clone_among(app, &repos).await.map(|(repo, _)| repo) }
}

/// The tab an approved start opens in: its issue's.
pub fn session_of(number: u64) -> String {
    format!("issue-{number}")
}

/// The branch an approved start works on: `feat/N-` and up to six words of
/// the issue's title, as `start_agent`'s worktree names one.
pub fn branch_of(number: u64, title: &str) -> String {
    let words: Vec<String> = title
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

/// What a start's agent is told: the card's prompt, else to work on the
/// issue.
pub fn prompt_of(number: u64, title: &str, prompt: Option<&str>) -> String {
    match prompt.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => p.to_owned(),
        None => format!(
            "Work on #{number}, {title}. Read it with forge_read {{kind: issue, item: \"#{number}\"}}, and say what you did in its thread when you're done."
        ),
    }
}

async fn start(app: &Arc<App>, a: &AskApproved) -> Result<(String, Option<PaneId>), String> {
    let issue = a.issue.as_ref().ok_or("a start names its issue")?;
    let agent = agent_of(a, app.hosts.name(), &crate::acp_agents::load(app.control.state_dir()))?;
    ready(app, &agent).await?;
    let item = format!("#{}", issue.number);
    let session = session_of(issue.number);
    let home = Some(a.project.clone());
    if let Some(held) = crate::board_attach::held(app, home.clone(), &item, Some(session.clone())).await {
        return Err(format!("{held}; no agent was started"));
    }
    // Where the asking agent works: its repo, when it's in one; else this
    // machine's clone of the project's (Arugula #1776: a chief of staff in
    // its home folder). Gone (it was moved to another session, Arugula
    // #1340, or closed), there's no telling where: the card fails, and the
    // agent that leads now asks again.
    let asked = asker_dir(app, a).await?;
    let dir = start_repo(app, &a.project, &a.session, asked.as_deref()).await?;
    let runner = crate::worktree::local(app).await?;
    let branch = branch_of(issue.number, &issue.title);
    let worktree = match crate::worktree::make(&runner, &dir, &branch, "", "", true).await {
        Ok(made) => Some(crate::worktree::Owned { repo: made.repo, path: made.path, branch, base: made.base }),
        Err(e) => return Err(format!("no worktree for it in {dir}: {e}")),
    };
    let cwd = worktree.as_ref().map_or(dir, |w| w.path.clone());
    let mut config = json!({
        "agent": agent.name(),
        // Arugula #1440: told first that it leads the issue's thread.
        "prompt": crate::mcp::registry::issue_agent_prompt(&item, None, &prompt_of(issue.number, &issue.title, a.prompt.as_deref())),
        "cwd": cwd,
        "title": format!("#{} {}", issue.number, issue.title),
        "work": { "issue": item, "project": a.project },
        // The person isn't at its terminal: mode `auto` (Codex's `agent`).
        "permission_mode": "auto",
    });
    agent.settle(&mut config);
    if let Some(w) = &worktree {
        config["worktree"] = json!(w);
    }
    // A tab of the issue's that is in the card's project already stays; one
    // elsewhere (the owner's default, say) is moved after the open.
    let placed = app.mux.api(Api::Sessions).await.is_some_and(|all| {
        all.iter().any(|s| s.name == session && s.project.as_ref().is_some_and(|p| p.id == a.project))
    });
    let req = OpenRequest {
        kind: BlockType::Agent,
        config,
        session: Some(session.clone()),
        local: true,
        ..Default::default()
    };
    let block = match app.mux.api(|r| Api::Open(req, None, r)).await {
        Some(Ok(b)) => b,
        failed => {
            if let Some(w) = &worktree {
                crate::worktree::settle(&runner, w).await;
            }
            return Err(match failed {
                Some(Err(why)) => why,
                _ => "the daemon is stopping".into(),
            });
        }
    };
    if !placed {
        put_in_project(app, &session, &a.project).await;
    }
    // The asking session started it (Arugula #1678): its agent's posts in
    // the issue's thread are told to it.
    let starter = Some(a.session.clone()).filter(|s| !s.is_empty());
    let on = match crate::board_attach::keep(app, home, &item, block, false, Some(session), starter).await {
        Ok(boards) if boards.is_empty() => "on no board's row".to_owned(),
        Ok(boards) => {
            let titles: Vec<&str> = boards.iter().map(|b| b.title.as_str()).collect();
            format!("on its row on {}", titles.join(", "))
        }
        Err(NotKept::Claimed(why)) => {
            // Taken meanwhile: this agent isn't started after all.
            let _ = app.mux.api(|r| Api::Close(block, r)).await;
            if let Some(w) = &worktree {
                crate::worktree::settle(&runner, w).await;
            }
            return Err(format!("{why}; no agent was started"));
        }
        Err(NotKept::Why(why)) => format!("on no row ({why})"),
    };
    let at = worktree.as_ref().map(|w| format!(" in {} ({})", w.path, w.branch)).unwrap_or_default();
    let who = if agent == Agent::Claude { String::new() } else { format!(" ({})", agent.name()) };
    let said = format!("started agent block %{block} on #{}{who} on {}{at}, {on}", issue.number, app.hosts.name());
    Ok((said, Some(block)))
}

/// The agent a card names (Arugula #1586): Claude Code, Codex, or (Arugula
/// #1598) an ACP agent set up in this machine's Settings, by name.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Agent {
    Claude,
    Codex,
    /// Its name, and the command it has now.
    Acp {
        name: String,
        command: String,
    },
}

impl Agent {
    fn name(&self) -> &str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Acp { name, .. } => name,
        }
    }

    /// Claude: the person's own settings and the lead's tools, as a board's
    /// lead starts (Arugula #1543). Codex: neither, but its own mode `auto`.
    /// An ACP agent: its command, the mode `auto` it was given, and no
    /// allow list, which is Claude's.
    fn settle(&self, config: &mut serde_json::Value) {
        match self {
            Agent::Claude => {
                // As the person: their own Claude Code settings, as their own
                // start would have.
                config["user_settings"] = json!(true);
                config["allow"] = json!(LEAD_ALLOW.iter().map(|t| json!({ "tool": t })).collect::<Vec<_>>());
            }
            Agent::Codex => {}
            Agent::Acp { command, .. } => {
                config["agent"] = json!("acp");
                config["command"] = json!(command);
            }
        }
    }
}

/// `agent` as control sent it: none or `claude`, `codex`, or the name of an
/// ACP agent in `named`, as it is now. Anything else is refused, as
/// `ask_approval` does; a name that was removed since the card was asked
/// fails the card.
fn agent_of(a: &AskApproved, machine: &str, named: &[arugula_proto::api::AcpAgent]) -> Result<Agent, String> {
    match a.agent.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        None | Some("claude") => Ok(Agent::Claude),
        Some("codex") => Ok(Agent::Codex),
        Some(name) => match named.iter().find(|n| n.name == name) {
            Some(n) => Ok(Agent::Acp { name: n.name.clone(), command: n.command.clone() }),
            None if !crate::acp_agents::looks_like_command(name) && crate::acp_agents::name_problem(name).is_none() => {
                Err(format!("{name} isn't set up on {machine} any more"))
            }
            None => Err(format!(
                "this machine starts claude, codex or an ACP agent from its Settings from a card, not {name:?}"
            )),
        },
    }
}

/// Codex's adapter must be here to start it: else the card fails saying so,
/// where the block would only show it.
async fn ready(app: &Arc<App>, agent: &Agent) -> Result<(), String> {
    if *agent != Agent::Codex {
        return Ok(());
    }
    let off = || format!("Codex isn't set up on {}: install its adapter in Settings, then ask again", app.hosts.name());
    let Some(adapter) = crate::agent::adapters::of(crate::agent::defs::Kind::Codex) else { return Err(off()) };
    let (home, env) = crate::api::agent_env(app).await.map_err(|e| e.1)?;
    let status = crate::task::spawn_blocking(move || crate::agent::adapters::status(adapter, &home, &env))
        .await
        .map_err(|_| "the daemon is stopping".to_owned())?;
    match status.ok() {
        true => Ok(()),
        false => Err(format!("Codex isn't set up on {}: {}", app.hosts.name(), status.why())),
    }
}

/// The first words of `prompt`, for a task's title.
fn task_title(prompt: &str) -> String {
    let words: Vec<&str> = prompt.split_whitespace().take(6).collect();
    format!("Task · {}", words.join(" "))
}

/// The tab an approved task opens in: its card's.
pub fn task_session_of(ask: &str) -> String {
    format!("task-{ask}")
}

/// What a task's agent is told: where it is for, the card's prompt, and
/// where to say its result.
pub fn task_prompt_of(prompt: &str, board: Option<&str>, doc: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(b) = board {
        out.push_str(&format!("This task is for board {b}.\n"));
    }
    if let Some(d) = doc {
        out.push_str(&format!("This task is for Doc {d}: read it with doc read.\n"));
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(prompt);
    out.push_str("\n\n");
    out.push_str(&match board {
        Some(b) => format!("When you're done, post your result in board {b}'s thread with post_thread, room {b}."),
        None => "When you're done, post your result in the staff room with post_thread, where your asker will see it."
            .to_owned(),
    });
    out
}

/// `task` (Arugula #1586): a prompt-only job with no issue.
async fn task(app: &Arc<App>, a: &AskApproved) -> Result<(String, Option<PaneId>), String> {
    let clean = |v: &Option<String>| v.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned);
    let prompt = clean(&a.prompt).ok_or("a task names its prompt")?;
    let agent = agent_of(a, app.hosts.name(), &crate::acp_agents::load(app.control.state_dir()))?;
    let (board, doc) = (clean(&a.board), clean(&a.doc));
    ready(app, &agent).await?;
    // In a worktree of the asker's repo, as a start's: in mode `auto` it may
    // write, and the asker's own checkout is never a task's to edit. A
    // directory that isn't a repo is the task's own; none at all, the
    // project's clone here, as a start's. Gone, there's no telling where, as
    // for a start.
    let dir = match asker_dir(app, a).await? {
        Some(dir) => dir,
        None => start_repo(app, &a.project, &a.session, None).await?,
    };
    let session = task_session_of(&a.ask);
    let runner = crate::worktree::local(app).await?;
    let branch = format!("task/{}", a.ask);
    let worktree = match crate::worktree::make(&runner, &dir, &branch, "", "", true).await {
        Ok(made) => Some(crate::worktree::Owned { repo: made.repo, path: made.path, branch, base: made.base }),
        Err(e) if is_repo(&dir).await => return Err(format!("no worktree for it in {dir}: {e}")),
        Err(_) => None,
    };
    let cwd = worktree.as_ref().map_or(dir, |w| w.path.clone());
    let mut config = json!({
        "agent": agent.name(),
        "prompt": task_prompt_of(&prompt, board.as_deref(), doc.as_deref()),
        "cwd": cwd,
        "title": task_title(&prompt),
        "work": { "project": a.project },
        "permission_mode": "auto",
    });
    agent.settle(&mut config);
    if let Some(w) = &worktree {
        config["worktree"] = json!(w);
    }
    let req = OpenRequest {
        kind: BlockType::Agent,
        config,
        session: Some(session.clone()),
        local: true,
        ..Default::default()
    };
    let block = match app.mux.api(|r| Api::Open(req, None, r)).await {
        Some(Ok(b)) => b,
        failed => {
            if let Some(w) = &worktree {
                crate::worktree::settle(&runner, w).await;
            }
            return Err(match failed {
                Some(Err(why)) => why,
                _ => "the daemon is stopping".into(),
            });
        }
    };
    put_in_project(app, &session, &a.project).await;
    let at = worktree.as_ref().map(|w| format!(" ({})", w.branch)).unwrap_or_default();
    let said = format!("started a {} task, agent block %{block}, on {} in {cwd}{at}", agent.name(), app.hosts.name());
    Ok((said, Some(block)))
}

/// Arugula #1518: the tab a start opened is in the card's project, as set by
/// hand, not where its clone or its owner's default would put it. A failure
/// is logged: the agent is started either way.
pub(crate) async fn put_in_project(app: &Arc<App>, session: &str, project: &str) {
    let Some(id) =
        app.mux.api(Api::Sessions).await.and_then(|all| all.iter().find(|s| s.name == session).map(|s| s.id))
    else {
        warn!(session, project, "the start's tab isn't there to put in its project");
        return;
    };
    let known = crate::mcp::issues::project_now(&app.control, project).await;
    let known = known.unwrap_or_else(|| arugula_core::ProjectRef {
        id: project.to_owned(),
        name: project.to_owned(),
        team: None,
    });
    match app.mux.api(|r| Api::SetSessionProject(id, known.clone(), r)).await {
        Some(Ok(())) => {
            app.mux.api(|r| Api::ProjectKnown(known, r)).await;
        }
        Some(Err(why)) => warn!(session, project, "the start's tab isn't in its project: {why}"),
        None => warn!(session, project, "the daemon is stopping"),
    }
}

/// What a board's lead is told when its card gave no prompt.
pub fn lead_prompt_of(board: &str) -> String {
    format!(
        "You lead the board {board}: your person approved a card to run it. Read it with board_read {{board: \"{board}\"}}, then run it: start issue agents on its ready rows within its grant, and say what you're doing in the board's thread."
    )
}

/// The tools a board's lead uses without asking. It starts in mode `auto`
/// with these and the person's own settings, as the board-lead recipe starts
/// its issue agents (Arugula #1440): in the default mode every command it
/// runs is a card for its person. A chief of staff starts with them too
/// (Arugula #1490). Mode `auto` already lets Arugula's own MCP tools through.
pub const LEAD_ALLOW: &[&str] = &["Bash", "Read", "Edit", "Write", "Glob", "Grep", "WebFetch"];

/// `run_board`: the board's lead here, as a ladder start under the grant
/// control just wrote.
async fn run_board(app: &Arc<App>, a: &AskApproved) -> Result<(String, Option<PaneId>), String> {
    let board = a.board.as_deref().map(str::trim).filter(|b| !b.is_empty()).ok_or("a run_board names its board")?;
    // Arugula #1458: in this machine's clone of the project's repo, the
    // board's own first. A project with no repo: its home.
    let repos = repos_of(a);
    let repo = match crate::ladder::clone_among(app, &repos).await {
        Some((repo, _)) => Some(repo),
        None if repos.is_empty() => None,
        None => return Err(no_clone(app.hosts.name(), &repos)),
    };
    let prompt = match a.prompt.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => p.to_owned(),
        None => lead_prompt_of(board),
    };
    let ask = crate::ladder::Ask {
        board: board.to_owned(),
        rung: Some(arugula_control_wire::ladder::Rung::Lead),
        repo,
        prompt,
        title: a.board_title.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(|t| format!("Lead · {t}")),
        by_session: Some(a.session.clone()).filter(|s| !s.is_empty()),
        permission_mode: Some("auto".into()),
        allow: LEAD_ALLOW.iter().map(|&t| t.to_owned()).collect(),
        user_settings: true,
        ..Default::default()
    };
    let started = crate::ladder::start(app, ask).await?;
    let said = format!(
        "started the board's lead %{} ({}) on {} in {}: {}",
        started.block, started.session, started.machine, started.cwd, started.said
    );
    Ok((said, Some(started.block)))
}

/// A `run_board`'s repos, in order: its `repos`, then its `repo` (an older
/// control's), each once.
fn repos_of(a: &AskApproved) -> Vec<String> {
    let mut repos: Vec<String> = vec![];
    for r in a.repos.iter().chain(&a.repo).map(|r| r.trim()).filter(|r| !r.is_empty()) {
        if !repos.iter().any(|x| x.eq_ignore_ascii_case(r)) {
            repos.push(r.to_owned());
        }
    }
    repos
}

/// Why a board's lead didn't start on `machine`: it has no clone of the
/// project's repos.
fn no_clone(machine: &str, repos: &[String]) -> String {
    let which = repos_named(repos);
    format!(
        "{machine} has no clone of {which}, so the board's lead didn't start: clone it there, or run the board with its lead on a machine that has one"
    )
}

/// `repos`, as a refusal names them: the first, and how many others.
fn repos_named(repos: &[String]) -> String {
    match repos {
        [one] => one.clone(),
        [first, rest @ ..] => format!("{first} (or the project's {} other repos)", rest.len()),
        [] => "the project's repo".into(),
    }
}

/// Where a start on one of `project`'s issues makes its worktree (Arugula
/// #1776): `dir`, the asking agent's, when it's in a git repo; else this
/// machine's clone of one of the project's linked repos, found as a board's
/// lead finds one ([`crate::ladder::clone_among`]). A chief of staff works
/// in its home folder, in no one repo. With neither, why not, naming
/// `asker`: `ask_approval` refuses the card with it before it's asked.
pub async fn start_repo(app: &App, project: &str, asker: &str, dir: Option<&str>) -> Result<String, String> {
    if let Some(dir) = dir
        && is_repo(dir).await
    {
        return Ok(dir.to_owned());
    }
    let repos = linked_repos(app, project).await?;
    if let Some((_, clone)) = crate::ladder::clone_among(app, &repos).await {
        return Ok(clone);
    }
    let at = dir.map_or_else(|| "no directory".to_owned(), |d| format!("{d}, which isn't a git repo"));
    let machine = app.hosts.name();
    Err(match repos.as_slice() {
        [] => format!(
            "{asker} works in {at}, and the project links no repo to make the issue's worktree in: link one with link_repo and clone it on {machine}, or ask from an agent in a clone"
        ),
        _ => format!(
            "{asker} works in {at}, and {machine} has no clone of {}: clone it there, or ask from an agent in a clone",
            repos_named(&repos)
        ),
    })
}

/// The GitHub repos (`owner/name`) linked to `project` now, from control,
/// as `list linked_repos` reads them; one unlinked and waiting to be purged
/// isn't.
async fn linked_repos(app: &App, project: &str) -> Result<Vec<String>, String> {
    let id = project.strip_prefix("prj_").filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric()));
    if id.is_none() {
        return Err(format!("{project:?} isn't a project's id, so its repos aren't known"));
    }
    let path = format!("/api/projects/{project}/repos");
    let v = app
        .control
        .cloud_now(reqwest::Method::GET, &path, None)
        .await
        .map_err(|e| format!("the project's linked repos aren't known ({e}), so there's no telling which clone"))?;
    let repos = v["repos"].as_array().into_iter().flatten();
    Ok(repos
        .filter(|r| r["purge_after"].is_null())
        .filter_map(|r| r["full_name"].as_str().map(str::to_owned))
        .collect())
}

/// An agent block's directory: its agent's (in its state), else its
/// config's. An agent block's pane says no cwd.
pub async fn block_dir(app: &App, pane: PaneId) -> Option<String> {
    let b = app.mux.api(|r| Api::Block(pane, r)).await.flatten()?;
    let (state, config) = (b.state(), b.config());
    state["cwd"].as_str().or(config["cwd"].as_str()).filter(|d| !d.is_empty()).map(str::to_owned)
}

/// The asking agent's directory: its pane's, whenever that is still an
/// agent block here, whatever it's named now (a name drifts: a retitled tab,
/// a machine renamed; a pane's id doesn't, Arugula #1742, #1776); else, its
/// pane gone, a block's of that name, one whose agent still runs first (a
/// chief of staff replaced by one of the same name, the old block left in
/// its tab); gone when there's neither. A directory that isn't a repo is
/// still its directory; a block that reports none (Arugula #1776) has none.
async fn asker_dir(app: &App, a: &AskApproved) -> Result<Option<String>, String> {
    let gone = || {
        format!(
            "{} isn't running on {} now (moved or closed), so there's no telling where: ask your chief of staff again",
            a.session,
            app.hosts.name()
        )
    };
    let panes = app.mux.api(Api::Panes).await.unwrap_or_default();
    let agents: Vec<PaneId> = panes
        .into_iter()
        .filter(|p| p.info.kind == BlockType::Agent && p.info.host.is_none())
        .map(|p| p.info.id)
        .collect();
    let mut found = None;
    if agents.contains(&a.pane) {
        found = app.mux.api(|r| Api::Block(a.pane, r)).await.flatten().map(|b| (a.pane, b));
    }
    if found.is_none() {
        let mut named = vec![];
        for id in agents {
            if crate::agent_mentions::session_name(app, id).await.as_deref() != Some(a.session.as_str()) {
                continue;
            }
            if let Some(b) = app.mux.api(|r| Api::Block(id, r)).await.flatten() {
                named.push((id, b));
            }
        }
        let runs = |(_, b): &&(PaneId, Arc<dyn crate::block::Block>)| {
            !matches!(b.state()["status"].as_str(), Some("exited" | "stopped"))
        };
        found = named.iter().find(runs).or(named.first()).cloned();
    }
    let Some((id, _)) = found else { return Err(gone()) };
    Ok(block_dir(app, id).await)
}

async fn is_repo(dir: &str) -> bool {
    tokio::process::Command::new("git")
        .args(["-C", dir, "rev-parse", "--git-dir"])
        .output()
        .await
        .is_ok_and(|o| o.status.success())
}

/// Close each of `blocks`, an agent block here, as its `close` does.
async fn close(app: &Arc<App>, blocks: &[PaneId]) -> Result<String, String> {
    if blocks.is_empty() {
        return Err("a close names its agent blocks".into());
    }
    let panes = app.mux.api(Api::Panes).await.unwrap_or_default();
    let (mut live, mut gone) = (vec![], vec![]);
    for &id in blocks {
        match panes.iter().find(|p| p.info.id == id) {
            None => gone.push(format!("%{id}")),
            Some(p) if p.info.kind != BlockType::Agent || p.info.host.is_some() => {
                return Err(format!("%{id} isn't an agent block on this machine: nothing was closed"));
            }
            Some(_) => live.push(id),
        }
    }
    let mut closed = vec![];
    for id in live {
        let owned: Option<crate::worktree::Owned> = match app.mux.api(|r| Api::Block(id, r)).await.flatten() {
            Some(b) => b.config().get("worktree").cloned().and_then(|w| serde_json::from_value(w).ok()),
            None => None,
        };
        let opened = app.mux.api(|r| Api::Opened(id, r)).await.unwrap_or_default().len();
        if app.mux.api(|r| Api::Close(id, r)).await != Some(true) {
            gone.push(format!("%{id}"));
            continue;
        }
        if let Some(w) = owned
            && let Ok(runner) = crate::worktree::local(app).await
        {
            crate::worktree::settle(&runner, &w).await;
        }
        closed.push(match opened {
            0 => format!("%{id}"),
            1 => format!("%{id} and the 1 block it opened"),
            n => format!("%{id} and the {n} blocks it opened"),
        });
    }
    Ok(match (closed.is_empty(), gone.is_empty()) {
        (false, true) => format!("closed {} on {}", closed.join(", "), app.hosts.name()),
        (false, false) => {
            format!("closed {} on {} ({} had closed)", closed.join(", "), app.hosts.name(), gone.join(", "))
        }
        (true, _) => format!("{} had closed already", gone.join(", ")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_approved_start_names_its_branch_tab_and_prompt() {
        assert_eq!(branch_of(12, "Fix the login: it's slow!"), "feat/12-fix-the-login-it-s-slow");
        assert_eq!(branch_of(7, "—"), "feat/7");
        assert_eq!(session_of(12), "issue-12");
        assert!(prompt_of(12, "Fix it", None).starts_with("Work on #12, Fix it. Read it with forge_read"));
        assert_eq!(prompt_of(12, "Fix it", Some("  only the tests ")), "only the tests");
        assert!(prompt_of(12, "Fix it", Some(" ")).starts_with("Work on #12"));
        assert!(lead_prompt_of("brd_1").contains("board_read {board: \"brd_1\"}"));
    }

    #[test]
    fn a_task_is_titled_tabbed_and_told_where_to_say_its_result() {
        assert_eq!(
            task_title("  Read the Doc and say what a second model would change in it "),
            "Task · Read the Doc and say what"
        );
        assert_eq!(task_session_of("prp_7"), "task-prp_7");
        let p = task_prompt_of("Read it.", None, Some("pdc_1"));
        assert!(p.starts_with("This task is for Doc pdc_1: read it with doc read.\n\nRead it."), "{p}");
        assert!(p.contains("post_thread") && p.contains("staff room"), "{p}");
        let p = task_prompt_of("Review.", Some("brd_1"), None);
        assert!(p.starts_with("This task is for board brd_1.\n\nReview."), "{p}");
        assert!(p.ends_with("post your result in board brd_1's thread with post_thread, room brd_1."), "{p}");
        assert_eq!(task_prompt_of("Just this.", None, None).split("\n\n").next(), Some("Just this."));
    }

    #[test]
    fn a_card_names_claude_or_codex_and_nothing_else() {
        let on = |agent: Option<&str>| {
            agent_of(&AskApproved { agent: agent.map(Into::into), ..Default::default() }, "dust", &[])
        };
        assert_eq!(on(None), Ok(Agent::Claude));
        assert_eq!(on(Some(" ")), Ok(Agent::Claude));
        assert_eq!(on(Some("claude")), Ok(Agent::Claude));
        assert_eq!(on(Some("codex")), Ok(Agent::Codex));
        assert!(on(Some("acp")).unwrap_err().contains("isn't set up on dust any more"));
        assert!(on(Some("gemini --acp")).unwrap_err().contains("not \"gemini --acp\""));
        let mut c = json!({ "agent": "codex" });
        Agent::Codex.settle(&mut c);
        assert_eq!(c, json!({ "agent": "codex" }), "no Claude's settings or allow list on Codex");
        Agent::Claude.settle(&mut c);
        assert_eq!(c["user_settings"], true);
        assert_eq!(c["allow"][0], json!({ "tool": "Bash" }));
    }

    #[test]
    fn an_acp_agent_is_looked_up_again_when_its_card_is_approved() {
        use arugula_proto::api::AcpAgent;
        let a = AskApproved { agent: Some("gemini".into()), ..Default::default() };
        let set_up = [AcpAgent { name: "gemini".into(), command: "gemini --acp".into() }];
        let got = agent_of(&a, "dust", &set_up).unwrap();
        assert_eq!(got, Agent::Acp { name: "gemini".into(), command: "gemini --acp".into() });
        assert_eq!(got.name(), "gemini");
        // Changed since the card was asked: what runs is its command now.
        let changed = [AcpAgent { name: "gemini".into(), command: "gemini --acp --new".into() }];
        assert_eq!(
            agent_of(&a, "dust", &changed).unwrap(),
            Agent::Acp { name: "gemini".into(), command: "gemini --acp --new".into() }
        );
        // Removed since: the card fails, saying so.
        assert_eq!(agent_of(&a, "dust", &[]).unwrap_err(), "gemini isn't set up on dust any more");
        // Its block: ACP, with that command, mode auto's own, and no allow list.
        let mut c = json!({ "agent": "gemini", "permission_mode": "auto" });
        got.settle(&mut c);
        assert_eq!(c, json!({ "agent": "acp", "command": "gemini --acp", "permission_mode": "auto" }));
    }

    #[test]
    fn a_run_board_tries_its_repos_in_order_and_says_when_none_is_here() {
        let a = AskApproved {
            repos: vec!["acme/widgets".into(), " acme/site ".into(), "ACME/Widgets".into()],
            repo: Some("acme/old".into()),
            ..Default::default()
        };
        assert_eq!(repos_of(&a), ["acme/widgets", "acme/site", "acme/old"]);
        let old = AskApproved { repo: Some("acme/widgets".into()), ..Default::default() };
        assert_eq!(repos_of(&old), ["acme/widgets"]);
        assert!(repos_of(&AskApproved::default()).is_empty());
        let one = no_clone("geek", &["acme/widgets".into()]);
        assert!(one.starts_with("geek has no clone of acme/widgets, so the board's lead didn't start"), "{one}");
        let three = no_clone("geek", &repos_of(&a));
        assert!(three.starts_with("geek has no clone of acme/widgets (or the project's 2 other repos)"), "{three}");
    }
}
