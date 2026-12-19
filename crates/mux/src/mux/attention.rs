//! What needs a person: a pane's attention state and its reasons, the cards
//! that make a terminal wait, questions asked in a terminal, hooks and
//! follow-ups.

use super::{
    AskReply, Daemon, InboxReply, Replied, SAVE_DEBOUNCE, Tag, agent_in,
    followups::{Entry, Hand},
    plain_reason,
};
use crate::{acl::Principal, pane::PaneHandle, store::now_ms};
use arugula_proto::{
    Action, AskRef, AskWhat, Attention, BlockType, Driver, EventKind, PaneId, Policy, Reason, ReasonKind,
    api::HistoryKind,
    ask::{Ask, AskKind},
};
use arugula_vt::detect::AgentState;
use std::collections::HashMap;
use tokio::{sync::oneshot, time::Instant};
use tracing::{debug, info, warn};

/// A follow-up waiter.
pub(super) struct Waiter {
    pub(super) token: u64,
    pub(super) reply: oneshot::Sender<InboxReply>,
    /// It acks what it's given (#630).
    pub(super) acks: bool,
}

/// How many follow-ups wait for an agent that isn't listening yet.
const MAX_QUEUED: usize = 8;

/// The follow-up queue, in the state dir (#630).
const FOLLOWUPS_FILE: &str = "followups.json";

/// The least time between two notifications a pane's status records
/// (#720) push.
const STATUS_PUSH_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// A question open in a terminal, or raised on a block (M35).
pub(super) struct TermAsk {
    pub(super) ask: Ask,
    pub(super) token: u64,
    pub(super) reply: oneshot::Sender<Replied>,
}

/// Claude Code's session and subagent, from a hook's input: `session/agent`.
/// The conversation a hook names, if it is the pane's own (#512). A
/// subagent's hook (`agent_id`) and one from a `claude -p` or SDK run
/// started inside the pane (it inherits the pane's environment, so its
/// hooks reach the pane too) say nothing of the person's conversation.
/// The hook's input doesn't tell a nested run apart, so the session
/// file does (`nested`), asked only when the id isn't the one already kept.
fn top_level<'a>(hook: &'a serde_json::Value, kept: Option<&str>, nested: impl Fn(&str) -> bool) -> Option<&'a str> {
    let id = hook["session_id"].as_str()?;
    if hook["agent_id"].as_str().is_some() || (kept != Some(id) && nested(id)) {
        return None;
    }
    Some(id)
}

/// Why a `StopFailure` hook's turn failed (Arugula #1822): the error the pane
/// shows (its `last_assistant_message`, "Credit balance is too low"), else
/// its `error_details`, else its kind of error (`billing_error`) in words.
fn stop_failure(hook: &serde_json::Value) -> String {
    let said = |k: &str| hook[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    said("last_assistant_message").or_else(|| said("error_details")).unwrap_or_else(|| {
        match hook["error"].as_str().unwrap_or_default() {
            "" | "unknown" => "its turn failed".to_owned(),
            kind => kind.replace('_', " "),
        }
    })
}

fn session_key(hook: &serde_json::Value) -> String {
    format!("{}/{}", hook["session_id"].as_str().unwrap_or(""), hook["agent_id"].as_str().unwrap_or(""))
}

/// A hook input about the same tool call as a permission card: same
/// session and subagent, tool and input.
fn same_call(hook: &serde_json::Value, ask: &Ask) -> bool {
    ask.session.as_deref() == Some(session_key(hook).as_str())
        && ask.tool.as_deref() == hook["tool_name"].as_str()
        && ask.input.as_ref() == Some(&hook["tool_input"])
}

/// A reason as a notification carries it: its actions, and for a gate its
/// key, so the worker's Approve and Expire (#310) act on that gate and not
/// one that came after it. A decision point's question (#621) brings its
/// choices when there are one or two, a button each.
fn push_reason(r: &Reason) -> serde_json::Value {
    let mut v = serde_json::json!({ "kind": r.kind, "actions": r.actions, "bundle": r.bundle });
    if let Some(g) = &r.gate {
        v["gate"] = serde_json::json!({ "id": g.key(), "title": r.headline });
        if let arugula_proto::GateSource::Point { choices, .. } = &g.source
            && (1..=2).contains(&choices.len())
        {
            v["gate"]["choices"] =
                choices.iter().map(|c| serde_json::json!({ "value": c.value, "label": c.label })).collect();
        }
    }
    v
}

/// Whether a notification only says something finished (a turn, a
/// command): a lighter one (Arugula #1432, #1426), with no sound, Open and
/// Dismiss. It's no ask, so the Inbox doesn't count it.
fn finished(state: Attention, reason: Option<&Reason>) -> bool {
    match reason.map(|r| r.kind) {
        Some(k) => k == ReasonKind::Done,
        None => state == Attention::Done,
    }
}

/// What a notification about a reason is titled; an agent's that
/// [`finished`] is "Turn finished" (#1426).
fn push_title(state: Attention, reason: Option<&Reason>, agent: bool) -> &'static str {
    if agent && finished(state, reason) {
        return "Turn finished";
    }
    match reason.map(|r| r.kind) {
        Some(ReasonKind::Failed) => "Failed",
        Some(ReasonKind::Exited) => "Exited",
        Some(ReasonKind::Done) => "Done",
        Some(ReasonKind::Ask | ReasonKind::Input) => "Needs you",
        Some(ReasonKind::Paused) => "Paused",
        Some(ReasonKind::Errors) => "Errors",
        Some(ReasonKind::Conflict) => "Merge conflict",
        Some(ReasonKind::Diff) => "Wants to edit",
        Some(ReasonKind::Gate)
            if reason
                .and_then(|r| r.gate.as_ref())
                .is_some_and(|g| matches!(g.source, arugula_proto::GateSource::Point { .. })) =>
        {
            "A decision waits on you"
        }
        Some(ReasonKind::Gate) => "Waits at a gate",
        None if state == Attention::Done => "Done",
        None => "Needs you",
    }
}

/// What asks bundle by: the project a directory is in (its git root, from
/// M23's cached lookup), else the directory. A directory on a machine (not
/// this host) is taken as is.
pub fn project_key(cwd: Option<&str>, local: bool) -> String {
    let Some(cwd) = cwd else { return String::new() };
    match local.then(|| crate::classify::project(cwd)).flatten() {
        Some(p) => p.root,
        None => cwd.to_owned(),
    }
}

impl Daemon {
    pub(super) fn set_attention(&mut self, pane: PaneId, state: Attention, why: &str) {
        let reason = match state {
            Attention::NeedsInput => Some(plain_reason(ReasonKind::Input, why)),
            Attention::Done => Some(plain_reason(ReasonKind::Done, why)),
            _ => None,
        };
        self.set_attention_with(pane, state, why, reason);
    }

    /// A hook says the pane waits on you for an approval or a question
    /// (Arugula #1514): its reason says which, though there is no card to
    /// answer (`actions` stay Dismiss, and the ask has no id). It is the one
    /// `Input` reason that carries an `ask`.
    pub(super) fn set_attention_asking(&mut self, pane: PaneId, why: &str, what: AskWhat) {
        let mut reason = plain_reason(ReasonKind::Input, why);
        let agent = self.agent_name(pane).unwrap_or_else(|| "claude".into());
        reason.ask = Some(AskRef { id: String::new(), what, agent, tool: None, questions: None });
        self.set_attention_with(pane, Attention::NeedsInput, why, Some(reason));
    }

    /// Set a pane's attention, and why (M24). An open ask overrides the
    /// stored reason while it's open (see [`Self::live_reason`]).
    pub(super) fn set_attention_with(&mut self, pane: PaneId, state: Attention, why: &str, reason: Option<Reason>) {
        self.set_attention_as(pane, state, why, reason, true);
    }

    /// [`Self::set_attention_with`], pushing a notification only if `push`.
    /// A pane whose agent waits on a card (Arugula #1464) needs
    /// you for it when it would be idle or done, unpushed: its card was.
    fn set_attention_as(&mut self, pane: PaneId, state: Attention, why: &str, reason: Option<Reason>, push: bool) {
        let (state, reason, push) = match self.waits_reason(pane) {
            Some(r) if matches!(state, Attention::Idle | Attention::Done) => (Attention::NeedsInput, Some(r), false),
            _ => (state, reason, push),
        };
        let old = self.attention.get(&pane).copied().unwrap_or_default();
        if !(self.panes.contains_key(&pane) || self.blocks.contains_key(&pane)) {
            return;
        }
        if old == state {
            // Another reason for the same state (a second command done, or a
            // failure after a bell): keep the newer one if it says more.
            let newer = match (&reason, self.reasons.get(&pane)) {
                // A hook's `Input` that says what it waits for (#1514) is
                // more than one that doesn't.
                (Some(r), Some(o)) => {
                    (r.kind != o.kind && r.kind != ReasonKind::Input) || (r.ask.is_some() && o.ask.is_none())
                }
                (Some(_), None) => true,
                _ => false,
            };
            if newer && let Some(r) = reason {
                self.reasons.insert(pane, r);
                self.emit(Some(pane), EventKind::Attention { state, reason: self.live_reason(pane) });
                self.broadcast();
            }
            return;
        }
        info!(pane, ?state, why, "attention");
        self.attention.insert(pane, state);
        match reason {
            Some(r) => self.reasons.insert(pane, r),
            None => self.reasons.remove(&pane),
        };
        let reason = self.live_reason(pane);
        self.emit(Some(pane), EventKind::Attention { state, reason: reason.clone() });
        if push && matches!(state, Attention::NeedsInput | Attention::Done) && self.focused(pane) {
            info!(pane, "not pushed: a screen is on it");
        }
        if push && matches!(state, Attention::NeedsInput | Attention::Done) && !self.focused(pane) {
            let agent = self.blocks.contains_key(&pane) || self.watching.contains_key(&pane);
            let title = push_title(state, reason.as_ref(), agent);
            let body = reason.as_ref().map_or(why, |r| r.headline.as_str()).to_owned();
            // What lets a notification answer it from its buttons: an
            // approval (an agent block's, or a terminal's permission card,
            // M29), or a question with one or two answers.
            let mut extra = self.blocks.get(&pane).and_then(|b| b.push_extra()).or_else(|| {
                let a = &self.asks.get(&pane)?.ask;
                if a.kind == AskKind::Permission {
                    return Some(serde_json::json!({ "approve": { "id": a.id, "title": a.headline() } }));
                }
                Some(serde_json::json!({ "ask": a.push_choice()? }))
            });
            if let Some(r) = &reason {
                let x = extra.get_or_insert_with(|| serde_json::json!({}));
                x["reason"] = push_reason(r);
            }
            // Lighter (Arugula #1432): no sound, and pushed at `normal`
            // urgency, so the phone doesn't ring for it.
            if finished(state, reason.as_ref()) {
                extra.get_or_insert_with(|| serde_json::json!({}))["quiet"] = true.into();
            }
            // An agent's invite (#234) is for the owner alone, and opens at
            // its card: no buttons to send it from.
            if self.is_invite(pane) {
                if let Some(x) = extra.as_mut().and_then(|x| x.as_object_mut()) {
                    x.remove("approve");
                    x.remove("ask");
                }
                self.config.notify.notify(pane, title, &body, extra.clone(), extra, &|who| who.is_owner());
                self.touch(pane);
                return;
            }
            // The owner, and whoever may edit the session and opted in
            // (M29): on this daemon's own push, and through control (M21),
            // where the payload is encrypted to each device, so it can carry
            // what to approve too.
            let session = self.session_of(pane);
            let acl = self.config.acl.clone();
            self.config.notify.notify(pane, title, &body, extra.clone(), extra, &|who| acl.notifies(who.id(), session));
        }
        self.touch(pane);
    }

    /// Why a pane wants you now (M24): an open question or approval while it
    /// needs input, else what was recorded when its state changed.
    pub(super) fn live_reason(&self, pane: PaneId) -> Option<Reason> {
        let state = self.attention.get(&pane).copied().unwrap_or_default();
        if state == Attention::NeedsInput
            && let Some(r) = self.card_of.get(&pane).map(|c| c.0.clone()).or_else(|| self.ask_reason(pane))
        {
            return Some(r);
        }
        // A follow-up held for a session with no hooks (#579) stays while the
        // screen says it's working.
        if let Some(r) = self.held.get(&pane) {
            return Some(r.clone());
        }
        if !matches!(state, Attention::NeedsInput | Attention::Done) {
            return None;
        }
        self.reasons.get(&pane).cloned()
    }

    /// A pane's card changed (#699): its reason and attention follow.
    fn card_changed(&mut self, pane: PaneId, card: Option<(Reason, arugula_proto::DiffInfo)>) {
        match card {
            Some((r, d)) => {
                self.card_of.insert(pane, (r.clone(), d));
                let state = self.attention.get(&pane).copied().unwrap_or_default();
                if state == Attention::NeedsInput {
                    // Already asking: the card shows now.
                    self.reasons.insert(pane, r);
                    self.emit(Some(pane), EventKind::Attention { state, reason: self.live_reason(pane) });
                } else {
                    let why = r.headline.clone();
                    self.set_attention_with(pane, Attention::NeedsInput, &why, Some(r));
                }
            }
            None => {
                self.card_of.remove(&pane);
                if self.reasons.get(&pane).is_some_and(|r| r.kind == ReasonKind::Diff) {
                    if self.asks.contains_key(&pane) {
                        self.reasons.remove(&pane);
                    } else {
                        self.set_attention(pane, Attention::Idle, "diff closed");
                    }
                }
            }
        }
        self.touch(pane);
    }

    /// The process `pid` runs in one of our terminals: which.
    fn pane_of_pid(&self, pid: u32) -> Option<PaneId> {
        let shells: HashMap<u32, PaneId> = self.panes.iter().filter_map(|(id, h)| Some((h.pid_now()?, *id))).collect();
        let mut p = pid;
        for _ in 0..64 {
            if let Some(id) = shells.get(&p) {
                return Some(*id);
            }
            p = crate::procinfo::ppid(p).filter(|p| *p > 1)?;
        }
        None
    }

    /// The cards' turn on each tick of the mux task.
    pub(super) fn tick_cards(&mut self) {
        if let Some(mut cards) = self.cards.take() {
            cards.tick(self);
            self.cards = Some(cards);
        }
    }

    /// An open question in a terminal (Claude Code's hook), or a block's
    /// open permission request or question.
    fn ask_reason(&self, pane: PaneId) -> Option<Reason> {
        let local = self.meta.get(&pane).and_then(|m| m.host).is_none();
        let (id, what, headline, agent, project, at_ms, tool, questions) = if let Some(a) = self.asks.get(&pane) {
            let what = if a.ask.kind == AskKind::Permission { AskWhat::Approve } else { AskWhat::Question };
            let (agent, project) = match self.blocks.get(&pane) {
                // Raised on a block (M35): who asks is the ask's, and the
                // project the block's (a studio box's app), not a cwd.
                Some(b) => {
                    let s = b.summary();
                    let project = match s.project {
                        Some(p) => p.root,
                        None => project_key(s.cwd.as_deref(), local),
                    };
                    (a.ask.agent.clone().unwrap_or_else(|| a.ask.source.clone()), project)
                }
                None => {
                    let agent =
                        a.ask.agent.clone().or_else(|| self.agent_name(pane)).unwrap_or_else(|| "claude".into());
                    let cwd = self
                        .panes
                        .get(&pane)
                        .and_then(|h| h.status().cwd.or_else(|| h.cwd().map(|c| c.display().to_string())));
                    (agent, project_key(cwd.as_deref(), local))
                }
            };
            let questions = a.ask.questions.clone().filter(|_| a.ask.kind == AskKind::Questions);
            (a.ask.id.clone(), what, a.ask.headline(), agent, project, a.ask.at_ms, a.ask.tool.clone(), questions)
        } else {
            let w = self.blocks.get(&pane)?.waiting()?;
            (w.id, w.what, w.headline, w.agent, project_key(w.cwd.as_deref(), local), w.at_ms, None, w.questions)
        };
        let actions = match what {
            AskWhat::Approve => vec![Action::Allow, Action::Deny, Action::Dismiss],
            AskWhat::Question => vec![Action::Answer, Action::Deny, Action::Dismiss],
        };
        Some(Reason {
            kind: ReasonKind::Ask,
            since_ms: at_ms,
            headline,
            command: None,
            exit: None,
            duration_ms: None,
            bundle: Some(format!("ask:{project}:{agent}")),
            ask: Some(AskRef { id, what, agent, tool, questions: questions.map(Box::new) }),
            gate: None,
            diff: None,
            actions,
        })
    }

    /// The agent running in a terminal, by its command line.
    fn agent_name(&self, pane: PaneId) -> Option<String> {
        let h = self.panes.get(&pane)?;
        let text = h.status().current.and_then(|c| c.text).or_else(|| h.command()).unwrap_or_default();
        agent_in(&text)
    }

    /// The agent running in a terminal now: what the OS says runs in the
    /// foreground first (it sees past `cd x && claude`), else the command
    /// line the shell reported.
    fn agent_running(&self, pane: PaneId) -> Option<String> {
        let h = self.panes.get(&pane)?;
        match h.command() {
            Some(argv) => agent_in(&argv),
            None => agent_in(&h.status().current.and_then(|c| c.text)?),
        }
    }

    /// What a pane's failures bundle by: the machine it runs on.
    pub(super) fn machine_key(&self, pane: PaneId) -> String {
        match self.machine_of(pane) {
            Some(m) => m.name.clone().unwrap_or_else(|| m.sprite.clone()),
            None => "here".into(),
        }
    }

    /// Read the screen of the agent the pane runs now, if it has rules
    /// (#145), and stop reading it once it's gone.
    pub(super) fn watch_agent(&mut self, pane: PaneId) {
        let name = self.agent_running(pane);
        self.watch_named(pane, name);
    }

    pub(super) fn watch_named(&mut self, pane: PaneId, name: Option<String>) {
        let found = name.and_then(|name| arugula_vt::detect::agent(&name));
        // On this machine, only the rule sets of the agents configured here
        // run (the inventory, #145); a machine's panes aren't this
        // machine's config.
        let local = self.machine_of(pane).is_none();
        let off = found.filter(|a| local && !self.inventory.runs(a.id));
        if let Some(a) = off {
            self.inventory.missing(a.id);
        }
        let agent = found.filter(|_| off.is_none());
        let id = agent.map(|a| a.id);
        if self.watching.get(&pane).copied() == id && self.unread.get(&pane).copied() == off.map(|a| a.id) {
            return;
        }
        let Some(h) = self.panes.get(&pane) else { return };
        h.watch_agent(agent, off);
        match off {
            Some(a) => self.unread.insert(pane, a.id),
            None => self.unread.remove(&pane),
        };
        if self.watching.get(&pane).copied() == id {
            return;
        }
        self.screen.remove(&pane);
        // The line that started it isn't a turn.
        self.turn_typed.remove(&pane);
        match id {
            Some(id) => self.watching.insert(pane, id),
            None => self.watching.remove(&pane),
        };
    }

    /// What an agent's screen says it's doing now (#145). Hooks and open
    /// questions say more, so they win; a bell or a notification still
    /// wants you until you answer it.
    ///
    /// A program that reports its status (#720) says more than its screen
    /// does: screen rules step aside for it.
    pub(super) fn agent_screen(&mut self, pane: PaneId, state: AgentState, headline: Option<String>) {
        let before = self.screen.insert(pane, state);
        if self.asks.contains_key(&pane) || self.has_status(pane) {
            return;
        }
        let now = self.attention.get(&pane).copied().unwrap_or_default();
        let name =
            self.watching.get(&pane).and_then(|id| arugula_vt::detect::agent(id)).map_or("The agent", |a| a.name);
        match state {
            AgentState::Working => {
                let answered = now == Attention::NeedsInput && before == Some(AgentState::Blocked);
                if matches!(now, Attention::Idle | Attention::Done) || answered {
                    self.set_attention(pane, Attention::Working, "agent working");
                }
            }
            AgentState::Blocked => {
                let why = headline.unwrap_or_else(|| format!("{name} is waiting for you"));
                if now == Attention::NeedsInput && before == Some(AgentState::Blocked) {
                    self.retell(pane, why);
                } else {
                    self.set_attention(pane, Attention::NeedsInput, &why);
                }
            }
            AgentState::Idle => match now {
                // A turn someone started ended: done, if nobody watched it
                // end.
                Attention::Working
                    if before == Some(AgentState::Working) && self.turn_typed.remove(&pane) && !self.focused(pane) =>
                {
                    let why = format!("{name} finished its turn");
                    self.set_attention(pane, Attention::Done, &why);
                }
                Attention::Working => {
                    self.turn_typed.remove(&pane);
                    self.set_attention(pane, Attention::Idle, "agent idle")
                }
                // Its prompt went away without an answer typed here (Esc in
                // another terminal attached to it, say).
                Attention::NeedsInput if before == Some(AgentState::Blocked) => {
                    self.set_attention(pane, Attention::Idle, "agent idle")
                }
                _ => {}
            },
        }
    }

    /// The prompt an agent's screen showed, read again, says `why` (Arugula
    /// #2409): the first look may have landed while its dialog was drawn.
    /// Its card says so; nobody is pushed again. A card something else put
    /// there (a waiting card, a held follow-up) stays.
    fn retell(&mut self, pane: PaneId, why: String) {
        let Some(r) = self.reasons.get_mut(&pane) else { return };
        let plain = r.ask.is_none() && r.gate.is_none() && r.bundle.is_none() && r.actions == [Action::Dismiss];
        if r.kind != ReasonKind::Input || !plain || r.headline == why {
            return;
        }
        debug!(pane, why, "agent screen retold");
        r.headline = why;
        self.emit(Some(pane), EventKind::Attention { state: Attention::NeedsInput, reason: self.live_reason(pane) });
        self.broadcast();
    }

    /// Whether a program in the pane has status records (#720).
    pub(super) fn has_status(&self, pane: PaneId) -> bool {
        self.status.get(&pane).is_some_and(|b| !b.is_empty())
    }

    /// A program reported its status (OSC 7501, #720).
    pub(super) fn status_report(&mut self, pane: PaneId, s: &crate::osc::Status) {
        if !self.panes.contains_key(&pane) {
            return;
        }
        debug!(pane, id = ?s.id, state = ?s.state, "program status");
        self.status.entry(pane).or_default().apply(s);
        self.status_apply(pane);
    }

    /// A full reset (RIS) clears every record.
    pub(super) fn status_reset(&mut self, pane: PaneId) {
        if let Some(b) = self.status.get_mut(&pane)
            && !b.is_empty()
        {
            b.reset();
            self.status_apply(pane);
        }
    }

    /// A prompt started: what was going on is over, what ended stays.
    /// Whether the pane had records.
    pub(super) fn status_settle(&mut self, pane: PaneId) -> bool {
        let Some(b) = self.status.get_mut(&pane).filter(|b| !b.is_empty()) else { return false };
        b.settle();
        true
    }

    /// Put the pane in the attention its records say (#720). Open questions
    /// and cards (hooks) carry the actual question and how to answer it, so
    /// they win. With no records left, what they had put it in goes back to
    /// idle. Pushes about record changes go at most once per
    /// [`STATUS_PUSH_EVERY`] a pane: a program can flip its state as often
    /// as it likes.
    pub(super) fn status_apply(&mut self, pane: PaneId) {
        if self.asks.contains_key(&pane) || self.card_of.contains_key(&pane) {
            return;
        }
        let now = self.attention.get(&pane).copied().unwrap_or_default();
        let Some((state, reason, why)) = self.status.get(&pane).and_then(|b| b.attention(now_ms())) else {
            if self.status_shown.remove(&pane).is_some_and(|s| s == now && s != Attention::Idle) {
                self.set_attention(pane, Attention::Idle, "status cleared");
            }
            return;
        };
        self.status_shown.insert(pane, state);
        if now == state {
            // The same state, maybe saying something else.
            let same = match (&reason, self.reasons.get(&pane)) {
                (Some(a), Some(b)) => a.kind == b.kind && a.headline == b.headline,
                (None, None) => true,
                _ => false,
            };
            if !same {
                match reason {
                    Some(r) => self.reasons.insert(pane, r),
                    None => self.reasons.remove(&pane),
                };
                self.emit(Some(pane), EventKind::Attention { state, reason: self.live_reason(pane) });
                self.touch(pane);
            }
            return;
        }
        let push = matches!(state, Attention::NeedsInput | Attention::Done)
            && self.status_pushed.get(&pane).is_none_or(|t| t.elapsed() >= STATUS_PUSH_EVERY);
        if push && !self.focused(pane) {
            self.status_pushed.insert(pane, Instant::now());
        }
        self.set_attention_as(pane, state, &why, reason, push);
    }

    pub(super) fn looks_like_agent(&self, pane: PaneId) -> bool {
        let Some(h) = self.panes.get(&pane) else { return false };
        let text = h.status().current.and_then(|c| c.text).or_else(|| h.command()).unwrap_or_default();
        agent_in(&text).is_some()
    }

    /// Whether a block is an agent's invites (#234), the owner's to answer.
    pub(super) fn is_invite(&self, pane: PaneId) -> bool {
        self.blocks.get(&pane).is_some_and(|b| b.kind() == BlockType::Invite)
    }

    /// Show a terminal's question on every client, and ask for you.
    pub(super) fn ask(&mut self, pane: PaneId, ask: Ask) -> Result<(u64, oneshot::Receiver<Replied>), String> {
        // A terminal, or a block that doesn't ask through its own methods
        // (a web page, a studio box: M35). An agent block's questions are
        // its own.
        let block = self.blocks.get(&pane).map(|b| b.kind());
        match block {
            None if !self.panes.contains_key(&pane) => return Err(format!("no pane %{pane}")),
            Some(BlockType::Agent | BlockType::Chat) => {
                return Err(format!("%{pane} is an agent or chat block: it asks through its own methods"));
            }
            _ => {}
        }
        let mut ask = ask;
        if ask.kind == AskKind::Permission && ask.tool_call_id.is_none() {
            // The tool call it's for: the `PreToolUse` just before it.
            if let Some(id) = self.pre.get(&pane).and_then(|pre| pre.iter().rev().find(|p| same_call(p, &ask))) {
                let id = id["tool_use_id"].as_str().map(str::to_owned);
                ask.id = id.clone().unwrap_or(ask.id);
                ask.tool_call_id = id;
            }
        }
        self.answered.remove(&pane);
        let (tx, rx) = oneshot::channel();
        let token = self.next_ask;
        self.next_ask += 1;
        let why = ask.headline();
        info!(pane, id = ask.id, "question asked");
        // The same question again (its asker reconnected) or a newer one:
        // either way the older registration is over.
        if let Some(old) = self.asks.insert(pane, TermAsk { ask, token, reply: tx }) {
            let _ = old.reply.send((AskReply::Withdrawn, None));
        }
        if self.attention.get(&pane) == Some(&Attention::NeedsInput) {
            // Already asking for you (Claude Code's own hook, say): this is
            // what it wants, and the card changed.
            self.touch(pane);
        } else {
            self.set_attention(pane, Attention::NeedsInput, &why);
        }
        Ok((token, rx))
    }

    pub(super) fn ask_reply(
        &mut self,
        pane: PaneId,
        id: Option<String>,
        answer: AskReply,
        by: Option<Driver>,
    ) -> Result<Ask, String> {
        let a = self
            .asks
            .get(&pane)
            .filter(|a| id.as_ref().is_none_or(|id| *id == a.ask.id))
            .ok_or_else(|| format!("no open question in %{pane} (it was answered, or withdrawn)"))?;
        // An agent's invite (#234) is the owner's to answer, by whatever
        // route: editors may answer other cards, an agent none of these.
        // So is a Doc's share card (#1067): an agent's answer would publish.
        let kind = self.blocks.get(&pane).map(|b| b.kind());
        if kind.is_some_and(BlockType::owner_answers) && !by.as_ref().is_some_and(|b| b.who == "owner") {
            return Err(match kind {
                Some(BlockType::Doc) => super::DOC_OWNER_ONLY,
                _ => super::OWNER_ONLY,
            }
            .into());
        }
        let ask = a.ask.clone();
        let permission = ask.kind == AskKind::Permission;
        let answer = match answer {
            AskReply::Allow { .. } | AskReply::Deny { .. } if !permission => {
                return Err(format!("%{pane} asks a question: answer it"));
            }
            AskReply::Answer(_) if permission => return Err(format!("%{pane} asks for approval: allow or deny it")),
            // "Always": one of Claude Code's own suggestions, by index.
            AskReply::Allow { always: Some(i) } => {
                let pick = ask.suggestions.as_ref().and_then(|s| s.get(i.as_u64().unwrap_or(0) as usize)).cloned();
                if pick.is_none() {
                    return Err("Claude Code suggested no rule to keep: allow it once".into());
                }
                AskReply::Allow { always: pick }
            }
            a => a,
        };
        let a = self.asks.remove(&pane).expect("just found");
        info!(pane, id = ask.id, ?answer, "question answered");
        let terminal = answer == AskReply::Terminal;
        let how = match &answer {
            AskReply::Answer(_) => Some("answered"),
            AskReply::Decline => Some("skipped"),
            AskReply::Allow { always: None } => Some("allowed"),
            AskReply::Allow { always: Some(_) } => Some("allowed always"),
            AskReply::Deny { .. } => Some("denied"),
            AskReply::Terminal | AskReply::Withdrawn => None,
        };
        let by = by.unwrap_or_else(|| self.driver_of(&Principal::Owner));
        let _ = a.reply.send((answer, Some(by.clone())));
        if let Some(how) = how {
            self.record_answer(pane, &by, &ask.id, how, &ask.headline());
        }
        if terminal {
            // It asks again in the terminal: still wants you.
            self.touch(pane);
        } else {
            self.after_ask(pane);
        }
        Ok(ask)
    }

    /// A terminal's question went: back to work, and its card off every
    /// client.
    pub(super) fn after_ask(&mut self, pane: PaneId) {
        if self.attention.get(&pane) == Some(&Attention::NeedsInput) {
            // A block still waiting for something else (a studio box's
            // gate) keeps wanting you, for that.
            if self.blocks.contains_key(&pane)
                && self.reasons.get(&pane).is_some_and(|r| !matches!(r.kind, ReasonKind::Ask | ReasonKind::Input))
            {
                self.emit(
                    Some(pane),
                    EventKind::Attention { state: Attention::NeedsInput, reason: self.live_reason(pane) },
                );
                self.touch(pane);
                return;
            }
            // A terminal's program goes on; a block that was asked for
            // someone else (a studio box) is just a page again.
            let next = if self.blocks.contains_key(&pane) { Attention::Idle } else { Attention::Working };
            self.set_attention(pane, next, "answered");
        } else {
            self.touch(pane);
        }
    }

    /// Someone answered a card (M29): every client's card closes saying who,
    /// and the pane's history and the audit log say so too.
    pub(super) fn record_answer(&mut self, pane: PaneId, by: &Driver, id: &str, how: &str, headline: &str) {
        info!(pane, who = by.who, how, "answered");
        let at_ms = now_ms();
        self.answered.insert(
            pane,
            arugula_proto::ask::Answered {
                id: id.to_owned(),
                how: how.to_owned(),
                who: by.who.clone(),
                name: by.name.clone(),
                at_ms,
                headline: headline.to_owned(),
            },
        );
        if let Some(p) = self.panes.get(&pane) {
            p.note(format!("{how}: {headline}"), by.name.clone(), HistoryKind::Answer);
        }
        self.config.acl.record(serde_json::json!({
            "at": at_ms, "by": by.who, "name": by.name, "action": "answer", "pane": pane, "how": how,
            "headline": headline,
        }));
        self.touch(pane);
    }

    /// The terminal answered a permission card first (M29): Claude Code
    /// never tells its hook about a "Yes", so its next step closes the card.
    pub(super) fn terminal_answered(&mut self, pane: PaneId, ask: &Ask, how: &str) {
        self.answered.insert(
            pane,
            arugula_proto::ask::Answered {
                id: ask.id.clone(),
                how: how.to_owned(),
                who: "terminal".into(),
                name: "the terminal".into(),
                at_ms: now_ms(),
                headline: ask.headline(),
            },
        );
    }

    /// One of Claude Code's hook events in a terminal (M29).
    /// The conversation Claude Code in a pane holds, from any of its hooks
    /// (#146): every hook's input names it.
    fn note_session(&mut self, pane: PaneId, hook: &serde_json::Value) {
        if !self.panes.contains_key(&pane) {
            return;
        }
        let kept = self.meta.get(&pane).and_then(|m| m.session.as_ref()).filter(|s| s.running);
        let sessions = self.config.sessions.clone();
        let Some(id) = top_level(hook, kept.map(|s| s.id.as_str()), |id| sessions.nested(id)) else { return };
        if !crate::resume::valid_id(id) {
            warn!(pane, "a hook gave a session id that isn't one; not keeping it");
            return;
        }
        let transcript = hook["transcript_path"].as_str().map(str::to_owned);
        let cwd = hook["cwd"].as_str().map(str::to_owned);
        self.set_session(pane, "claude", id, transcript, cwd);
    }

    pub(super) fn set_session(
        &mut self,
        pane: PaneId,
        agent: &str,
        id: &str,
        transcript: Option<String>,
        cwd: Option<String>,
    ) {
        let m = self.meta.entry(pane).or_default();
        let old = m.session.as_ref().filter(|s| s.agent == agent && s.id == id);
        let new = |a: Option<String>, b: Option<&String>| a.is_none() || a.as_ref() == b;
        // The same conversation, still known to be running: nothing new.
        if old.is_some_and(|s| {
            s.running && new(transcript.clone(), s.transcript.as_ref()) && new(cwd.clone(), s.cwd.as_ref())
        }) {
            return;
        }
        let transcript = transcript.or_else(|| old.and_then(|s| s.transcript.clone()));
        let cwd = cwd.or_else(|| old.and_then(|s| s.cwd.clone()));
        info!(pane, agent, session = id, "agent conversation");
        // Its hooks speak while it runs.
        m.session =
            Some(crate::store::PaneConversation { agent: agent.into(), id: id.into(), transcript, cwd, running: true });
        // A pane running Claude Code resumes it, unless someone said
        // otherwise.
        if !m.policy_set && m.policy == Policy::Shell {
            m.policy = Policy::Resume;
        }
        self.mark(pane);
        self.save_due.get_or_insert_with(|| Instant::now() + SAVE_DEBOUNCE);
    }

    /// One of Arugula's Claude Code hooks spoke from a terminal: its
    /// questions come to cards (`PaneInfo.unhooked` is false).
    pub(super) fn heard_hook(&mut self, pane: PaneId) {
        if self.panes.contains_key(&pane) && self.hooked.insert(pane) {
            // Kept with the queue (#630): a restart doesn't forget it.
            self.queued.changed();
            self.mark(pane);
        }
    }

    /// The Claude Code session the pane runs now, as its hooks named it.
    fn claude_session(&self, pane: PaneId) -> Option<String> {
        let s = self.meta.get(&pane)?.session.as_ref()?;
        (s.running && s.agent == "claude").then(|| s.id.clone())
    }

    /// Write `followups.json` if the queue changed (#630). A failure is
    /// logged: the queue in memory still holds.
    pub(super) fn save_followups(&mut self) {
        if !self.queued.take_dirty() {
            return;
        }
        let saved = self.queued.saved(&self.hooked);
        let path = self.store.root().join(FOLLOWUPS_FILE);
        let written = serde_json::to_vec(&saved)
            .map_err(std::io::Error::other)
            .and_then(|b| crate::store::write_atomic(&path, &b));
        if let Err(e) = written {
            warn!(error = %e, "can't keep the follow-up queue on disk");
        }
    }

    /// The queue `followups.json` kept (#630), once the panes are back.
    /// Tagged follow-ups of panes that are gone are told as dropped.
    pub(super) fn restore_followups(&mut self) {
        let path = self.store.root().join(FOLLOWUPS_FILE);
        let saved = match std::fs::read(&path) {
            Ok(b) => match serde_json::from_slice::<super::followups::Saved>(&b) {
                Ok(s) => s,
                Err(e) => {
                    warn!(error = %e, "followups.json is unreadable; starting with no follow-ups");
                    let _ = std::fs::rename(
                        &path,
                        self.store.root().join(format!("{FOLLOWUPS_FILE}.unreadable-{}", now_ms())),
                    );
                    return;
                }
            },
            Err(_) => return,
        };
        let hooked: Vec<PaneId> = saved.hooked.iter().copied().filter(|p| self.panes.contains_key(p)).collect();
        let panes = &self.panes;
        let (queue, gone) = super::followups::Queue::restore(saved, &|p| panes.contains_key(&p));
        self.queued = queue;
        self.hooked.extend(hooked);
        for (pane, tag) in gone {
            self.config.followups.turn(pane, &tag, super::Turn::Dropped(super::DropWhy::Exited));
        }
        let panes: Vec<PaneId> = self.panes.keys().copied().collect();
        for pane in panes {
            self.refresh_held(pane);
        }
        self.queued.changed();
        self.save_followups();
    }

    pub(super) fn hook(&mut self, pane: PaneId, hook: &serde_json::Value) {
        self.heard_hook(pane);
        self.note_session(pane, hook);
        if hook[arugula_proto::api::HOOK_MENTIONS_TOLD] == true {
            let kept = self.meta.get(&pane).and_then(|m| m.session.as_ref()).filter(|s| s.running);
            let sessions = self.config.sessions.clone();
            if let Some(id) = top_level(hook, kept.map(|s| s.id.as_str()), |id| sessions.nested(id)) {
                self.midturn_told.insert(pane, id.to_owned());
            }
        }
        let event = hook["hook_event_name"].as_str().unwrap_or_default();
        // #645: the tool it last ran, for a thread's strip. The name alone,
        // of the session's own calls and not a subagent's.
        if event == "PreToolUse"
            && hook["agent_id"].is_null()
            && let Some(tool) = hook["tool_name"].as_str()
        {
            self.last_tools.insert(pane, tool.to_owned());
        }
        let session = session_key(hook);
        let open = self
            .asks
            .get(&pane)
            .filter(|a| a.ask.kind == AskKind::Permission)
            .map(|a| a.ask.clone())
            .filter(|a| a.session.as_deref().is_some_and(|s| s.split('/').next() == session.split('/').next()));
        let close = match (event, &open) {
            ("PreToolUse", Some(a)) if a.session.as_deref() == Some(session.as_str()) => {
                if a.tool_call_id.is_none() && same_call(hook, a) {
                    // The card came first: this is its tool call.
                    if let Some(t) = self.asks.get_mut(&pane) {
                        t.ask.tool_call_id = hook["tool_use_id"].as_str().map(str::to_owned);
                    }
                    None
                } else if a.tool_call_id.as_deref() != hook["tool_use_id"].as_str() {
                    Some("closed")
                } else {
                    None
                }
            }
            ("PostToolUse" | "PostToolUseFailure", Some(a))
                if a.tool_call_id.is_some() && a.tool_call_id.as_deref() == hook["tool_use_id"].as_str()
                    || a.tool_call_id.is_none() && same_call(hook, a) =>
            {
                Some("allowed in the terminal")
            }
            ("Stop" | "UserPromptSubmit" | "SessionStart", Some(_)) => Some("closed"),
            _ => None,
        };
        // #888: a turn someone started, for `/api/events`.
        if event == "UserPromptSubmit" && self.panes.contains_key(&pane) {
            self.emit(Some(pane), EventKind::Prompted);
        }
        // Arugula #2022: a turn runs from its prompt or tool calls to its
        // `Stop` (or `StopFailure`), and takes what is queued meanwhile.
        match event {
            "UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure"
                if self.panes.contains_key(&pane) =>
            {
                self.turn_heard.insert(pane, (now_ms(), true));
            }
            "Stop" | "StopFailure" if self.panes.contains_key(&pane) => {
                self.turn_heard.insert(pane, (now_ms(), false));
            }
            _ => {}
        }
        // #540: the turn a tagged follow-up started ends with the pane's
        // `Stop`.
        if event == "Stop" {
            self.queued.stopped(pane, &*self.config.followups);
        }
        // Arugula #1822: or with `StopFailure`, on an API, auth or credit
        // error, which Claude Code fires instead.
        if event == "StopFailure" {
            self.queued.stop_failed(pane, &stop_failure(hook), &*self.config.followups);
        }
        if event == "PreToolUse" {
            let pre = self.pre.entry(pane).or_default();
            pre.push_back(hook.clone());
            while pre.len() > 16 {
                pre.pop_front();
            }
        }
        if let (Some(how), Some(a)) = (close, open)
            && let Some(t) = self.asks.remove(&pane)
        {
            info!(pane, id = a.id, event, "permission card closed: the terminal answered");
            let _ = t.reply.send((AskReply::Withdrawn, None));
            self.terminal_answered(pane, &a, how);
            self.after_ask(pane);
        }
    }

    /// `arugula inbox` waits for a follow-up: one queued goes now. A hook
    /// that `acks` gets it with an id, and it's kept until acked (#630).
    pub(super) fn wait_inbox(
        &mut self,
        pane: PaneId,
        acks: bool,
    ) -> Result<(u64, oneshot::Receiver<InboxReply>), String> {
        if !self.panes.contains_key(&pane) {
            return Err(format!("no terminal %{pane}"));
        }
        let (tx, rx) = oneshot::channel();
        let token = self.next_ask;
        self.next_ask += 1;
        let session = self.claude_session(pane);
        let hand = Hand { session: session.as_deref(), acks, now: now_ms() };
        if let Some((text, by, id)) = self.queued.take_for(pane, hand, &*self.config.followups) {
            let _ = tx.send(InboxReply::FollowUp { text, by, id });
            self.turn_heard.insert(pane, (now_ms(), true));
            self.emit(Some(pane), EventKind::Prompted);
            self.refresh_held(pane);
            return Ok((token, rx));
        }
        if let Some(old) = self.inbox.insert(pane, Waiter { token, reply: tx, acks }) {
            let _ = old.reply.send(InboxReply::Replaced);
        } else {
            self.touch(pane);
        }
        Ok((token, rx))
    }

    /// `arugula hook` on a tool call's end (#644): a tagged follow-up
    /// waiting for this pane goes in now, rather than at the end of the
    /// turn. Only into the pane's own conversation: not a subagent's tool
    /// call, which would take it to a conversation that ends with the
    /// subagent, and not a `claude -p` run inside the pane.
    pub(super) fn take_tagged(
        &mut self,
        pane: PaneId,
        hook: &serde_json::Value,
    ) -> Option<(String, Driver, Option<u64>)> {
        let kept = self.meta.get(&pane).and_then(|m| m.session.as_ref()).filter(|s| s.running);
        let sessions = self.config.sessions.clone();
        let id = top_level(hook, kept.map(|s| s.id.as_str()), |id| sessions.nested(id))?;
        // A session that started before it was told how these arrive could
        // read one as injected text: it keeps getting them between turns.
        if self.midturn_told.get(&pane).map(String::as_str) != Some(id) {
            return None;
        }
        let hand = Hand { session: Some(id), acks: hook[arugula_proto::api::HOOK_ACKS] == true, now: now_ms() };
        let taken = self.queued.take_tagged_for(pane, hand, &*self.config.followups)?;
        self.refresh_held(pane);
        self.touch(pane);
        Some(taken)
    }

    /// A follow-up for Claude Code in a terminal (M29), recorded as input
    /// from whoever sent it.
    pub(super) fn follow_up(
        &mut self,
        pane: PaneId,
        text: String,
        by: Driver,
        tag: Option<Tag>,
    ) -> Result<bool, String> {
        let Some(p) = self.panes.get(&pane) else { return Err(format!("no terminal %{pane}")) };
        let text = text.trim().to_owned();
        if text.is_empty() {
            return Err("an empty follow-up".into());
        }
        // The owner silenced this session (#579): no tagged follow-up comes
        // in, held or not. The binary routes around it; this is the backstop.
        if tag.is_some() && self.tagged_off.contains(&pane) {
            return Err(format!("%{pane}'s owner silenced teammates' follow-ups for this session"));
        }
        // A follow-up waits only for Claude Code's hooks (#630). A pane where
        // nothing could ever take one (a shell, Codex) refuses it at once,
        // rather than keep it for no one. Claude Code without its hooks
        // keeps it, held behind the card ([`refresh_held`](Self::refresh_held)).
        if !self.inbox.contains_key(&pane) && !self.hooked.contains(&pane) {
            let command = self.pane_info(p).command;
            let agent = command.as_deref().and_then(agent_in);
            if agent.as_deref() != Some("claude") {
                let runs = agent.map_or_else(|| "no agent".to_owned(), |a| a.to_owned());
                return Err(format!(
                    "%{pane} can't take follow-ups: they go to Claude Code through its hooks, and this pane runs {runs}"
                ));
            }
        }
        info!(pane, who = by.who, "follow-up");
        p.note(format!("follow-up: {text}"), by.name.clone(), HistoryKind::Answer);
        self.config.acl.record(serde_json::json!({
            "at": now_ms(), "by": by.who, "name": by.name, "action": "follow_up", "pane": pane, "text": text,
        }));
        // Kept for the session the pane runs now (#630).
        let entry = Entry { text, by, tag, session: self.claude_session(pane) };
        let now = match self.inbox.remove(&pane) {
            Some(w) => {
                let hand = Hand { session: entry.session.as_deref(), acks: w.acks, now: now_ms() };
                let (text, by, id) = self.queued.hand_now(pane, entry.clone(), hand);
                match w.reply.send(InboxReply::FollowUp { text, by, id }) {
                    Ok(()) => {
                        self.turn_heard.insert(pane, (now_ms(), true));
                        self.emit(Some(pane), EventKind::Prompted);
                        self.queued.started(pane, entry.tag, &*self.config.followups);
                        true
                    }
                    // The waiter went: it waits for the next one.
                    Err(_) => {
                        if let Some(id) = id {
                            self.queued.ack(pane, id);
                        }
                        self.queued.push_for(pane, entry);
                        false
                    }
                }
            }
            None => {
                if self.queued.full(pane, MAX_QUEUED) {
                    return Err("too many follow-ups waiting: is Claude Code's inbox hook set up?".into());
                }
                self.queued.push_for(pane, entry);
                false
            }
        };
        self.refresh_held(pane);
        self.touch(pane);
        Ok(now)
    }

    /// Whether nothing of Claude Code's hooks in this terminal would take
    /// a follow-up queued now (Arugula #2022): Claude Code runs there and
    /// none of its hooks was ever heard (`PaneInfo.unhooked`), or no `arugula
    /// inbox` waits and no turn runs to take it at a tool call or its end.
    /// Claude Code ends a waiter at its hook's timeout, so a session idle
    /// for longer has none until its next turn.
    pub(super) fn deaf(&self, p: &PaneHandle) -> bool {
        let info = self.pane_info(p);
        if info.unhooked {
            return true;
        }
        let claude = info.running && info.command.as_deref().and_then(agent_in).as_deref() == Some("claude");
        claude && !self.inbox.contains_key(&p.id) && !self.in_turn(p.id)
    }

    /// Whether a turn runs in `pane`'s Claude Code: one was heard less than
    /// [`TURN_QUIET_MS`] ago and hasn't stopped, or it waits on a card.
    /// Claude Code says nothing when a turn is interrupted, so a turn
    /// that's been quiet that long is taken as over.
    fn in_turn(&self, pane: PaneId) -> bool {
        self.asks.contains_key(&pane)
            || self.turn_heard.get(&pane).is_some_and(|(at, on)| *on && now_ms().saturating_sub(*at) < TURN_QUIET_MS)
    }

    /// Why a hooked session's follow-ups are held (Arugula #2022), for its
    /// card: nothing listens, and for how long it's been idle when known
    /// (not across a restart).
    fn no_listener(&self, pane: PaneId) -> String {
        match self.turn_heard.get(&pane) {
            Some((at, _)) => {
                format!("no listener on this session, idle for {}", super::human_took(now_ms().saturating_sub(*at)))
            }
            None => "no listener on this session".to_owned(),
        }
    }

    /// Keep the card for follow-ups held on `pane` true to its queue
    /// (#579). A tagged follow-up queued for a terminal whose hooks aren't
    /// listening ([`deaf`](Self::deaf)) is never typed: it waits behind a
    /// card ("deliver" types it, "dismiss" drops it). Once the hooks
    /// listen, the inbox hook takes it as for any session, and the card
    /// goes.
    pub(super) fn refresh_held(&mut self, pane: PaneId) {
        // Hooks that were heard but don't listen now: the card says so, as a
        // nudge, not a decision (Arugula #2022).
        let held = match self.panes.get(&pane) {
            Some(p) if self.deaf(p) => {
                let why = (!self.pane_info(p).unhooked).then(|| self.no_listener(pane));
                self.queued.held(pane).map(|(headline, n)| (headline, n, why))
            }
            _ => None,
        };
        match held {
            Some((headline, n, why)) => {
                let more = if n > 1 { format!(" (+{} more)", n - 1) } else { String::new() };
                let why = why.map(|w| format!(" ({w})")).unwrap_or_default();
                let mut reason = plain_reason(ReasonKind::Input, &format!("{headline}{more}{why}"));
                reason.actions = vec![Action::Deliver, Action::Dismiss];
                // The card holds whatever the screen says next: a session
                // mid-turn flips to working, and the follow-up is still held.
                if self.held.insert(pane, reason.clone()).is_none() {
                    let why = reason.headline.clone();
                    self.set_attention_with(pane, Attention::NeedsInput, &why, Some(reason));
                } else {
                    let state = self.attention.get(&pane).copied().unwrap_or_default();
                    self.emit(Some(pane), EventKind::Attention { state, reason: self.live_reason(pane) });
                    self.touch(pane);
                }
            }
            None => {
                if self.held.remove(&pane).is_none() {
                    return;
                }
                let stale = self.reasons.get(&pane).is_some_and(|r| r.actions.contains(&Action::Deliver));
                if stale && self.attention.get(&pane) == Some(&Attention::NeedsInput) {
                    self.set_attention(pane, Attention::Idle, "held follow-up gone");
                } else {
                    if stale {
                        self.reasons.remove(&pane);
                    }
                    let state = self.attention.get(&pane).copied().unwrap_or_default();
                    self.emit(Some(pane), EventKind::Attention { state, reason: self.live_reason(pane) });
                    self.touch(pane);
                }
            }
        }
    }
}

/// How long a turn may go without a hook before it's taken as over
/// (Arugula #2022): longer than Claude Code's longest tool call, 10 minutes
/// for Bash.
const TURN_QUIET_MS: u64 = 15 * 60 * 1000;

/// What a pane's agent raised on its person and waits on (Arugula #1464):
/// its cards. Not its to-dos (Arugula #2170): its agent goes on past one.
#[derive(Default)]
pub(super) struct Waits {
    /// Each open card: its id (`prp_…`), one line of it, and since
    /// when, oldest first.
    open: Vec<(String, String, u64)>,
    /// The owner dismissed what the pane showed: it shows again for the
    /// next one.
    pub(super) dismissed: bool,
}

impl Daemon {
    /// Pane `pane`'s agent raised card `id` on its person. False: no such
    /// pane.
    pub(super) fn waits_on(&mut self, pane: PaneId, id: String, what: String) -> bool {
        if !(self.panes.contains_key(&pane) || self.blocks.contains_key(&pane)) {
            return false;
        }
        let w = self.waits.entry(pane).or_default();
        if !w.open.iter().any(|(i, _, _)| *i == id) {
            w.open.push((id, what, now_ms()));
            w.dismissed = false;
        }
        self.refresh_waits(pane);
        true
    }

    /// Card `id` was answered or cancelled: whichever pane waited on it
    /// doesn't now.
    pub(super) fn waits_settled(&mut self, id: &str) {
        let mut settled = vec![];
        self.waits.retain(|pane, w| {
            let n = w.open.len();
            w.open.retain(|(i, _, _)| i != id);
            if w.open.len() != n {
                settled.push(*pane);
            }
            !w.open.is_empty()
        });
        for pane in settled {
            self.refresh_waits(pane);
        }
    }

    /// Why pane `pane` waits on its person, while it does and the owner
    /// hasn't dismissed it: the oldest card, and how many more.
    fn waits_reason(&self, pane: PaneId) -> Option<Reason> {
        let w = self.waits.get(&pane).filter(|w| !w.dismissed)?;
        let (_, what, since) = w.open.first()?;
        let more = if w.open.len() > 1 { format!(" (+{} more)", w.open.len() - 1) } else { String::new() };
        let mut r = plain_reason(ReasonKind::Input, &format!("Waits on you: {what}{more}"));
        r.since_ms = *since;
        r.bundle = Some(format!("{}{}", arugula_proto::WAITS_BUNDLE, self.project_of(pane)));
        Some(r)
    }

    /// The project a pane's asks bundle by: its block's, else its
    /// directory's.
    fn project_of(&self, pane: PaneId) -> String {
        let local = self.meta.get(&pane).and_then(|m| m.host).is_none();
        if let Some(b) = self.blocks.get(&pane) {
            let s = b.summary();
            return match s.project {
                Some(p) => p.root,
                None => project_key(s.cwd.as_deref(), local),
            };
        }
        let cwd =
            self.panes.get(&pane).and_then(|h| h.status().cwd.or_else(|| h.cwd().map(|c| c.display().to_string())));
        project_key(cwd.as_deref(), local)
    }

    /// Keep what pane `pane` shows true to what it waits on: shown while it
    /// would be idle or done, gone once nothing waits. A pane at work, or
    /// wanting you for something else, is left alone: it shows when that
    /// ends ([`Self::set_attention_as`]).
    fn refresh_waits(&mut self, pane: PaneId) {
        let state = self.attention.get(&pane).copied().unwrap_or_default();
        let shown = state == Attention::NeedsInput
            && self
                .reasons
                .get(&pane)
                .and_then(|r| r.bundle.as_deref())
                .is_some_and(|b| b.starts_with(arugula_proto::WAITS_BUNDLE));
        match self.waits_reason(pane) {
            Some(r) if shown => {
                self.reasons.insert(pane, r);
                self.emit(Some(pane), EventKind::Attention { state, reason: self.live_reason(pane) });
                self.touch(pane);
            }
            Some(r) if matches!(state, Attention::Idle | Attention::Done) => {
                let why = r.headline.clone();
                self.set_attention_as(pane, Attention::NeedsInput, &why, Some(r), false);
            }
            Some(_) => {}
            None if shown => self.set_attention(pane, Attention::Idle, "nothing waits on you now"),
            None => {}
        }
    }
}

#[cfg(feature = "labs")]
/// Whether a block's [`What::Update`](crate::pane::What::Update) changes
/// its pane's reason: only while the pane still needs input for a reason of
/// that kind. Dismissed (idle), or wanting you for something else, it's
/// left alone, and nothing is asked again.
pub(super) fn updates(attention: Option<Attention>, current: Option<&Reason>, new: &Reason) -> bool {
    attention == Some(Attention::NeedsInput) && current.is_some_and(|r| r.kind == new.kind)
}

/// What a card's owner may do (#699), each as the mux does it for its own.
impl super::CardsCx for Daemon {
    fn pane_of_pid(&self, pid: u32) -> Option<PaneId> {
        Daemon::pane_of_pid(self, pid)
    }

    fn pane_cwd(&self, pane: PaneId) -> Option<String> {
        self.panes.get(&pane).and_then(|h| h.status().cwd.or_else(|| h.cwd().map(|c| c.display().to_string())))
    }

    fn place(&self, pane: PaneId) -> Option<(arugula_core::SessionId, arugula_core::TabId)> {
        let tab = self.mux.tab_of(pane).ok()?;
        Some((self.mux.session_of_tab(tab).ok()?, tab))
    }

    fn card(&mut self, pane: PaneId, card: Option<(Reason, arugula_proto::DiffInfo)>) {
        self.card_changed(pane, card);
    }

    fn answered(&mut self, pane: PaneId, answered: arugula_proto::ask::Answered) {
        self.answered.insert(pane, answered);
    }

    fn record_answer(&mut self, pane: PaneId, by: &Driver, id: &str, how: &str, headline: &str) {
        Daemon::record_answer(self, pane, by, id, how, headline);
    }

    fn touch(&mut self, pane: PaneId) {
        Daemon::touch(self, pane);
    }

    fn sender(&self) -> tokio::sync::mpsc::UnboundedSender<super::Cmd> {
        self.tx.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{push_reason, stop_failure, top_level};

    #[test]
    fn a_stop_failure_says_the_error_the_pane_shows() {
        use serde_json::json;
        let hook = |v: serde_json::Value| {
            let mut h = json!({"hook_event_name": "StopFailure", "error": "billing_error"});
            h.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            h
        };
        let shown = hook(json!({"last_assistant_message": "Credit balance is too low", "error_details": "402"}));
        assert_eq!(stop_failure(&shown), "Credit balance is too low");
        assert_eq!(stop_failure(&hook(json!({"error_details": "402 Payment Required"}))), "402 Payment Required");
        assert_eq!(stop_failure(&hook(json!({"last_assistant_message": " "}))), "billing error");
        assert_eq!(stop_failure(&json!({"hook_event_name": "StopFailure"})), "its turn failed");
    }

    #[test]
    fn a_nested_run_in_the_pane_is_not_the_panes_conversation() {
        use serde_json::json;
        let nested = |id: &str| id == "inner";
        let hook = |id: &str| json!({"session_id": id, "hook_event_name": "PreToolUse"});
        // The first hook of the pane's own conversation, then of a `claude -p`
        // it started: the second is turned away, the first kept.
        assert_eq!(top_level(&hook("top"), None, nested), Some("top"));
        assert_eq!(top_level(&hook("inner"), Some("top"), nested), None);
        // The kept one isn't looked up again.
        assert_eq!(top_level(&hook("top"), Some("top"), |_| panic!("asked")), Some("top"));
        // A person's new conversation in the pane replaces it.
        assert_eq!(top_level(&hook("next"), Some("top"), nested), Some("next"));
        // A subagent's hook names the same session but isn't it.
        let sub = json!({"session_id": "top", "agent_id": "a1"});
        assert_eq!(top_level(&sub, None, nested), None);
    }

    /// What the daemon's `gate::reason` makes of these gates (kept in step by
    /// hand: the daemon's tests build the same one): the first gate, with how
    /// many more. Its `since_ms` is now, which nothing here reads.
    fn reason(gates: &[arugula_proto::Gate]) -> Option<arugula_proto::Reason> {
        use arugula_proto::{Action, GateSource, Reason, ReasonKind};
        let g = gates.first()?;
        let actions = match g.source {
            GateSource::Chant { .. } => vec![Action::Allow, Action::Expire, Action::Dismiss],
            GateSource::Point { .. } => vec![Action::Answer, Action::Dismiss],
            _ => vec![Action::Allow, Action::Dismiss],
        };
        let more = if gates.len() > 1 { format!(" (+{} more)", gates.len() - 1) } else { String::new() };
        Some(Reason {
            kind: ReasonKind::Gate,
            since_ms: crate::store::now_ms(),
            headline: format!("{}{more}", g.headline()),
            command: g.command.clone(),
            exit: None,
            duration_ms: None,
            bundle: Some(g.bundle()),
            ask: None,
            gate: Some(Box::new(g.clone())),
            diff: None,
            actions,
        })
    }

    #[cfg(feature = "labs")]
    #[test]
    fn an_update_says_more_only_while_the_reason_still_wants_you() {
        let gate = |why: bool| arugula_proto::Gate {
            member: "delivery".into(),
            op: "ship".into(),
            gate: "approve-ship".into(),
            env: None,
            since: Some("2026-10-07T00:00:00Z".into()),
            expires: None,
            approvals: 0,
            needed: 1,
            command: None,
            source: arugula_proto::GateSource::Chant { root: "/w".into(), dir: "/w/delivery".into(), machine: None },
            why: why.then(Default::default),
        };
        use super::updates;
        use arugula_proto::{Attention, ReasonKind};
        let was = reason(&[gate(false)]).unwrap();
        let more = reason(&[gate(true)]).unwrap();
        assert!(updates(Some(Attention::NeedsInput), Some(&was), &more));
        // Dismissed: idle, and it stays so.
        assert!(!updates(Some(Attention::Idle), Some(&was), &more));
        assert!(!updates(None, None, &more));
        // Wanting you for something else.
        let other = arugula_proto::Reason { kind: ReasonKind::Failed, ..was.clone() };
        assert!(!updates(Some(Attention::NeedsInput), Some(&other), &more));
    }

    #[test]
    fn a_gates_push_names_it_for_approve_and_expire() {
        let gate = arugula_proto::Gate {
            member: "delivery".into(),
            op: "ship".into(),
            gate: "approve-ship".into(),
            env: None,
            since: None,
            expires: None,
            approvals: 0,
            needed: 1,
            command: Some("chant approve ship approve-ship".into()),
            source: arugula_proto::GateSource::Chant { root: "/w".into(), dir: "/w/delivery".into(), machine: None },
            why: None,
        };
        let v = push_reason(&reason(&[gate]).unwrap());
        assert_eq!(v["kind"], "gate");
        assert_eq!(v["actions"], serde_json::json!(["allow", "expire", "dismiss"]));
        assert_eq!(v["gate"]["id"], "delivery/ship/approve-ship");
        assert_eq!(v["gate"]["title"], "delivery: ship waits at gate approve-ship");
        assert!(v["gate"].get("choices").is_none());
    }

    #[test]
    fn a_decision_points_push_brings_two_choices_to_answer_with() {
        use arugula_proto::{GateSource, workspace::PointChoice};
        let choice = |v: &str, l: &str| PointChoice { value: v.into(), label: l.into(), means: None };
        let mut q = arugula_proto::Gate {
            member: String::new(),
            op: "ship-skip".into(),
            gate: "ship-skip-1724faf3af79".into(),
            env: None,
            since: None,
            expires: None,
            approvals: 0,
            needed: 1,
            command: None,
            source: GateSource::Point {
                root: "/w".into(),
                machine: None,
                id: "ship-skip-1724faf3af79".into(),
                point: "ship-skip".into(),
                question: "May this release skip the human gate".into(),
                choices: vec![choice("true", "yes"), choice("false", "no")],
                proposed: None,
            },
            why: None,
        };
        let r = reason(std::slice::from_ref(&q)).unwrap();
        assert_eq!(super::push_title(arugula_proto::Attention::NeedsInput, Some(&r), true), "A decision waits on you");
        let v = push_reason(&r);
        assert_eq!(v["actions"], serde_json::json!(["answer", "dismiss"]));
        assert_eq!(v["gate"]["id"], "/ship-skip/ship-skip-1724faf3af79");
        assert_eq!(v["gate"]["title"], "May this release skip the human gate");
        assert_eq!(
            v["gate"]["choices"],
            serde_json::json!([{ "value": "true", "label": "yes" }, { "value": "false", "label": "no" }])
        );
        // Three are picked on the card.
        if let GateSource::Point { choices, .. } = &mut q.source {
            choices.push(choice("maybe", "maybe"));
        }
        assert!(push_reason(&reason(&[q]).unwrap())["gate"].get("choices").is_none());
    }

    /// Arugula #1432: an agent's finished turn is "Turn finished", and a
    /// finished turn or command is lighter; a failure or an ask isn't.
    #[test]
    fn a_finished_turn_is_lighter() {
        use arugula_proto::Attention;
        let done = super::plain_reason(super::ReasonKind::Done, "Claude finished its turn");
        assert_eq!(super::push_title(Attention::Done, Some(&done), true), "Turn finished");
        assert_eq!(super::push_title(Attention::Done, Some(&done), false), "Done", "a command's");
        assert_eq!(super::push_title(Attention::Done, None, true), "Turn finished");
        assert!(super::finished(Attention::Done, Some(&done)) && super::finished(Attention::Done, None));
        let failed = super::plain_reason(super::ReasonKind::Failed, "exited 1");
        assert_eq!(super::push_title(Attention::Done, Some(&failed), true), "Failed");
        assert!(!super::finished(Attention::Done, Some(&failed)));
        let ask = super::plain_reason(super::ReasonKind::Input, "Run the tests?");
        assert_eq!(super::push_title(Attention::NeedsInput, Some(&ask), true), "Needs you");
        assert!(!super::finished(Attention::NeedsInput, Some(&ask)) && !super::finished(Attention::NeedsInput, None));
    }
}
