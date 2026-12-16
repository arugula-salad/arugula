//! `ask_approval` for an agent on a machine (Arugula #1417): the chief of
//! staff, an agent block on one of its person's machines, asks them to
//! approve what only they may do: start an agent on one of the project's
//! issues, or close blocks or terminal panes, here. It's the hosted session's card
//! (Arugula #1278): control posts it in their staff room (`via`
//! `ask:prp_…`), under Needs you and on their phone, checked as this
//! agent's posts there are (`threads.post`). **Approve** sends this machine
//! `agents.approved` (`arugulad_base::approvals`), which does it as them.
//! The card names the agent's conversation, and its answer is told to it
//! as a follow-up, with no watch (Arugula #1465); `ask.answered` tells
//! anyone else watching.
//!
//! A card can be replaced (`supersedes`) and withdrawn (`withdraw`), and a propose says where to answer it (Arugula #1513): chat
//! approves nothing, so the agent points its person at the card's link.
//!
//! A `task` (Arugula #1586) is the card for a prompt-only job with no issue,
//! and `start` and `task` may name the agent: `claude`, `codex` or an ACP
//! agent set up in this machine's Settings, by name (Arugula #1598), never a
//! command line.
//!
//! The agent does nothing itself. A start on another of the person's
//! machines is a ladder start's (aru-143, #1415), under a board's grant;
//! **Run this board** (`run_board`, Arugula #1416) is the card that gives
//! one: Approve writes it and starts the board's lead on its machine.
//!
//! `dismiss_asks` (Arugula #1745) is the chief of staff's card for its
//! person's stale board asks (`board_read` with `asks: true` lists them): Approve
//! takes each back as them, with its why as the note, never as an answer.

use arugula_control_wire::{
    boards::{ASK_NOTE_MAX, IssueRef},
    sessions::{
        DismissAsk, MachineCancel, MachinePropose, MachineProposed, PROPOSAL_CLOSE_MAX, PROPOSAL_DISMISS_MAX,
        PROPOSAL_PROMPT_MAX, PROPOSAL_WHY_MAX, Proposal, ProposalCancelled, ProposalSession, RUN_BOARD_CAP_MAX,
        RUN_BOARD_LAPSE_DAYS_MAX, RUN_BOARD_MACHINES_MAX, RUN_BOARD_NEW, agent_proposal_cancel, agent_proposals,
    },
};
use arugula_proto::{
    BlockType, PaneId,
    api::{AcpAgent, PaneSummary},
};
use arugulad_base::calls::cards::Card;
use reqwest::Method;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use crate::{
    control::CloudRefused,
    mcp::tools::{Call, Out, PaneArg, done},
    mux::Api,
};

pub(crate) const TOOL: &str = "ask_approval";

pub(crate) const DESCRIPTION: &str = "Ask your person to approve something only they may do: start an agent on a project issue or Plane item here, in auto mode (action start: issue #N or IDENT-N, prompt, agent claude (default), codex, or an ACP agent's name from this machine's Settings), run a prompt-only task here with no issue, in a worktree of its own (action task: prompt, agent claude or codex, optional board or doc it is for; research, a second model's take; no other agents), close any blocks or terminal panes here, one running claude too (action close: blocks, by pane), or lead a board (action run_board, the Lead this board card: one approval makes a session the board's lead and gives it the grant to start issue agents, in auto mode, whether or not the board has a lead: board, session that leads (me: you; another running session's name; new: a new session, taking over the old lead's schedules for it; default: the board's lead stays, else a new one), machine for its lead (default this one), machines its issue agents may also use, cap at once (default 3), lapse_days (default: until the board closes), prompt and repo (owner/name) for a new lead), or dismiss your person's Needs you items that no longer matter (action dismiss_asks: asks, each {ask: ask_… or a card's prp_…, why}, at most 30; board_read with asks: true lists them; Approve takes each back as them, with its why, never as their answer). Say why. It puts a card with Approve and Deny in their staff room, under Needs you and on their phone; Approve does it as them, and Deny drops it. You never do it yourself, and nothing said in chat approves it. Call it from your agent block. Returns the card's id (prp_…) and the link to answer it: when they say approve in chat, give them the link. A newer card for the same ask: supersedes the old one's id, so two never stand. action withdraw (ask: the id) takes a card back that is no longer wanted; Their answer wakes you here with what they chose, no watch needed: end your turn or go on with other work.";

/// What a control from before `dismiss_asks` means for the agent.
const NO_DISMISS: &str = "Arugula cloud can't dismiss asks on a card yet: it needs a newer control";

/// What a control from before the cards means for the agent.
const NOT_YET: &str =
    "Arugula cloud doesn't take a machine's approval cards yet: tell your person where to do it themselves";

#[derive(Deserialize, JsonSchema)]
pub struct AskApprovalArgs {
    /// start (an agent on an issue, on this machine), task (a prompt-only
    /// job here, no issue), close (blocks or terminal panes
    /// on this machine), run_board ("Lead this board": a board's lead, and
    /// a grant for its issue agents) or withdraw (one of your open cards, by
    /// `ask`).
    pub action: String,
    /// start, close, run_board: an open card of yours (prp_…) this one
    /// replaces: it's withdrawn, so two cards for one ask can't both run.
    #[serde(default)]
    pub supersedes: Option<String>,
    /// withdraw: the card (prp_…).
    #[serde(default)]
    pub ask: Option<String>,
    /// start: the issue, as #N or N, in the project; or a Plane item of
    /// the project, as IDENT-N (ALL-2212, any case) or its fi_… id; or a
    /// native issue's iss_… id.
    #[serde(default)]
    pub issue: Option<String>,
    /// start, task, run_board: what the new agent (or the lead) is told, at
    /// most 4000 characters. Without it: to work on the issue (run the
    /// board). task needs it.
    #[serde(default)]
    pub prompt: Option<String>,
    /// start, task: `claude` (the default), `codex`, or the name of an ACP
    /// agent set up in this machine's Settings. Never a command line.
    #[serde(default)]
    pub agent: Option<String>,
    /// task: a Doc it is for (pdc_…, or a local Doc's id).
    #[serde(default)]
    pub doc: Option<String>,
    /// run_board: the board (brd_…). task: a board it is for (brd_…).
    #[serde(default)]
    pub board: Option<String>,
    /// run_board: the machine its lead runs on, by name or id. Default:
    /// this one for session me or new; the board's lead's for the lead
    /// (session left out, or its name); else this one.
    #[serde(default)]
    pub machine: Option<String>,
    /// run_board: who leads: `me` (you), another session running on its
    /// machine (its name), or `new` (a new session: a restart, which takes
    /// the old lead's schedules on that machine). Default: the board's lead
    /// stays, with the grant; a board with none gets a new one.
    #[serde(default)]
    pub session: Option<String>,
    /// run_board: other machines its issue agents may use, by name or id
    /// (the lead's machine always may), at most 10.
    #[serde(default)]
    pub machines: Vec<String>,
    /// run_board: how many issue agents at once, 1 to 20. Default 3.
    #[serde(default)]
    pub cap: Option<u32>,
    /// run_board: the grant lapses after this many days. Default: when
    /// the board closes.
    #[serde(default)]
    pub lapse_days: Option<u32>,
    /// run_board: the repo a new lead works in, owner/name: one of the
    /// project's linked repos. Default: the one the board's rows are in,
    /// else the project's only one. Give it when the board has no rows in
    /// a repo yet and the project links several: the card is refused
    /// without it.
    #[serde(default)]
    pub repo: Option<String>,
    /// close: the blocks or terminal panes to close, by pane (7 or "%7"),
    /// at most 10.
    #[serde(default)]
    pub blocks: Vec<PaneArg>,
    /// dismiss_asks: your person's Needs you items to dismiss (board_read with
    /// asks: true lists them: board asks, ask_…, and agents' cards and to-dos,
    /// prp_…), 1 to 30, each with why it's no longer wanted, on one line
    /// (answered in chat, decided in the issue): kept with it.
    #[serde(default)]
    pub asks: Vec<DismissAskArg>,
    /// start, close, run_board: why, in a line or two (at most 500
    /// characters): the card shows it.
    #[serde(default)]
    pub why: String,
    /// The project (prj_…). Default: the current project, whose staff room
    /// the card goes in.
    #[serde(default)]
    pub project: Option<String>,
}

/// One ask a `dismiss_asks` card dismisses.
#[derive(Deserialize, JsonSchema)]
pub struct DismissAskArg {
    /// The ask (ask_…) or card (prp_…).
    pub ask: String,
    /// Why this one is no longer wanted, at most 280 characters.
    #[serde(default)]
    pub why: Option<String>,
}

/// `agent` as a card says it: `claude` or `codex`, the name of one of this
/// machine's ACP agents in `known` (Arugula #1598), or none for Claude. A
/// command line never goes on a card.
fn agent_of(a: &AskApprovalArgs, known: &[AcpAgent], machine: &str) -> Result<Option<String>, String> {
    let Some(agent) = a.agent.as_deref().map(str::trim).filter(|v| !v.is_empty()) else { return Ok(None) };
    match agent.to_ascii_lowercase().as_str() {
        v @ ("claude" | "codex") => Ok(Some(v.to_owned())),
        _ => arugulad_base::acp_agents::card_name(agent, known, machine).map(Some),
    }
}

/// A run_board's `session` (Arugula #1829): `me` is the asker's own name,
/// `new` a new session, anything else a running session's name.
fn lead_session(asked: Option<&str>, me: &str) -> Result<Option<String>, String> {
    match asked.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.eq_ignore_ascii_case("me") => Ok(Some(me.to_owned())),
        Some(s) if s.eq_ignore_ascii_case(RUN_BOARD_NEW) => Ok(Some(RUN_BOARD_NEW.to_owned())),
        Some(s) if s.chars().count() > 200 => Err("session: a session's name, me or new".into()),
        Some(s) => Ok(Some(s.to_owned())),
    }
}

/// The actions a card proposes; withdraw takes one back.
const ACTIONS: [&str; 5] = ["start", "task", "close", "run_board", "dismiss_asks"];

/// An action ask_approval doesn't have: run_board named plainly, as
/// `lead_board` is only a board_write kind.
fn no_action(action: &str) -> String {
    format!(
        "ask_approval has no action {action:?}: its actions are start, task, close, run_board, dismiss_asks and \
         withdraw. To have a session lead a board, it's run_board (the Lead this board card)"
    )
}

/// A start's issue (Arugula #1857): a native one's number (`#N` or `N`),
/// or, with number 0, an item control finds: a Plane item's `IDENT-N` in
/// capitals, its `fi_…`, or a native issue's `iss_…`. A control from
/// before `item` reads only the 0, finds no #0 and refuses the card.
fn start_issue(issue: &str) -> Result<(u64, Option<String>), String> {
    let i = issue.trim();
    if let Ok(n) = i.trim_start_matches('#').parse() {
        return Ok((n, None));
    }
    let id = |pre: &str| {
        i.strip_prefix(pre).is_some_and(|r| !r.is_empty())
            && !i.contains(char::is_whitespace)
            && i.chars().count() <= 100
    };
    if id("fi_") || id("iss_") {
        return Ok((0, Some(i.to_owned())));
    }
    match IssueRef::parse(i) {
        Some(IssueRef::Plane { key, number }) => Ok((0, Some(format!("{key}-{number}")))),
        Some(IssueRef::Repo { .. }) => {
            Err(format!("{i}: a card starts on a native issue or a Plane item, not a GitHub issue"))
        }
        _ => Err(format!(
            "an issue is #N, a Plane item's IDENT-N (such as ALL-2212), or an iss_… or fi_… id, not {issue:?}"
        )),
    }
}

/// What it proposes, checked here as control checks it again. `me` is the
/// asking session's name.
fn proposal(
    a: &AskApprovalArgs,
    blocks: Vec<PaneId>,
    known: &[AcpAgent],
    machine: &str,
    me: &str,
) -> Result<Proposal, String> {
    // The action first (Arugula #1864), before why or the fields that go
    // with it: `lead_board` was once told only "say why".
    let action = a.action.trim();
    if !ACTIONS.contains(&action) {
        return Err(no_action(action));
    }
    let why = a.why.trim().to_owned();
    if why.is_empty() {
        return Err("say why: the card shows it".into());
    }
    if why.chars().count() > PROPOSAL_WHY_MAX {
        return Err(format!("why: at most {PROPOSAL_WHY_MAX} characters"));
    }
    if a.ask.is_some() {
        return Err("ask goes with withdraw".into());
    }
    let run_fields = a.machine.is_some()
        || !a.machines.is_empty()
        || a.cap.is_some()
        || a.lapse_days.is_some()
        || a.session.is_some()
        || a.repo.is_some();
    if run_fields && action != "run_board" {
        return Err("session, machine, machines, cap, lapse_days and repo go with run_board".into());
    }
    if a.board.is_some() && !matches!(action, "run_board" | "task") {
        return Err("board goes with run_board or task".into());
    }
    if a.doc.is_some() && action != "task" {
        return Err("doc goes with task".into());
    }
    if a.agent.is_some() && !matches!(action, "start" | "task") {
        return Err("agent goes with start or task".into());
    }
    if !a.asks.is_empty() && action != "dismiss_asks" {
        return Err("asks go with dismiss_asks".into());
    }
    let prompt = a.prompt.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_owned);
    if prompt.as_ref().is_some_and(|p| p.chars().count() > PROPOSAL_PROMPT_MAX) {
        return Err(format!("prompt: at most {PROPOSAL_PROMPT_MAX} characters"));
    }
    match action {
        "start" => {
            if !blocks.is_empty() {
                return Err("blocks go with close".into());
            }
            let issue = a.issue.as_deref().ok_or("start needs issue: #N or IDENT-N")?;
            let (number, item) = start_issue(issue)?;
            Ok(Proposal::Start { number, item, prompt, repo: None, agent: agent_of(a, known, machine)?, why })
        }
        "task" => {
            if !blocks.is_empty() || a.issue.is_some() {
                return Err("blocks and issue don't go with task".into());
            }
            let prompt = prompt.ok_or("task needs prompt: what the agent is told")?;
            let id = |v: &Option<String>, what: &str, pre: &str| match v.as_deref().map(str::trim) {
                None | Some("") => Ok(None),
                Some(i) if i.starts_with(pre) && !i.contains(char::is_whitespace) && i.chars().count() <= 100 => {
                    Ok(Some(i.to_owned()))
                }
                Some(i) => Err(format!("{what} is its {pre}… id, not {i:?}")),
            };
            let board = id(&a.board, "board", "brd_")?;
            let doc = match a.doc.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
                Some(d) if d.contains(char::is_whitespace) || d.chars().count() > 100 => {
                    return Err(format!("doc is a Doc's id, not {d:?}"));
                }
                d => d.map(str::to_owned),
            };
            Ok(Proposal::Task { prompt, agent: agent_of(a, known, machine)?, board, doc, why })
        }
        "close" => {
            if a.issue.is_some() || a.prompt.is_some() {
                return Err("issue and prompt go with start".into());
            }
            match blocks.len() {
                0 => Err("close needs blocks: the blocks or panes to close, by pane".into()),
                n if n > PROPOSAL_CLOSE_MAX => Err(format!("at most {PROPOSAL_CLOSE_MAX} blocks on one card")),
                _ => Ok(Proposal::Close { sessions: vec![], blocks, why }),
            }
        }
        "run_board" => {
            if !blocks.is_empty() || a.issue.is_some() {
                return Err("issue and blocks don't go with run_board".into());
            }
            let board = a.board.as_deref().map(str::trim).filter(|b| !b.is_empty());
            let board = board.ok_or("run_board needs board: its brd_… id")?.to_owned();
            let machine = a.machine.as_deref().map(str::trim).filter(|m| !m.is_empty()).map(str::to_owned);
            let mut machines: Vec<String> = vec![];
            for m in a.machines.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
                if !machines.iter().any(|n| n == m) {
                    machines.push(m.to_owned());
                }
            }
            if machines.len() > RUN_BOARD_MACHINES_MAX {
                return Err(format!("machines: at most {RUN_BOARD_MACHINES_MAX}"));
            }
            if a.cap.is_some_and(|c| c == 0 || c > RUN_BOARD_CAP_MAX) {
                return Err(format!("cap: 1 to {RUN_BOARD_CAP_MAX} issue agents at once"));
            }
            if a.lapse_days.is_some_and(|d| d == 0 || d > RUN_BOARD_LAPSE_DAYS_MAX) {
                return Err(format!("lapse_days: 1 to {RUN_BOARD_LAPSE_DAYS_MAX}, or none for when the board closes"));
            }
            let session = lead_session(a.session.as_deref(), me)?;
            if prompt.is_some() && session.as_deref().is_some_and(|s| s != RUN_BOARD_NEW) {
                return Err("prompt goes with a new lead (session new): a running session is told it leads".into());
            }
            // Arugula #2274: control checks it's one of the project's.
            let repo = match a.repo.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
                Some(r) => {
                    crate::repos::owner_name(r)?;
                    Some(r.to_owned())
                }
                None => None,
            };
            Ok(Proposal::RunBoard {
                board,
                machine,
                session,
                machines,
                cap: a.cap,
                lapse_days: a.lapse_days,
                prompt,
                repo,
                why,
            })
        }
        "dismiss_asks" => {
            if !blocks.is_empty() || a.issue.is_some() || prompt.is_some() {
                return Err("blocks, issue and prompt don't go with dismiss_asks".into());
            }
            Ok(Proposal::DismissAsks { asks: dismissed(&a.asks)?, why })
        }
        a => Err(no_action(a)),
    }
}

/// A `dismiss_asks` card's asks, checked as control checks them again:
/// ask_… or prp_… ids, each once, and each why one line of at most [`ASK_NOTE_MAX`].
fn dismissed(asks: &[DismissAskArg]) -> Result<Vec<DismissAsk>, String> {
    if asks.is_empty() {
        return Err(
            "dismiss_asks needs asks: the asks to dismiss, by id (board_read with asks: true lists them)".into()
        );
    }
    let mut out: Vec<DismissAsk> = vec![];
    for a in asks {
        let id = a.ask.trim();
        let kind_ok = id.starts_with("ask_") || id.starts_with("prp_");
        if !kind_ok || id.contains(char::is_whitespace) || id.chars().count() > 100 {
            return Err(format!("an ask is its ask_… id, or a card's prp_…, not {id:?}"));
        }
        if out.iter().any(|d| d.ask == id) {
            continue;
        }
        let why = a.why.as_deref().map(str::trim).filter(|w| !w.is_empty());
        if why.is_some_and(|w| w.contains('\n') || w.chars().count() > ASK_NOTE_MAX) {
            return Err(format!("{id}'s why: one line, at most {ASK_NOTE_MAX} characters"));
        }
        out.push(DismissAsk { ask: id.to_owned(), why: why.map(str::to_owned) });
    }
    if out.len() > PROPOSAL_DISMISS_MAX {
        return Err(format!("at most {PROPOSAL_DISMISS_MAX} asks on one card"));
    }
    Ok(out)
}

/// Each of `blocks` as the card shows it, once it's checked to be a block
/// or terminal pane here (Arugula #1853: a terminal running `claude` too)
/// that isn't the caller's own.
async fn cards_of(c: &Call<'_>, me: PaneId, blocks: &[PaneId]) -> Result<Vec<ProposalSession>, String> {
    let panes = c.app().mux.api(Api::Panes).await.unwrap_or_default();
    let mut out = vec![];
    for &id in blocks {
        if id == me {
            return Err(format!("%{id} is your own block: your person closes it themselves"));
        }
        let p = panes.iter().find(|p| p.info.id == id).ok_or_else(|| format!("no block %{id} on this machine"))?;
        if p.info.host.is_some() {
            return Err(format!("%{id} runs on another machine, not this one"));
        }
        out.push(ProposalSession {
            id: format!("%{id}"),
            title: card_title(c, p).await,
            state: card_state(c, p).await,
        });
    }
    Ok(out)
}

/// What a close card calls a pane: an agent block's session name; another
/// block's or a terminal's title, else what runs in it, with its kind.
async fn card_title(c: &Call<'_>, p: &PaneSummary) -> String {
    let id = p.info.id;
    if p.info.kind == BlockType::Agent
        && let Some(name) = arugulad_base::agent_mentions::session_name(c.app(), id).await
    {
        return name;
    }
    let named = [p.info.title.as_deref(), p.info.command.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|t| !t.is_empty())
        .map(|t| one_line(t, 60));
    let named = named.unwrap_or_else(|| p.tab_name.clone().unwrap_or_else(|| p.session_name.clone()));
    match p.info.kind {
        BlockType::Agent => named,
        k => format!("{}: {named}", k.spec().word),
    }
}

/// An agent block's state, else the pane's attention (`idle`, `working`).
async fn card_state(c: &Call<'_>, p: &PaneSummary) -> String {
    let id = p.info.id;
    if p.info.kind == BlockType::Agent
        && let Some(b) = c.app().mux.api(|r| Api::Block(id, r)).await.flatten()
    {
        return b.state()["state"].as_str().unwrap_or_default().to_owned();
    }
    serde_json::to_value(p.info.attention).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// `t` on one line, at most `max` characters.
fn one_line(t: &str, max: usize) -> String {
    let t = t.lines().next().unwrap_or_default();
    match t.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &t[..i]),
        None => t.to_owned(),
    }
}

/// The card as its block's attention says it waits (Arugula #1464).
fn waits_line(p: &Proposal, cards: &[ProposalSession]) -> String {
    match p {
        Proposal::Start { item: Some(item), .. } => format!("approve starting an agent on {item}"),
        Proposal::Start { number, .. } => format!("approve starting an agent on #{number}"),
        Proposal::Task { agent, .. } => format!("approve a task for {}", agent.as_deref().unwrap_or("claude")),
        Proposal::Close { .. } => {
            let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
            format!("approve closing {}", ids.join(", "))
        }
        Proposal::RunBoard { board, .. } => format!("approve leading board {board}"),
        Proposal::Todo { what, .. } => what.clone(),
        Proposal::DismissAsks { asks, .. } => match asks.len() {
            1 => "approve dismissing 1 ask".to_owned(),
            n => format!("approve dismissing {n} asks"),
        },
    }
}

/// A card as a call says it (Arugula #2331): what it asks, in a few
/// spoken words with no ids, and what starts once it's approved.
fn call_words(p: &Proposal, cards: &[ProposalSession]) -> (String, Option<String>) {
    let item = |item: &Option<String>, number: &u64| item.clone().unwrap_or_else(|| format!("#{number}"));
    match p {
        Proposal::Start { item: i, number, .. } => {
            let on = item(i, number);
            (format!("start an agent on {on}"), Some(format!("An agent's starting on {on}.")))
        }
        Proposal::Task { agent, .. } => {
            (format!("start a {} task", agent.as_deref().unwrap_or("Claude")), Some("The task's starting.".into()))
        }
        Proposal::Close { .. } => match cards.len() {
            1 => ("close an agent".into(), Some("It's closing.".into())),
            n => (format!("close {n} agents"), Some("They're closing.".into())),
        },
        Proposal::RunBoard { .. } => ("start a board's lead".into(), Some("The board's lead is starting.".into())),
        Proposal::Todo { what, .. } => (what.clone(), None),
        Proposal::DismissAsks { asks, .. } => match asks.len() {
            1 => ("dismiss an old ask".into(), Some("It's dismissed.".into())),
            n => (format!("dismiss {n} old asks"), Some("They're dismissed.".into())),
        },
    }
}

/// `supersedes`, or `ask` for withdraw, as a card id.
fn card_id(v: Option<&str>, field: &str) -> Result<Option<String>, String> {
    let Some(v) = v.map(str::trim).filter(|v| !v.is_empty()) else { return Ok(None) };
    if !v.starts_with("prp_") {
        return Err(format!("{field} is a card's prp_… id, not {v:?}"));
    }
    Ok(Some(v.to_owned()))
}

/// Where its person answers the card, and what it replaced.
fn asked_text(p: &MachineProposed, supersedes: Option<&str>, kept_old: bool) -> String {
    let mut t = if p.room.is_empty() {
        format!("Asked for approval: card {}, in their Inbox.", p.ask)
    } else {
        format!("Asked for approval: card {} (message {} in room {}).", p.ask, p.seq, p.room)
    };
    if let Some(l) = p.link.as_deref().filter(|l| !l.is_empty()) {
        t.push_str(&format!(
            " Approve or Deny it here: {l}. Chat can't approve it: give them that link if they say \"approve\"."
        ));
    }
    if !p.withdrew.is_empty() {
        t.push_str(&format!(" It replaced {}, withdrawn.", p.withdrew.join(", ")));
    } else if let (Some(old), true) = (supersedes, kept_old) {
        t.push_str(&format!(
            " Arugula cloud doesn't take supersedes yet, so {old} still stands: withdraw it, or tell your person."
        ));
    }
    t.push_str(" Their answer wakes you here, no watch needed: end your turn or go on with other work.");
    t
}

/// What control's answer says when a card route fails.
fn card_refused(e: CloudRefused) -> String {
    match e {
        CloudRefused::NotJoined => {
            "this machine hasn't joined Arugula cloud, where the card is: ask your person to join it".into()
        }
        CloudRefused::OldControl => NOT_YET.into(),
        CloudRefused::Said { status: 404 | 405, said, .. } if said.starts_with("control answered") => NOT_YET.into(),
        e => e.to_string(),
    }
}

/// The agent's own session name, and the project the card is in.
async fn mine(c: &Call<'_>, project: Option<&str>) -> Result<(String, String), String> {
    let me = c.own_pane().ok_or("ask_approval is an agent block's: call it from your own block")?;
    let session = arugulad_base::agent_mentions::session_name(c.app(), me)
        .await
        .ok_or("your block has no session name for the card: give its tab a name")?;
    Ok((session, c.current_project(project).await?))
}

/// `withdraw`: take back one of this agent's open cards.
async fn withdraw(c: &Call<'_>, a: &AskApprovalArgs) -> Out {
    let ask = card_id(a.ask.as_deref(), "ask")?.ok_or("withdraw needs ask: the card's prp_… id")?;
    let (session, project) = mine(c, a.project.as_deref()).await?;
    let body = serde_json::to_value(MachineCancel { session }).map_err(|e| e.to_string())?;
    let v = match c.app().control.cloud(Method::POST, &agent_proposal_cancel(&project, &ask), Some(&body)).await {
        Ok(v) => v,
        // Answered, withdrawn or gone: it no longer waits.
        Err(CloudRefused::Said { status: 404 | 409, said, .. }) if !said.starts_with("control answered") => {
            c.app().mux.api(|r| Api::WaitsSettled(ask.clone(), r)).await;
            arugulad_base::calls::cards::gone(c.app().control.state_dir(), &ask);
            return Err(format!("{ask} wasn't withdrawn: {said}"));
        }
        Err(e) => return Err(card_refused(e)),
    };
    let p: ProposalCancelled = serde_json::from_value(v).map_err(|e| format!("Arugula cloud answered oddly: {e}"))?;
    c.app().mux.api(|r| Api::WaitsSettled(p.ask.clone(), r)).await;
    arugulad_base::calls::cards::gone(c.app().control.state_dir(), &p.ask);
    done(
        format!("Withdrew card {}: it left your person's Needs you.", p.ask),
        json!({ "ask": p.ask, "state": "cancelled" }),
    )
}

pub(crate) async fn ask_approval(c: &Call<'_>, a: AskApprovalArgs) -> Out {
    if a.action.trim() == "withdraw" {
        return withdraw(c, &a).await;
    }
    // An unknown action is refused before anything else (Arugula #1864):
    // `lead_board` was once told only "say why".
    if !ACTIONS.contains(&a.action.trim()) {
        return Err(no_action(a.action.trim()));
    }
    let me = c.own_pane().ok_or("ask_approval is an agent block's: call it from your own block")?;
    let mut blocks = vec![];
    for b in &a.blocks {
        let id = b.id()?;
        if !blocks.contains(&id) {
            blocks.push(id);
        }
    }
    let supersedes = card_id(a.supersedes.as_deref(), "supersedes")?;
    let known = arugulad_base::acp_agents::load(c.app().control.state_dir());
    let session = arugulad_base::agent_mentions::session_name(c.app(), me)
        .await
        .ok_or("your block has no session name for the card: give its tab a name")?;
    let proposal = proposal(&a, blocks.clone(), &known, c.app().hosts.name(), &session)?;
    let cards = cards_of(c, me, &blocks).await?;
    let project = c.current_project(a.project.as_deref()).await?;
    // Arugula #1787: a start from an agent in no repo works in this machine's
    // clone of the project's repo, which the card names; with none, the card
    // isn't raised, where its Approve could only fail.
    let mut proposal = proposal;
    if let Proposal::Start { repo, .. } = &mut proposal {
        *repo = arugulad_base::approvals::start_place(c.app(), &session, me, &project, vec![], true).await?.1;
    }
    // Arugula #1855: a run_board that makes this block or a new session the
    // lead, naming no machine, leads from this one, as its card then says.
    // One that keeps the board's lead, or names another session, names none
    // (Arugula #1988): control keeps a running lead where it is.
    if let Proposal::RunBoard { machine: m @ None, session: Some(s), .. } = &mut proposal
        && (*s == session || s == RUN_BOARD_NEW)
    {
        *m = c.app().control.enrolled().map(|e| e.saved.cert.device.clone());
    }
    let conversation = arugulad_base::agent_mentions::asking(c.app(), me).await;
    let what = waits_line(&proposal, &cards);
    let (said, starts) = call_words(&proposal, &cards);
    let raiser = session.clone();
    let mut body =
        MachinePropose { proposal, session, pane: me, blocks: cards, conversation, supersedes: supersedes.clone() };
    let mut kept_old = false;
    let v = loop {
        let sent = serde_json::to_value(&body).map_err(|e| e.to_string())?;
        match c.app().control.cloud(Method::POST, &agent_proposals(&project), Some(&sent)).await {
            Ok(v) => break v,
            // A control from before `supersedes` refuses the field: send the
            // card without it, and say the old one still stands.
            Err(CloudRefused::Said { status: 400 | 422, said, .. })
                if body.supersedes.is_some() && said.contains("unknown field `supersedes`") =>
            {
                body.supersedes = None;
                kept_old = true;
            }
            Err(CloudRefused::NotJoined) => {
                return Err(
                    "this machine hasn't joined Arugula cloud, where the card goes: ask your person to join it".into(),
                );
            }
            // No such route (no words of its own): a control from before the
            // cards. A 404 that says why (no such project) is passed on.
            Err(CloudRefused::Said { status: 404 | 405, said, .. }) if said.starts_with("control answered") => {
                return Err(NOT_YET.into());
            }
            Err(CloudRefused::OldControl) => return Err(NOT_YET.into()),
            // A control from before the card kind can't read it.
            Err(CloudRefused::Said { status: 400 | 422, said, .. }) if said.contains("dismiss_asks") => {
                return Err(NO_DISMISS.into());
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let p: MachineProposed = serde_json::from_value(v).map_err(|e| format!("Arugula cloud answered oddly: {e}"))?;
    // The cards it replaced no longer hold its block.
    for old in &p.withdrew {
        c.app().mux.api(|r| Api::WaitsSettled(old.clone(), r)).await;
        arugulad_base::calls::cards::gone(c.app().control.state_dir(), old);
    }
    // Its block waits on it until it's answered, and a call its character
    // is on says so (Arugula #2331).
    c.app().mux.api(|r| Api::WaitsOn(me, p.ask.clone(), what, r)).await;
    let kind = if matches!(body.proposal, Proposal::Todo { .. }) { "todo" } else { "approval" };
    let card = Card::new(&p.ask, kind, &raiser, None, &said, starts);
    arugulad_base::calls::cards::raised(c.app().control.state_dir(), card);
    done(
        asked_text(&p, supersedes.as_deref(), kept_old),
        json!({ "ask": p.ask, "room": p.room, "seq": p.seq, "project": project, "link": p.link, "withdrew": p.withdrew }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: serde_json::Value) -> AskApprovalArgs {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_call_says_a_card_with_no_ids() {
        let a = args(json!({ "action": "start", "issue": "#2330", "why": "it's next" }));
        let p = proposal(&a, vec![], &[], "dust", "chief-of-staff").unwrap();
        assert_eq!(
            call_words(&p, &[]),
            ("start an agent on #2330".to_owned(), Some("An agent's starting on #2330.".to_owned()))
        );
        let a = args(json!({ "action": "run_board", "board": "brd_1", "why": "go" }));
        let p = proposal(&a, vec![], &[], "dust", "chief-of-staff").unwrap();
        assert!(!call_words(&p, &[]).0.contains("brd_"), "no ids on a call");
    }

    #[test]
    fn a_machines_card_proposes_one_thing_with_a_why() {
        let a = args(json!({ "action": "start", "issue": "#12", "why": "it's next" }));
        assert_eq!(
            proposal(&a, vec![], &[], "dust", "feedback").unwrap(),
            Proposal::Start { number: 12, item: None, prompt: None, repo: None, agent: None, why: "it's next".into() }
        );
        let a = args(json!({ "action": "close", "blocks": [4, "%9"], "why": "done" }));
        let blocks: Vec<PaneId> = a.blocks.iter().map(|b| b.id().unwrap()).collect();
        assert_eq!(
            proposal(&a, blocks, &[], "dust", "feedback").unwrap(),
            Proposal::Close { sessions: vec![], blocks: vec![4, 9], why: "done".into() }
        );
        let refused = |v| proposal(&args(v), vec![], &[], "dust", "feedback").unwrap_err();
        assert!(refused(json!({ "action": "start", "issue": "#12", "why": " " })).contains("say why"));
        assert!(refused(json!({ "action": "start", "why": "x" })).contains("needs issue"));
        assert!(refused(json!({ "action": "close", "why": "x" })).contains("needs blocks"));
        assert!(refused(json!({ "action": "close", "issue": "#1", "why": "x" })).contains("go with start"));
        assert!(
            refused(json!({ "action": "launch", "why": "x" }))
                .contains("start, task, close, run_board, dismiss_asks and withdraw")
        );
        // Arugula #1864: lead_board isn't an action, board or no board.
        for v in [json!({ "action": "lead_board", "board": "brd_1", "why": "x" }), json!({ "action": "lead_board" })] {
            let e = refused(v);
            assert!(e.contains("no action \"lead_board\"") && e.contains("it's run_board"), "{e}");
            assert!(!e.contains("board goes with"), "{e}");
        }
        assert!(refused(json!({ "action": "start", "issue": "#1", "ask": "prp_1", "why": "x" })).contains("withdraw"));
        assert!(refused(json!({ "action": "run_board", "why": "x" })).contains("needs board"));
        assert!(
            refused(json!({ "action": "start", "issue": "#1", "cap": 2, "why": "x" })).contains("go with run_board")
        );
        assert!(
            refused(json!({ "action": "run_board", "board": "brd_1", "cap": 0, "why": "x" })).contains("cap: 1 to")
        );
        assert!(
            refused(json!({ "action": "run_board", "board": "brd_1", "lapse_days": 0, "why": "x" }))
                .contains("lapse_days")
        );
        let a = args(
            json!({ "action": "run_board", "board": " brd_1 ", "machines": ["mini", " mini", ""], "why": "ready" }),
        );
        assert_eq!(
            proposal(&a, vec![], &[], "dust", "feedback").unwrap(),
            Proposal::RunBoard {
                board: "brd_1".into(),
                machine: None,
                session: None,
                machines: vec!["mini".into()],
                cap: None,
                lapse_days: None,
                prompt: None,
                repo: None,
                why: "ready".into()
            }
        );
        // Arugula #2274: the repo a new lead works in, checked as owner/name;
        // only with run_board.
        let repo = |v: serde_json::Value| match proposal(&args(v), vec![], &[], "dust", "cos").unwrap() {
            Proposal::RunBoard { repo, .. } => repo,
            p => panic!("{p:?}"),
        };
        let asked =
            json!({ "action": "run_board", "board": "brd_1", "session": "new", "repo": " acme/site ", "why": "w" });
        assert_eq!(repo(asked), Some("acme/site".into()));
        assert_eq!(repo(json!({ "action": "run_board", "board": "brd_1", "repo": " ", "why": "w" })), None);
        assert!(
            refused(json!({ "action": "run_board", "board": "brd_1", "repo": "acme", "why": "x" }))
                .contains("OWNER/NAME")
        );
        assert!(
            refused(json!({ "action": "start", "issue": "#1", "repo": "acme/site", "why": "x" })).contains("repo go")
        );
        // Arugula #1829: who leads. `me` is the asker, `new` a new session.
        let lead = |v: &str| match proposal(
            &args(json!({ "action": "run_board", "board": "brd_1", "session": v, "why": "w" })),
            vec![],
            &[],
            "dust",
            "feedback",
        )
        .unwrap()
        {
            Proposal::RunBoard { session, .. } => session,
            p => panic!("{p:?}"),
        };
        assert_eq!(lead(" Me "), Some("feedback".into()));
        assert_eq!(lead("NEW"), Some(RUN_BOARD_NEW.into()));
        assert_eq!(lead("Lead · Feedback"), Some("Lead · Feedback".into()));
        assert_eq!(lead(" "), None);
        assert!(
            refused(json!({ "action": "run_board", "board": "brd_1", "session": "me", "prompt": "p", "why": "x" }))
                .contains("prompt goes with a new lead")
        );
        assert!(refused(json!({ "action": "start", "issue": "#1", "session": "me", "why": "x" })).contains("session,"));
        assert!(
            proposal(&args(json!({ "action": "start", "issue": "#1", "why": "x" })), vec![3], &[], "dust", "feedback")
                .is_err()
        );
    }

    /// Arugula #1857: a start names a native issue by its number, or an
    /// item control finds (a Plane item, or any issue by its id) with
    /// number 0, which a control from before finds nowhere.
    #[test]
    fn a_start_names_a_native_issue_or_a_plane_item() {
        let start = |issue: &str| match proposal(
            &args(json!({ "action": "start", "issue": issue, "why": "w" })),
            vec![],
            &[],
            "dust",
            "me",
        ) {
            Ok(Proposal::Start { number, item, .. }) => Ok((number, item)),
            Ok(p) => panic!("{p:?}"),
            Err(e) => Err(e),
        };
        assert_eq!(start("#12"), Ok((12, None)));
        assert_eq!(start(" 12 "), Ok((12, None)));
        assert_eq!(start("ALL-2212"), Ok((0, Some("ALL-2212".into()))));
        assert_eq!(start(" all-2212 "), Ok((0, Some("ALL-2212".into()))));
        assert_eq!(start("fi_01abc"), Ok((0, Some("fi_01abc".into()))));
        assert_eq!(start("iss_01abc"), Ok((0, Some("iss_01abc".into()))));
        for junk in ["the login bug", "fi_", "ALL-", "-12", "fi_a b"] {
            let e = start(junk).unwrap_err();
            assert!(e.contains("IDENT-N (such as ALL-2212)"), "{junk}: {e}");
        }
        assert!(start("acme/app#7").unwrap_err().contains("not a GitHub issue"));
        let p = proposal(&args(json!({ "action": "start", "issue": "ALL-2212", "why": "w" })), vec![], &[], "d", "me");
        assert_eq!(waits_line(&p.unwrap(), &[]), "approve starting an agent on ALL-2212");
    }

    #[test]
    fn a_card_starts_claude_or_codex_and_a_task_needs_its_prompt() {
        let ok = |v| proposal(&args(v), vec![], &[], "dust", "feedback").unwrap();
        let refused = |v| proposal(&args(v), vec![], &[], "dust", "feedback").unwrap_err();
        assert_eq!(
            ok(json!({ "action": "start", "issue": "#12", "agent": " Codex ", "why": "w" })),
            Proposal::Start {
                number: 12,
                item: None,
                prompt: None,
                repo: None,
                agent: Some("codex".into()),
                why: "w".into()
            }
        );
        assert_eq!(
            ok(json!({ "action": "task", "prompt": " read the Doc ", "agent": "codex", "board": "brd_1",
                "doc": "pdc_2", "why": "a second take" })),
            Proposal::Task {
                prompt: "read the Doc".into(),
                agent: Some("codex".into()),
                board: Some("brd_1".into()),
                doc: Some("pdc_2".into()),
                why: "a second take".into()
            }
        );
        assert_eq!(
            ok(json!({ "action": "task", "prompt": "p", "why": "w" })),
            Proposal::Task { prompt: "p".into(), agent: None, board: None, doc: None, why: "w".into() }
        );
        // With none set up, no other agent goes on a card, and a command line
        // is never one.
        for agent in ["acp", "gpt"] {
            let e = refused(json!({ "action": "task", "prompt": "p", "agent": agent, "why": "w" }));
            assert!(e.contains("no ACP agent named") && e.contains("none are set up"), "{e}");
            let e = refused(json!({ "action": "start", "issue": "#1", "agent": agent, "why": "w" }));
            assert!(e.contains("no ACP agent named"), "{e}");
        }
        for agent in ["gemini --acp", "my-agent --yolo", "/usr/bin/gemini", "./x"] {
            let e = refused(json!({ "action": "task", "prompt": "p", "agent": agent, "why": "w" }));
            assert!(e.contains("never a command") && e.contains("Settings"), "{e}");
        }
        assert!(refused(json!({ "action": "task", "why": "w" })).contains("task needs prompt"));
        assert!(refused(json!({ "action": "task", "prompt": "  ", "why": "w" })).contains("task needs prompt"));
        assert!(refused(json!({ "action": "task", "prompt": "p", "issue": "#1", "why": "w" })).contains("don't go"));
        assert!(refused(json!({ "action": "task", "prompt": "p", "board": "x", "why": "w" })).contains("brd_"));
        assert!(refused(json!({ "action": "start", "issue": "#1", "doc": "pdc_1", "why": "w" })).contains("doc goes"));
        assert!(
            refused(json!({ "action": "start", "issue": "#1", "board": "brd_1", "why": "w" })).contains("board goes")
        );
        assert!(
            refused(json!({ "action": "run_board", "board": "brd_1", "agent": "codex", "why": "w" }))
                .contains("agent goes")
        );
        let long = "x".repeat(PROPOSAL_PROMPT_MAX + 1);
        assert!(refused(json!({ "action": "task", "prompt": long, "why": "w" })).contains("prompt: at most"));
    }

    fn proposed(v: serde_json::Value) -> MachineProposed {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_propose_says_where_to_answer_it_and_what_it_replaced() {
        let p = proposed(json!({ "ask": "prp_2", "room": "dm_staff", "seq": 41,
            "link": "https://app.example/p/t/chat/dm_staff?msg=41", "withdrew": ["prp_1"] }));
        let t = asked_text(&p, Some("prp_1"), false);
        assert!(t.contains("card prp_2 (message 41 in room dm_staff)"), "{t}");
        assert!(t.contains("Approve or Deny it here: https://app.example/p/t/chat/dm_staff?msg=41."), "{t}");
        assert!(t.contains("replaced prp_1, withdrawn"), "{t}");
        // A personal project: no room, and the link is the Inbox.
        let p = proposed(json!({ "ask": "prp_3", "room": "", "seq": 0, "link": "https://app.example/inbox" }));
        let t = asked_text(&p, None, false);
        assert!(t.contains("card prp_3, in their Inbox") && t.contains("here: https://app.example/inbox."), "{t}");
        assert!(!t.contains("replaced"), "{t}");
        // An older control: no link; a refused supersedes leaves the old one standing.
        let p = proposed(json!({ "ask": "prp_4", "room": "r", "seq": 2 }));
        let t = asked_text(&p, Some("prp_1"), true);
        assert!(!t.contains("Approve or Deny it here"), "{t}");
        assert!(t.contains("prp_1 still stands"), "{t}");
    }

    /// dismiss_asks (Arugula #1745) names 1 to 30 asks by id, each once,
    /// each why one line; asks go with it alone.
    #[test]
    fn a_dismiss_asks_card_names_asks_with_a_why_each() {
        let p = proposal(
            &args(json!({ "action": "dismiss_asks", "why": "stale", "asks": [
                { "ask": "ask_1", "why": " answered in chat " }, { "ask": "prp_2" }, { "ask": "ask_1" } ] })),
            vec![],
            &[],
            "dust",
            "feedback",
        )
        .unwrap();
        assert_eq!(
            p,
            Proposal::DismissAsks {
                asks: vec![
                    DismissAsk { ask: "ask_1".into(), why: Some("answered in chat".into()) },
                    DismissAsk { ask: "prp_2".into(), why: None },
                ],
                why: "stale".into()
            }
        );
        assert_eq!(waits_line(&p, &[]), "approve dismissing 2 asks");
        let refused = |v: serde_json::Value| proposal(&args(v), vec![], &[], "dust", "feedback").unwrap_err();
        assert!(refused(json!({ "action": "dismiss_asks", "why": "w" })).starts_with("dismiss_asks needs asks"));
        assert!(
            refused(json!({ "action": "dismiss_asks", "why": "w", "asks": [{ "ask": "ses_1" }] }))
                .starts_with("an ask is its ask_… id, or a card's prp_…")
        );
        assert!(
            refused(json!({ "action": "dismiss_asks", "why": "w", "asks": [{ "ask": "ask_1", "why": "a\nb" }] }))
                .contains("one line")
        );
        let many: Vec<_> = (0..31).map(|n| json!({ "ask": format!("ask_{n}") })).collect();
        assert_eq!(
            refused(json!({ "action": "dismiss_asks", "why": "w", "asks": many })),
            "at most 30 asks on one card"
        );
        assert_eq!(
            refused(json!({ "action": "start", "issue": "#1", "why": "w", "asks": [{ "ask": "ask_1" }] })),
            "asks go with dismiss_asks"
        );
    }

    #[test]
    fn a_card_id_is_a_prp_id() {
        assert_eq!(card_id(Some(" prp_1 "), "ask").unwrap().as_deref(), Some("prp_1"));
        assert_eq!(card_id(Some(" "), "ask").unwrap(), None);
        assert!(card_id(Some("12"), "supersedes").unwrap_err().contains("prp_"));
    }

    #[test]
    fn a_card_names_an_acp_agent_this_machine_has_set_up() {
        let known = [
            AcpAgent { name: "gemini".into(), command: "gemini --acp".into() },
            AcpAgent { name: "goose".into(), command: "goose acp".into() },
        ];
        let ok = |v| proposal(&args(v), vec![], &known, "dust", "feedback");
        assert_eq!(
            ok(json!({ "action": "task", "prompt": "p", "agent": " Gemini ", "why": "w" })).unwrap(),
            Proposal::Task {
                prompt: "p".into(),
                agent: Some("gemini".into()),
                board: None,
                doc: None,
                why: "w".into()
            }
        );
        assert_eq!(
            ok(json!({ "action": "start", "issue": "#3", "agent": "goose", "why": "w" })).unwrap(),
            Proposal::Start {
                number: 3,
                item: None,
                prompt: None,
                repo: None,
                agent: Some("goose".into()),
                why: "w".into()
            }
        );
        // An unknown name says which this machine has.
        let e = ok(json!({ "action": "task", "prompt": "p", "agent": "llama", "why": "w" })).unwrap_err();
        assert!(e.contains("no ACP agent named \"llama\" on dust") && e.contains("gemini, goose"), "{e}");
        // Its command, spelled out, is a command line, not its name.
        for cmd in ["gemini --acp", "goose acp", "/usr/local/bin/goose"] {
            let e = ok(json!({ "action": "task", "prompt": "p", "agent": cmd, "why": "w" })).unwrap_err();
            assert!(e.contains("never a command"), "{e}");
        }
    }
}
