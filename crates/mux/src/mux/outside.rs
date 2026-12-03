//! What the mux calls out to and must not name: notifications, the people
//! behind accounts, an agent's conversations, what a closed pane leaves
//! behind and the follow-ups it tagged, each a trait in `Config`, and the
//! cards that make a terminal wait (`PaneCards`), which `start` takes. The
//! binary hands the mux its implementations.

use crate::acl::Principal;
use arugula_proto::{DiffInfo, Driver, PaneId, Reason, ask::Answered};
use serde_json::Value;
use std::{any::Any, collections::HashMap, fmt::Debug, path::PathBuf, sync::Arc};
use tokio::sync::mpsc;

use super::Cmd;

/// Tell people a pane wants them, on their phones.
pub trait Notify: Send + Sync + Debug {
    /// Web Push first, to the subscriptions `to` picks (`web_extra` in the
    /// payload), then Arugula control (M21), to the same people (`extra`
    /// in the payload).
    fn notify(
        &self,
        pane: PaneId,
        title: &str,
        body: &str,
        web_extra: Option<Value>,
        extra: Option<Value>,
        to: &dyn Fn(&Principal) -> bool,
    );
}

/// Who else is on this daemon's team, through Arugula control.
pub trait People: Send + Sync + Debug {
    /// Whether this daemon is a team's (M19).
    fn is_team(&self) -> bool;
    /// Whether this daemon's own team has `account` as an owner.
    fn owns_here(&self, account: &str) -> bool;
    /// Everyone who gets in as the owner and isn't the owner's own
    /// account, named as themselves: the team's other owners (#386), and
    /// a hosted workspace's editors (native #705). What's said about them
    /// (that they read what the owner reads), not what they may do.
    fn as_owner(&self) -> Vec<Principal>;
    /// People who have a team role here, connected or not.
    fn team_people(&self) -> Vec<Principal>;
    /// Whether the team's roster is known here yet (a machine in no team
    /// knows it has none), so who of the team reads what can be said.
    fn roster_known(&self) -> bool {
        true
    }
    /// People kept out for now only because their team is locked: by
    /// principal id, with the team when it's one a session was shared with
    /// (`None`: this machine's own team). A lock is lifted, so what their
    /// team gives them they haven't lost, though they're refused it while
    /// it lasts.
    fn locked_out(&self) -> Vec<(String, Option<String>)> {
        Vec::new()
    }
}

/// The Claude Code conversations on this machine (#146).
pub trait Conversations: Send + Sync + Debug {
    /// The transcript of a conversation, by id or a unique prefix.
    fn transcript(&self, id: &str) -> Option<PathBuf>;
    /// The conversation each of our panes' Claude Code holds now, by pane,
    /// with its folder. `panes`: the processes of our panes, by pid.
    fn live(&self, panes: HashMap<u32, PaneId>) -> HashMap<PaneId, (String, Option<String>)>;
    /// The process of the pane a terminal multiplexer's client shows now
    /// (`tmux attach`: its active pane's shell), when `client` is one
    /// (#453): a pane's figures from Claude Code there stay while it's in
    /// front ([`crate::procinfo::in_front`]).
    fn through(&self, client: u32) -> Option<u32> {
        let _ = client;
        None
    }
    /// Whether a conversation was started by an SDK or `claude -p` run
    /// (inside a pane's Claude Code, #512), not by a person at its prompt.
    /// A hook from it says nothing of the pane's own conversation.
    fn nested(&self, id: &str) -> bool {
        let _ = id;
        false
    }
}

/// Something outside the mux that makes a terminal wait on you (#699): a
/// card of its own, shown in the pane and ordered with its other reasons.
/// It is held by the mux and runs on its task, so what it does comes in the
/// same order as everything else the task does. The binary's own type is
/// reached through [`as_any`](Self::as_any), by [`Api::Cards`].
///
/// [`Api::Cards`]: super::Api::Cards
pub trait PaneCards: Send + Debug {
    /// Whether this terminal's process is linked to it (`PaneInfo.claude_ide`).
    fn linked(&self, pane: PaneId) -> bool;
    /// Each tick of the mux task.
    fn tick(&mut self, cx: &mut dyn CardsCx);
    /// The binary's own type, for its calls.
    fn as_any(&mut self) -> &mut dyn Any;
}

/// A call on the cards, with what they may do to the mux (`Api::Cards`).
pub type CardsCall = Box<dyn FnOnce(&mut dyn PaneCards, &mut dyn CardsCx) + Send>;

/// What the owner of a card may do to the mux, on the mux task.
pub trait CardsCx {
    /// The terminal whose process is, or is above, `pid`.
    fn pane_of_pid(&self, pid: u32) -> Option<PaneId>;
    /// A terminal's working directory.
    fn pane_cwd(&self, pane: PaneId) -> Option<String>;
    /// Where a pane is: its session and its tab.
    fn place(&self, pane: PaneId) -> Option<(arugula_core::SessionId, arugula_core::TabId)>;
    /// This pane's card is now `card`, or gone: its reason and what it shows
    /// (`PaneInfo.diff`). Its attention follows.
    fn card(&mut self, pane: PaneId, card: Option<(Reason, DiffInfo)>);
    /// The terminal answered the card first.
    fn answered(&mut self, pane: PaneId, answered: Answered);
    /// Someone answered the card: every client's card closes saying who, and
    /// the pane's history and the audit log say so too.
    fn record_answer(&mut self, pane: PaneId, by: &Driver, id: &str, how: &str, headline: &str);
    /// The pane's details changed.
    fn touch(&mut self, pane: PaneId);
    /// The mux task's inbox, to call it again later.
    fn sender(&self) -> mpsc::UnboundedSender<Cmd>;
}

/// A pane closed for good.
pub trait PaneGone: Send + Sync + Debug {
    /// Remove its uploads.
    fn forget(&self, pane: PaneId);
    /// Remove its uploads on the machine it ran on, if that machine stays.
    fn forget_on(&self, provider: Arc<dyn crate::provider::Provider>, sprite: String, pane: PaneId);
}

/// What happens here, for whoever counts it (the daemon's telemetry, M101):
/// told as it happens, on the mux task, so it must not block.
pub trait Usage: Send + Sync + Debug {
    /// A new terminal opened (not one restored), on a machine that isn't
    /// this host or not; `open` terminals are open now.
    fn pane_opened(&self, on_machine: bool, open: usize);
    /// A new block that isn't a terminal was made (not one restored), from
    /// `config`.
    fn block_opened(&self, kind: arugula_proto::BlockType, config: &Value);
}

/// What the binary pins to a follow-up it wants told about (#675): its own
/// words, serialized, which the mux never reads and gives back as they
/// came in every report ([`Followups::turn`]); and what the card says while
/// the follow-up is held for a session with no hooks (#579). A follow-up
/// without a tag (a person's) is told of to no one, and never held.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tag {
    /// The binary's own, opaque here.
    pub data: String,
    /// The held card's headline. Empty for one that is never held.
    pub card: String,
}

/// Where the turn that took a tagged follow-up is (#540).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Claude Code took the follow-up: its turn has started.
    Started,
    /// That turn ended: the pane's next `Stop` hook.
    Ended,
    /// The follow-up never got a turn, or its turn was cut off (#613).
    Dropped(DropWhy),
}

/// Why a tagged follow-up was dropped (#613).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropWhy {
    /// The person pressed stop while it waited in the queue.
    Stopped,
    /// The session's process ended in the middle of its turn.
    Exited,
}

/// What the mux tells, and asks, of the follow-ups the binary tagged
/// (#675). Told as it happens, on the mux task, so it must not block.
pub trait Followups: Send + Sync + Debug {
    /// Where the turn that took the follow-up tagged `tag` is.
    fn turn(&self, pane: PaneId, tag: &Tag, turn: Turn);
    /// The turn that took the follow-ups tagged `tags` ended on an error
    /// (Arugula #1822): an API, auth or credit error, in Claude Code's or
    /// the agent's words (`why`). Told after their [`Turn::Ended`], once
    /// for a streak of failed turns: the pane's next turn that ends well
    /// starts a new one. `tags` is never empty.
    fn failed(&self, pane: PaneId, tags: &[Tag], why: &str) {
        let _ = (pane, tags, why);
    }
    /// Whether the follow-up tagged `next` goes in with the ones tagged
    /// `tags` (oldest first), as one (#580): the text for all of them, or
    /// `None` when it waits for a take of its own. What makes them one, and
    /// the words, are the binary's. `tags` is never empty.
    fn joined(&self, tags: &[Tag], next: &Tag) -> Option<String> {
        let _ = (tags, next);
        None
    }
}
