//! A place's layout (Arugula #1496; the design lift's §3.12): the tabs and
//! panes a person and their agents arranged on a place, one record per
//! person per place, kept on the platform so it follows them across
//! machines. A place is a board (`board:brd_…`) or a project's Overview
//! (`overview:prj_…`).
//!
//! - **Tabs and panes.** The first tab, [`HOME_TAB`], is the place's own:
//!   its default panes (a board's lane groups, the Overview's Boards;
//!   Running is the Overview's footer, Arugula #1626) are the client's to draw, and the record keeps only what
//!   differs from them: the panes opened beside them, the defaults closed
//!   ([`PlaceLayout::closed_defaults`]) and sized. Every other tab was
//!   opened by someone.
//! - **Who owns what.** An agent only rearranges a pane an agent opened and
//!   the person hasn't touched (moved, resized, maximised). At most
//!   [`AGENT_PANES`] untouched agent panes a tab: a fourth closes the oldest
//!   ([`LayoutChanged::closed`]); a for_you tab agents opened holds up to
//!   [`PANES_MAX`], so a lead and its agents fit in one. The limit binds
//!   agents, not the person. A
//!   default pane the person closed stays closed until Reset; an agent may
//!   show a pane in place of an open one for a while
//!   ([`Pane::in_place_of`]), and closing that pane puts it back.
//! - **Beside or for you.** [`Intent::Beside`] puts a pane in the home tab,
//!   part of the conversation now. [`Intent::ForYou`] opens a tab for
//!   something waiting on the person (a prompt, a Doc to review, a PR to
//!   approve), and the Inbox gets a row pointing at it
//!   ([`crate::projects::InboxSubject::tab`]). A pane shown `beside` one in
//!   another tab joins that tab, with either intent (Arugula #1747). The record has no current
//!   tab: which tab is showing is the page's, so nothing an agent does
//!   switches the person there.
//! - **Changed.** While the home tab differs from the default,
//!   [`PlaceLayout::changed`] says who changed it last and when (the
//!   header's "changed by … · Reset"); Reset puts the defaults back and
//!   sends what was opened there to [`PlaceLayout::closed`].
//! - **Arranged.** Each tab keeps a split tree ([`Tab::root`], [`tree`];
//!   Arugula #1589), as Machines' tabs do: rows and columns of its panes
//!   and, in the home tab, the defaults by name, each with a weight. The
//!   person drags a pane to any edge of another ([`LayoutChange::Place`])
//!   and its dividers ([`LayoutChange::Weights`]); an agent places only its
//!   own untouched panes, around the person's. A record from before it has
//!   none: its panes read as one row after the defaults.
//! - **Live.** Each change is [`crate::chat::ChatLive::Layout`], to that
//!   person only.
//! - **Offline.** A pane whose source is on a machine ([`Pane::machine`])
//!   keeps the state it was last shown with; a read marks it
//!   [`Pane::offline`] while the machine isn't connected.
//! - **A prompt** is a blocked agent's pending permission or question on a
//!   machine (`ref` its pane, `%N`), answered in place from the machine.
//!   Once that pane no longer waits, its prompt pane closes, and its tab
//!   with it when that was all the tab held.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use tree::{Dir, Edge, Node};

/// `GET`: the reader's layout of `place` ([`PlaceLayout`]; a place they
/// never changed answers its default, `rev` 0). `POST` [`LayoutChange`]:
/// change it, answered [`LayoutChanged`].
pub const LAYOUT: &str = "/api/layouts/{place}";
/// The same, for a machine's agent, on its owner's layout. A change needs
/// the machine's `boards.write` grant over the place's project.
pub const AGENT_LAYOUT: &str = "/api/daemon/layouts/{place}";

/// [`AGENT_LAYOUT`] for `place`.
pub fn agent_layout(place: &str) -> String {
    format!("/api/daemon/layouts/{place}")
}

/// `GET`: the reader's layout prefs ([`LayoutPrefs`]; none kept answers
/// each off). `PUT` [`LayoutPrefs`]: keep them, answered what's kept. A
/// key not in [`PREFS`] is refused (400).
pub const LAYOUT_PREFS: &str = "/api/layout-prefs";
/// `GET`: the machine's owner's [`LayoutPrefs`], for their agents.
pub const AGENT_LAYOUT_PREFS: &str = "/api/daemon/layout-prefs";

/// The Layout sheet's sentences (Arugula #1531; plan §3.10): each a key a
/// person turns on or off, and the words they and their agents read. The
/// agents follow them when they show something on a place; the server
/// doesn't.
pub const PREFS: &[(&str, &str)] = &[("docs_as_tabs", "Docs open as tabs"), ("previews_as_tabs", "Previews as tabs")];

/// A person's layout prefs: each of [`PREFS`]' keys on or off; a key left
/// out is off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LayoutPrefs {
    #[serde(default)]
    pub prefs: BTreeMap<String, bool>,
}

impl LayoutPrefs {
    /// The words of the prefs that are on, in [`PREFS`]' order.
    pub fn on(&self) -> Vec<&'static str> {
        PREFS.iter().filter(|(k, _)| self.prefs.get(*k) == Some(&true)).map(|(_, w)| *w).collect()
    }
}

/// The place's own tab, always first.
pub const HOME_TAB: &str = "home";
/// The most untouched agent panes a tab holds.
pub const AGENT_PANES: usize = 3;
/// The most tabs a layout holds, the home tab with them.
pub const TABS_MAX: usize = 8;
/// The most panes a tab holds.
pub const PANES_MAX: usize = 12;
/// The most panes [`PlaceLayout::closed`] keeps.
pub const CLOSED_MAX: usize = 20;
/// The longest title or state line, in characters.
pub const TITLE_MAX: usize = 200;
/// The longest `ref`, in characters.
pub const REF_MAX: usize = 400;
/// The most boards [`PlaceLayout::pinned`] keeps.
pub const PINNED_MAX: usize = 20;

/// What a place is, as its path names it: `board:brd_…` or
/// `overview:prj_…`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Board(String),
    Overview(String),
}

impl Place {
    /// `board:brd_…` or `overview:prj_…`; `None` for anything else.
    pub fn parse(s: &str) -> Option<Place> {
        let (kind, id) = s.split_once(':')?;
        let ok = |prefix: &str| {
            id.strip_prefix(prefix)
                .is_some_and(|r| !r.is_empty() && r.len() <= 60 && r.bytes().all(|b| b.is_ascii_alphanumeric()))
        };
        match kind {
            "board" if ok("brd_") => Some(Place::Board(id.into())),
            "overview" if ok("prj_") => Some(Place::Overview(id.into())),
            _ => None,
        }
    }
}

impl std::fmt::Display for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Place::Board(id) => write!(f, "board:{id}"),
            Place::Overview(id) => write!(f, "overview:{id}"),
        }
    }
}

/// What a pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutPaneKind"))]
#[cfg_attr(feature = "schema", schemars(transform = crate::open_enum))]
#[serde(rename_all = "snake_case")]
pub enum PaneKind {
    /// A Doc (`ref` its id).
    Doc,
    /// A pull request (`ref` `owner/repo#N`).
    Pr,
    /// A preview of something served (`ref` its URL or port).
    Preview,
    /// A run (`ref` `run_…`).
    Run,
    /// A terminal or agent pane on a machine (`ref` `%N`).
    Terminal,
    /// An issue's card (`ref` `iss_…`).
    Card,
    /// A blocked agent's permission or question (`ref` its pane, `%N`).
    Prompt,
    /// A chat room: a channel, a DM or an object's thread (`ref` its
    /// room's id; Arugula #1522, #1602).
    Room,
    /// A board (`ref` `brd_…`; Arugula #1602).
    Board,
    /// A mirrored issue (`ref` `owner/repo#N`; Arugula #1602). A native
    /// issue is a [`PaneKind::Card`].
    Issue,
    /// The Inbox, filtered (`ref` an [`InboxFilter`], `all` for all of it;
    /// Arugula #1648).
    Inbox,
    /// A block on a machine (`ref` its pane, `%N`, with `machine`), drawn
    /// by its own kind's view, as on the machine (Arugula #1799). Which
    /// block kinds a place shows this way is their `KINDS` row's `place`.
    Block,
    /// A kind this side doesn't know yet.
    #[serde(other)]
    Other,
}

impl PaneKind {
    /// Its `ref` is a pane on its machine, `%N`: a terminal, a prompt or a
    /// block, drawn live from that machine.
    pub fn is_machine_pane(self) -> bool {
        matches!(self, PaneKind::Terminal | PaneKind::Prompt | PaneKind::Block)
    }
}

/// The words an Inbox pane's filter may use for what an item is about
/// (Arugula #1648): each is one of the Inbox's kinds ([`REASONS`] pairs
/// them), except `done`, which asks for the items marked done.
pub const REASONS: [(&str, &str); 6] = [
    ("review_requested", "review_request"),
    ("checks_failed", "checks_failed"),
    ("changes_requested", "changes_requested"),
    ("mentioned", "mention"),
    ("assigned", "assigned"),
    ("done", ""),
];

/// An Inbox pane's `ref`: space-separated words, `review_requested`,
/// `checks_failed`, `changes_requested`, `mentioned`, `assigned`, `done`,
/// `project:prj_…` and `repo:OWNER/NAME`. Words of one kind are alternatives
/// (any of them); different kinds all must hold. `all`, alone, is the whole Inbox: the
/// empty filter, which is said as `all` (a pane's `ref` is never empty).
/// The web reads the same rules (`web/src/shared/inbox-filter.ts`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InboxFilter {
    /// Reason words, as written ([`REASONS`]), in the order given.
    pub reasons: Vec<String>,
    /// Project ids (`prj_…`).
    pub projects: Vec<String>,
    /// Repos, `OWNER/NAME`.
    pub repos: Vec<String>,
}

impl InboxFilter {
    /// What a word may be, for an error.
    pub fn words() -> String {
        let reasons: Vec<&str> = REASONS.iter().map(|(w, _)| *w).collect();
        format!("{}, project:prj_…, repo:OWNER/NAME, or all (alone)", reasons.join(", "))
    }

    /// The filter `s` says; an unknown word is refused, naming the valid ones.
    pub fn parse(s: &str) -> Result<InboxFilter, String> {
        let mut f = InboxFilter::default();
        let all = s.split_whitespace().any(|w| w == "all");
        if all && s.split_whitespace().count() > 1 {
            return Err(format!("\"all\" is the whole Inbox, so it stands alone: use it alone, or {}", Self::words()));
        }
        for w in s.split_whitespace().filter(|w| *w != "all") {
            let (list, word) = if let Some(id) = w.strip_prefix("project:") {
                let ok = id
                    .strip_prefix("prj_")
                    .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_alphanumeric()));
                (ok.then_some(&mut f.projects), id)
            } else if let Some(repo) = w.strip_prefix("repo:") {
                let name = |p: &str| {
                    !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
                };
                let ok = repo.split_once('/').is_some_and(|(o, n)| name(o) && name(n) && !n.contains('/'));
                (ok.then_some(&mut f.repos), repo)
            } else if REASONS.iter().any(|(r, _)| *r == w) {
                (Some(&mut f.reasons), w)
            } else {
                (None, w)
            };
            let Some(list) = list else {
                return Err(format!("{w:?} isn't an Inbox filter word: use {}", Self::words()));
            };
            if !list.iter().any(|x| x == word) {
                list.push(word.to_owned());
            }
        }
        Ok(f)
    }

    /// Whether an item passes: its kind, whether it's done, its project and
    /// its repo (`None` where it has none; such an item fails a repo word).
    pub fn matches(&self, kind: &str, done: bool, project: Option<&str>, repo: Option<&str>) -> bool {
        let asks_done = self.reasons.iter().any(|r| r == "done");
        // A done item shows only when asked for.
        let reason = if done {
            asks_done
        } else {
            self.reasons.is_empty()
                || REASONS.iter().any(|(w, k)| *k == kind && !k.is_empty() && self.reasons.iter().any(|r| r == w))
        };
        reason
            && (self.projects.is_empty() || project.is_some_and(|p| self.projects.iter().any(|x| x == p)))
            && (self.repos.is_empty() || repo.is_some_and(|r| self.repos.iter().any(|x| x.eq_ignore_ascii_case(r))))
    }
}

impl std::fmt::Display for InboxFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let words = self
            .reasons
            .iter()
            .cloned()
            .chain(self.projects.iter().map(|p| format!("project:{p}")))
            .chain(self.repos.iter().map(|r| format!("repo:{r}")))
            .collect::<Vec<_>>();
        if words.is_empty() { f.write_str("all") } else { f.write_str(&words.join(" ")) }
    }
}

/// Where a shown pane goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutIntent"))]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    /// Beside the place's own panes: part of the conversation now.
    #[default]
    Beside,
    /// A tab of its own, waiting on the person, with an Inbox row pointing
    /// at it. Never switched to.
    ForYou,
}

/// Who opened or changed something: a person, or (with `machine`) an agent
/// on that machine acting for them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutBy"))]
pub struct By {
    pub account: String,
    /// The agent's machine; `None` for the person.
    #[serde(default)]
    pub machine: Option<String>,
}

impl By {
    pub fn is_agent(&self) -> bool {
        self.machine.is_some()
    }
}

/// One pane of a tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutPane"))]
pub struct Pane {
    /// `pan_…`.
    pub id: String,
    pub kind: PaneKind,
    /// What it shows, by its kind ([`PaneKind`]).
    #[serde(rename = "ref")]
    #[cfg_attr(feature = "ts", ts(rename = "ref"))]
    pub target: String,
    pub title: String,
    /// The machine its source is on (a terminal, a preview, a prompt, a block).
    #[serde(default)]
    pub machine: Option<String>,
    /// Its last state, one line, as it was last shown: what a page shows
    /// while `machine` is offline.
    #[serde(default)]
    pub state: Option<String>,
    pub opened_by: By,
    /// When it was opened (ms).
    pub opened_at: u64,
    /// The person moved, resized or maximised it: it's theirs now, and no
    /// agent moves or closes it.
    #[serde(default)]
    pub touched: bool,
    /// The default pane it stands in place of (its name), for a while.
    #[serde(default)]
    pub in_place_of: Option<String>,
    /// Its share of the tab's width, in thousandths; `None` for an even
    /// share.
    #[serde(default)]
    pub size: Option<u32>,
    /// Answered by a read, never kept: `machine` isn't connected, so this
    /// is its last state.
    #[serde(default)]
    pub offline: bool,
}

/// One tab of a place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutTab"))]
pub struct Tab {
    /// [`HOME_TAB`], or `tab_…`.
    pub id: String,
    /// Empty for the home tab, which is the place's.
    pub title: String,
    /// Who opened it; the person for the home tab.
    pub opened_by: By,
    pub opened_at: u64,
    /// It waits on the person ([`Intent::ForYou`]): the Inbox has a row
    /// pointing at it until it closes or they look at it
    /// ([`LayoutChange::Seen`]).
    #[serde(default)]
    pub for_you: bool,
    /// Its opened panes, in order. The home tab's defaults aren't here.
    pub panes: Vec<Pane>,
    /// How its panes sit (Arugula #1589): leaves are `panes`' ids and, in
    /// the home tab, default panes by name. A default the tree lacks sits
    /// on its left; `None` (a record from before it) reads as one row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub root: Option<Node>,
}

/// Who changed the home tab last, and when (ms).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutChangedBy"))]
pub struct Changed {
    pub by: By,
    pub at: u64,
}

/// A person's layout of a place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PlaceLayout {
    pub place: String,
    /// Counts changes: a page drops a [`crate::chat::ChatLive::Layout`] at
    /// or below the rev it has.
    pub rev: u64,
    /// The home tab first.
    pub tabs: Vec<Tab>,
    /// The home tab's default panes the person closed, by name, until
    /// Reset.
    #[serde(default)]
    pub closed_defaults: Vec<String>,
    /// The home tab's default panes the person sized, by name, in
    /// thousandths.
    #[serde(default)]
    pub default_sizes: BTreeMap<String, u32>,
    /// What was closed, newest first, at most [`CLOSED_MAX`]: the closed
    /// list, which Reopen takes from.
    #[serde(default)]
    pub closed: Vec<Pane>,
    /// While the home tab differs from the default: who changed it last.
    #[serde(default)]
    pub changed: Option<Changed>,
    /// An Overview's boards the person pinned (`brd_…`, Arugula #1607),
    /// oldest first, at most [`PINNED_MAX`]: its Boards pane keeps them in
    /// view whatever they're doing. `None` from a server before it, and
    /// for a place that isn't an Overview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pinned: Option<Vec<String>>,
}

/// A pane to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutNewPane"))]
pub struct NewPane {
    pub kind: PaneKind,
    #[serde(rename = "ref")]
    #[cfg_attr(feature = "ts", ts(rename = "ref"))]
    pub target: String,
    pub title: String,
    #[serde(default)]
    pub machine: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
}

/// `POST` [`LAYOUT`] (or [`AGENT_LAYOUT`]): one change. An agent may only
/// show, and close or move a pane an agent opened that the person hasn't
/// touched; the rest is the person's (403).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LayoutChange {
    /// Show a pane: beside the place's panes, or a tab for the person. A
    /// pane of the same kind and `ref` that's open already is shown again
    /// with the new title and state (and, for `for_you`, moved to a tab of
    /// its own if an agent's and untouched). `tab`: the person's choice of
    /// tab (`+ pane`); `in_place_of`: a default pane's name. `beside`
    /// (Arugula #1589): a pane or default to put it beside, at `edge`
    /// (default right); an agent's goes beside the person's only when it
    /// names one, and else with its own.
    Show {
        pane: NewPane,
        #[serde(default)]
        intent: Intent,
        #[serde(default)]
        tab: Option<String>,
        #[serde(default)]
        in_place_of: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        beside: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        edge: Option<Edge>,
    },
    /// Put a pane (or a default, by name) at `edge` of `target`, a pane or
    /// default in any tab: it moves to that tab, and `center` swaps the
    /// two (Arugula #1589). The person's drag; it touches the pane.
    Place { pane: String, target: String, edge: Edge },
    /// Set the weights of a split in tab `tab`, in thousandths: a divider
    /// dragged. `panes` names the split by the first pane (or default) of
    /// each of its children, in order. The panes whose share changed are
    /// touched.
    Weights { tab: String, panes: Vec<String>, weights: Vec<u32> },
    /// Retitle a tab other than home.
    RenameTab { tab: String, title: String },
    /// Move a tab other than home to `index` (1 or more: home stays first).
    MoveTab { tab: String, index: u32 },
    /// Move a pane to `tab` (`None`: a new tab of its own) at `index`
    /// (`None`: last).
    Move {
        pane: String,
        #[serde(default)]
        tab: Option<String>,
        #[serde(default)]
        index: Option<u32>,
    },
    /// Size a pane, or a default pane by name, in thousandths.
    Resize { pane: String, size: u32 },
    /// The person maximised a pane: it's theirs now.
    Maximise { pane: String },
    /// Close a pane, or a default pane by name.
    Close { pane: String },
    /// Close a tab and its panes; never the home tab.
    CloseTab { tab: String },
    /// The person looked at a tab that waited on them ([`Tab::for_you`]):
    /// they opened its Needs you row, its Doc or the tab itself (Arugula
    /// #1680). It waits no more, so its Inbox item goes; the tab and its
    /// panes stay. A tab that doesn't wait changes nothing. The person's
    /// own: an agent's is refused (403).
    Seen { tab: String },
    /// Open a pane from the closed list again, where it was.
    Reopen { pane: String },
    /// Put the home tab back to its default: its closed defaults open,
    /// their sizes even, and what was opened there to the closed list.
    /// Pins stay.
    Reset {},
    /// Show `pane` with another `ref` (`target`), in place (Arugula #1648):
    /// an Inbox pane's filter edited. It keeps its id, tab, position, size
    /// and touched state, and its title. The person's own or an agent's
    /// untouched one, as for [`LayoutChange::Close`]. Refused (400) when
    /// `target` isn't a good ref for the pane's kind (an [`InboxFilter`]
    /// for an Inbox pane; only that kind retargets) or a pane of the same
    /// kind and `ref` is on its tab already (409). It counts in `rev`, and
    /// in the home tab it's a change to its panes (`changed`).
    Retarget { pane: String, target: String },
    /// Pin a board on an Overview, or unpin it (Arugula #1607). The
    /// person's own: an agent's is refused (403), and so is one on a place
    /// that isn't an Overview (400). A board pinned already, or not pinned,
    /// changes nothing; a pin past [`PINNED_MAX`] is refused (400). It
    /// counts in `rev` but isn't a change to the home tab's panes, so it
    /// leaves `changed` as it was.
    Pin { board: String, on: bool },
}

/// What a change answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LayoutChanged {
    pub layout: PlaceLayout,
    /// The pane shown or reopened, and the tab it's in.
    #[serde(default)]
    pub pane: Option<String>,
    #[serde(default)]
    pub tab: Option<String>,
    /// Panes the change closed to make room: the oldest untouched agent
    /// pane past [`AGENT_PANES`].
    #[serde(default)]
    pub closed: Vec<Pane>,
    /// The person's layout prefs (Arugula #1531), for the agent to follow:
    /// [`LayoutPrefs::on`]. `None` from a server before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub prefs: Option<LayoutPrefs>,
}

pub mod tree {
    //! A tab's split tree (Arugula #1589): how its panes sit, as Machines'
    //! panes do (`arugula_core::tree`). Leaves are a tab's panes (`pan_…`) or,
    //! in the home tab, the place's default panes by name (`lanes`, `boards`).
    //! A split lays its children out in a row (side by side) or a column
    //! (stacked), each with a weight in thousandths of the split.
    //!
    //! The tree is kept normal: every split has at least two children, the
    //! weights are positive and sum to [`WHOLE`], and no split has a child
    //! split in its own direction (that child's children are pulled up into
    //! it). [`reconcile`] keeps it in step with the tab's panes: a pane the
    //! tree lacks goes on the right, a leaf nothing holds goes.

    use serde::{Deserialize, Serialize};

    /// The weights of a split's children sum to this.
    pub const WHOLE: u32 = 1000;

    /// How a split lays out its children.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutDir"))]
    #[cfg_attr(feature = "schema", schemars(rename = "LayoutDir"))]
    #[serde(rename_all = "snake_case")]
    pub enum Dir {
        /// Side by side, left to right.
        Row,
        /// Stacked, top to bottom.
        Column,
    }

    /// Where a pane goes beside another.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutEdge"))]
    #[cfg_attr(feature = "schema", schemars(rename = "LayoutEdge"))]
    #[serde(rename_all = "snake_case")]
    pub enum Edge {
        Left,
        Right,
        Top,
        Bottom,
        /// In its place: the two swap.
        Center,
    }

    impl Edge {
        /// The direction of the split it makes; `None` for a swap.
        pub fn dir(self) -> Option<Dir> {
            match self {
                Edge::Left | Edge::Right => Some(Dir::Row),
                Edge::Top | Edge::Bottom => Some(Dir::Column),
                Edge::Center => None,
            }
        }

        fn after(self) -> bool {
            matches!(self, Edge::Right | Edge::Bottom)
        }
    }

    /// A tab's tree, or a part of it.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutNode"))]
    #[cfg_attr(feature = "schema", schemars(rename = "LayoutNode"))]
    #[serde(tag = "type", rename_all = "snake_case")]
    pub enum Node {
        /// A pane (`pan_…`), or a default pane by name.
        Pane {
            pane: String,
        },
        Split {
            dir: Dir,
            children: Vec<Child>,
        },
    }

    /// One child of a split.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "LayoutChild"))]
    #[cfg_attr(feature = "schema", schemars(rename = "LayoutChild"))]
    pub struct Child {
        /// Its share of the split, in thousandths.
        pub weight: u32,
        pub node: Node,
    }

    impl Node {
        pub fn pane(id: impl Into<String>) -> Node {
            Node::Pane { pane: id.into() }
        }

        /// Its panes, in reading order.
        pub fn leaves(&self) -> Vec<&str> {
            let mut out = vec![];
            self.collect(&mut out);
            out
        }

        fn collect<'a>(&'a self, out: &mut Vec<&'a str>) {
            match self {
                Node::Pane { pane } => out.push(pane),
                Node::Split { children, .. } => children.iter().for_each(|c| c.node.collect(out)),
            }
        }

        pub fn contains(&self, id: &str) -> bool {
            match self {
                Node::Pane { pane } => pane == id,
                Node::Split { children, .. } => children.iter().any(|c| c.node.contains(id)),
            }
        }

        /// The tree without pane `id`, or `None` if nothing is left.
        pub fn remove(self, id: &str) -> Option<Node> {
            self.retain(&|p| p != id)
        }

        /// The tree with only the panes `keep` keeps (the first of a pane
        /// that's there twice), or `None` if nothing is left.
        pub fn retain(self, keep: &dyn Fn(&str) -> bool) -> Option<Node> {
            let mut seen = std::collections::BTreeSet::new();
            let mut node = self.retain_inner(&|p| keep(p), &mut seen)?;
            node.normalise();
            Some(node)
        }

        fn retain_inner(
            self,
            keep: &dyn Fn(&str) -> bool,
            seen: &mut std::collections::BTreeSet<String>,
        ) -> Option<Node> {
            match self {
                Node::Pane { pane } => (keep(&pane) && seen.insert(pane.clone())).then_some(Node::Pane { pane }),
                Node::Split { dir, children } => {
                    let mut children: Vec<Child> = children
                        .into_iter()
                        .filter_map(|c| c.node.retain_inner(keep, seen).map(|node| Child { weight: c.weight, node }))
                        .collect();
                    match children.len() {
                        0 => None,
                        1 => Some(children.pop().unwrap().node),
                        _ => Some(Node::Split { dir, children }),
                    }
                }
            }
        }

        /// Puts pane `id` beside `target`, on the side `edge` names; a
        /// [`Edge::Center`] swaps them, `id` being in the tree already. Whether
        /// `target` was there (and, for a swap, `id`).
        pub fn insert(&mut self, id: &str, target: &str, edge: Edge) -> bool {
            let Some(dir) = edge.dir() else { return self.swap(id, target) };
            if id == target || !self.contains(target) {
                return false;
            }
            let mut node = Some(Node::pane(id));
            let done = self.insert_inner(target, dir, edge.after(), &mut node);
            self.normalise();
            done
        }

        fn insert_inner(&mut self, target: &str, dir: Dir, after: bool, node: &mut Option<Node>) -> bool {
            match self {
                Node::Pane { pane } if pane == target => {
                    let old = std::mem::replace(self, Node::pane(""));
                    let new = node.take().expect("inserted once");
                    let (a, b) = if after { (old, new) } else { (new, old) };
                    let half = WHOLE / 2;
                    *self = Node::Split {
                        dir,
                        children: vec![Child { weight: half, node: a }, Child { weight: WHOLE - half, node: b }],
                    };
                    true
                }
                Node::Pane { .. } => false,
                Node::Split { dir: d, children } => {
                    // A sibling in a split that already runs that way: it halves.
                    if *d == dir
                        && let Some(i) =
                            children.iter().position(|c| matches!(&c.node, Node::Pane { pane } if pane == target))
                    {
                        let half = children[i].weight / 2;
                        children[i].weight -= half;
                        let at = if after { i + 1 } else { i };
                        children.insert(at, Child { weight: half.max(1), node: node.take().expect("inserted once") });
                        return true;
                    }
                    children.iter_mut().any(|c| c.node.insert_inner(target, dir, after, node))
                }
            }
        }

        /// Swaps panes `a` and `b`. Whether both were there.
        pub fn swap(&mut self, a: &str, b: &str) -> bool {
            if a == b || !self.contains(a) || !self.contains(b) {
                return false;
            }
            self.rename_leaves(&|p| match p {
                p if p == a => Some(b.to_owned()),
                p if p == b => Some(a.to_owned()),
                _ => None,
            });
            true
        }

        fn rename_leaves(&mut self, f: &dyn Fn(&str) -> Option<String>) {
            match self {
                Node::Pane { pane } => {
                    if let Some(to) = f(pane) {
                        *pane = to;
                    }
                }
                Node::Split { children, .. } => children.iter_mut().for_each(|c| c.node.rename_leaves(f)),
            }
        }

        /// Adds pane `id` on the right of the whole tree (`Dir::Row`) or under it
        /// (`Dir::Column`), taking `1 / (n + 1)` of it.
        pub fn push(&mut self, id: &str, dir: Dir) {
            let old = std::mem::replace(self, Node::pane(""));
            let new = Child { weight: 0, node: Node::pane(id) };
            *self = match old {
                Node::Split { dir: d, mut children } if d == dir => {
                    children.push(new);
                    Node::Split { dir, children }
                }
                old => Node::Split { dir, children: vec![Child { weight: 0, node: old }, new] },
            };
            if let Node::Split { children, .. } = self {
                let n = children.len() as u32;
                let share = WHOLE / n;
                let last = children.len() - 1;
                for c in &mut children[..last] {
                    c.weight = if c.weight == 0 { share } else { c.weight * (n - 1) / n };
                }
                children[last].weight = share;
            }
            self.normalise();
        }

        /// Adds pane `id` on the left of the whole tree, as [`Node::push`]
        /// does on the right: where a default the tree lacks is drawn.
        pub fn unshift(&mut self, id: &str) {
            self.push(id, Dir::Row);
            if let Node::Split { children, .. } = self {
                children.rotate_right(1);
            }
        }

        /// The split whose children start with `firsts` (each child's first
        /// pane, in order), with its children.
        pub fn split_of_mut(&mut self, firsts: &[String]) -> Option<&mut Vec<Child>> {
            let Node::Split { children, .. } = self else { return None };
            let starts = children.len() == firsts.len()
                && children.iter().zip(firsts).all(|(c, f)| c.node.leaves().first().is_some_and(|l| l == f));
            if starts {
                return Some(children);
            }
            children.iter_mut().find_map(|c| c.node.split_of_mut(firsts))
        }

        /// Pulls a child split in its parent's direction up into it, collapses a
        /// split of one, and scales each split's weights to sum to [`WHOLE`].
        pub fn normalise(&mut self) {
            let Node::Split { dir, children } = self else { return };
            for c in children.iter_mut() {
                c.node.normalise();
            }
            let dir = *dir;
            let mut flat = Vec::with_capacity(children.len());
            for c in std::mem::take(children) {
                match c.node {
                    Node::Split { dir: d, children: inner } if d == dir => {
                        let sum: u32 = inner.iter().map(|i| i.weight.max(1)).sum();
                        for i in inner {
                            let w = (u64::from(c.weight.max(1)) * u64::from(i.weight.max(1)) / u64::from(sum)) as u32;
                            flat.push(Child { weight: w.max(1), node: i.node });
                        }
                    }
                    node => flat.push(Child { weight: c.weight, node }),
                }
            }
            if flat.len() == 1 {
                *self = flat.pop().unwrap().node;
                return;
            }
            rescale(&mut flat);
            *children = flat;
        }
    }

    /// Scales `children`'s weights to sum to [`WHOLE`], each at least 1; a 0
    /// weight counts as an even share.
    pub fn rescale(children: &mut [Child]) {
        if children.is_empty() {
            return;
        }
        let n = children.len() as u32;
        for c in children.iter_mut().filter(|c| c.weight == 0) {
            c.weight = WHOLE / n;
        }
        let sum: u64 = children.iter().map(|c| u64::from(c.weight)).sum();
        let mut left = WHOLE;
        let last = children.len() - 1;
        for (i, c) in children.iter_mut().enumerate() {
            let w = if i == last { left } else { ((u64::from(c.weight) * u64::from(WHOLE)) / sum).max(1) as u32 };
            c.weight = w.min(left.saturating_sub((last - i) as u32)).max(1);
            left -= c.weight;
        }
    }

    /// `root` in step with a tab's `panes` (in order): leaves `keep` doesn't
    /// keep go, and a pane the tree lacks goes on its right. `None` when
    /// nothing is left.
    pub fn reconcile<'a>(
        root: Option<Node>,
        panes: impl IntoIterator<Item = &'a str>,
        keep: &dyn Fn(&str) -> bool,
    ) -> Option<Node> {
        let mut root = root.and_then(|r| r.retain(keep));
        for p in panes {
            match &mut root {
                Some(r) if r.contains(p) => {}
                Some(r) => r.push(p, Dir::Row),
                None => root = Some(Node::pane(p)),
            }
        }
        root
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn row(ids: &[&str]) -> Node {
            let mut n = Node::pane(ids[0]);
            for id in &ids[1..] {
                n.push(id, Dir::Row);
            }
            n
        }

        fn weights(n: &Node) -> Vec<u32> {
            match n {
                Node::Split { children, .. } => children.iter().map(|c| c.weight).collect(),
                Node::Pane { .. } => vec![],
            }
        }

        #[test]
        fn pushed_panes_share_the_row_evenly() {
            let n = row(&["lanes", "pan_1", "pan_2"]);
            assert_eq!(n.leaves(), ["lanes", "pan_1", "pan_2"]);
            assert_eq!(weights(&n), [333, 333, 334]);
            assert_eq!(weights(&n).iter().sum::<u32>(), WHOLE);
        }

        #[test]
        fn insert_splits_a_pane_and_a_same_way_sibling_halves() {
            let mut n = row(&["lanes", "pan_1"]);
            assert!(n.insert("pan_2", "pan_1", Edge::Bottom));
            let Node::Split { dir: Dir::Row, children } = &n else { panic!("{n:?}") };
            assert!(matches!(&children[1].node, Node::Split { dir: Dir::Column, .. }));
            assert_eq!(n.leaves(), ["lanes", "pan_1", "pan_2"]);
            // Left of lanes, in the row already: lanes halves.
            assert!(n.insert("pan_3", "lanes", Edge::Left));
            assert_eq!(n.leaves(), ["pan_3", "lanes", "pan_1", "pan_2"]);
            assert_eq!(weights(&n), [250, 250, 500]);
            assert!(!n.insert("pan_4", "pan_9", Edge::Left), "no such target");
        }

        #[test]
        fn center_swaps() {
            let mut n = row(&["a", "b", "c"]);
            assert!(n.insert("a", "c", Edge::Center));
            assert_eq!(n.leaves(), ["c", "b", "a"]);
            assert!(!n.insert("a", "z", Edge::Center));
        }

        #[test]
        fn removing_collapses_and_rescales() {
            let mut n = row(&["a", "b"]);
            n.insert("c", "b", Edge::Bottom);
            let n = n.remove("b").unwrap();
            assert_eq!(n.leaves(), ["a", "c"]);
            assert_eq!(weights(&n), [500, 500]);
            let n = n.remove("a").unwrap();
            assert_eq!(n, Node::pane("c"));
            assert_eq!(n.remove("c"), None);
        }

        #[test]
        fn a_same_way_child_is_pulled_up_keeping_its_share() {
            let mut n = Node::Split {
                dir: Dir::Row,
                children: vec![
                    Child { weight: 500, node: Node::pane("a") },
                    Child {
                        weight: 500,
                        node: Node::Split {
                            dir: Dir::Row,
                            children: vec![
                                Child { weight: 500, node: Node::pane("b") },
                                Child { weight: 500, node: Node::pane("c") },
                            ],
                        },
                    },
                ],
            };
            n.normalise();
            assert_eq!(n.leaves(), ["a", "b", "c"]);
            assert_eq!(weights(&n), [500, 250, 250]);
        }

        #[test]
        fn reconcile_drops_what_went_and_adds_what_came() {
            let tree = Some(row(&["lanes", "pan_1", "pan_2"]));
            let panes = ["pan_2", "pan_3"];
            let keep = |p: &str| p == "lanes" || panes.contains(&p);
            let n = reconcile(tree, panes, &keep).unwrap();
            assert_eq!(n.leaves(), ["lanes", "pan_2", "pan_3"]);
            assert_eq!(weights(&n).iter().sum::<u32>(), WHOLE);
            assert_eq!(reconcile(None, ["pan_1"], &|_| true), Some(Node::pane("pan_1")));
            assert_eq!(reconcile(None, [], &|_| true), None);
            // A pane twice keeps its first place.
            let twice = Node::Split {
                dir: Dir::Row,
                children: vec![
                    Child { weight: 500, node: Node::pane("a") },
                    Child { weight: 500, node: Node::pane("a") },
                ],
            };
            assert_eq!(reconcile(Some(twice), ["a"], &|_| true), Some(Node::pane("a")));
        }

        #[test]
        fn rescale_sums_to_whole_and_keeps_each_positive() {
            let mut c = vec![
                Child { weight: 1, node: Node::pane("a") },
                Child { weight: 0, node: Node::pane("b") },
                Child { weight: 9000, node: Node::pane("c") },
            ];
            rescale(&mut c);
            assert_eq!(c.iter().map(|c| c.weight).sum::<u32>(), WHOLE);
            assert!(c.iter().all(|c| c.weight >= 1));
        }

        #[test]
        fn a_split_is_found_by_its_childrens_first_panes() {
            let mut n = row(&["a", "b"]);
            n.insert("c", "b", Edge::Bottom);
            let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            assert_eq!(n.split_of_mut(&names(&["b", "c"])).map(|c| c.len()), Some(2));
            assert_eq!(n.split_of_mut(&names(&["a", "b"])).map(|c| c.len()), Some(2), "the row: b starts its column");
            assert!(n.split_of_mut(&names(&["a", "c"])).is_none());
            // A default the tree lacks goes on the left.
            n.unshift("lanes");
            assert_eq!(n.leaves(), ["lanes", "a", "b", "c"]);
            assert_eq!(n.split_of_mut(&names(&["lanes", "a", "b"])).map(|c| c.len()), Some(3));
        }

        #[test]
        fn it_reads_as_machines_tree_does() {
            let n: Node = serde_json::from_value(serde_json::json!({
                "type": "split", "dir": "row", "children": [
                    { "weight": 400, "node": { "type": "pane", "pane": "lanes" } },
                    { "weight": 600, "node": { "type": "pane", "pane": "pan_1" } },
                ],
            }))
            .unwrap();
            assert_eq!(n.leaves(), ["lanes", "pan_1"]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inbox_filter_reads_its_words_and_says_them_back() {
        let f =
            InboxFilter::parse(" review_requested  project:prj_a1 repo:acme/web mentioned review_requested ").unwrap();
        assert_eq!(f.reasons, ["review_requested", "mentioned"]);
        assert_eq!(f.projects, ["prj_a1"]);
        assert_eq!(f.repos, ["acme/web"]);
        assert_eq!(f.to_string(), "review_requested mentioned project:prj_a1 repo:acme/web");
        assert_eq!(InboxFilter::parse(&f.to_string()), Ok(f));
        // The whole Inbox is `all`, never an empty ref.
        assert_eq!(InboxFilter::parse("all"), Ok(InboxFilter::default()));
        assert_eq!(InboxFilter::parse(" all "), Ok(InboxFilter::default()));
        assert_eq!(InboxFilter::default().to_string(), "all");
        assert_eq!(InboxFilter::parse(&InboxFilter::default().to_string()), Ok(InboxFilter::default()));
        let e = InboxFilter::parse("all mentioned").unwrap_err();
        assert!(e.contains("stands alone"), "{e}");
        assert!(InboxFilter::parse("mentioned all").is_err());
    }

    #[test]
    fn an_unknown_inbox_filter_word_is_refused_naming_the_valid_ones() {
        for bad in [
            "urgent",
            "review_requested bogus",
            "project:board",
            "project:prj_",
            "repo:acme",
            "repo:a/b/c",
            "repo:/b",
            "Review_Requested",
        ] {
            let e = InboxFilter::parse(bad).unwrap_err();
            assert!(
                e.contains("review_requested, checks_failed, changes_requested, mentioned, assigned, done"),
                "{bad}: {e}"
            );
            assert!(e.contains("project:prj_") && e.contains("repo:OWNER/NAME"), "{bad}: {e}");
        }
    }

    #[test]
    fn inbox_filter_words_of_a_kind_are_alternatives_and_kinds_all_hold() {
        let none = InboxFilter::default();
        assert!(none.matches("dm", false, None, None));
        assert!(!none.matches("review_request", true, Some("prj_a"), None), "done is hidden unless asked");

        let r = InboxFilter::parse("review_requested").unwrap();
        assert!(r.matches("review_request", false, Some("prj_a"), Some("acme/web")));
        assert!(!r.matches("mention", false, Some("prj_a"), None));
        let two = InboxFilter::parse("review_requested mentioned").unwrap();
        assert!(two.matches("review_request", false, None, None) && two.matches("mention", false, None, None));
        assert!(!two.matches("assigned", false, None, None));

        let both = InboxFilter::parse("review_requested project:prj_a repo:acme/web repo:acme/api").unwrap();
        assert!(both.matches("review_request", false, Some("prj_a"), Some("acme/api")));
        assert!(!both.matches("mention", false, Some("prj_a"), Some("acme/api")), "reason ANDs the rest");
        assert!(!both.matches("review_request", false, Some("prj_b"), Some("acme/api")), "project ANDs the rest");
        assert!(!both.matches("review_request", false, Some("prj_a"), Some("acme/cli")), "repo ANDs the rest");
        assert!(!both.matches("review_request", false, Some("prj_a"), None), "no repo fails a repo word");
        let done = InboxFilter::parse("done").unwrap();
        assert!(done.matches("mention", true, None, None) && !done.matches("mention", false, None, None));
    }

    #[test]
    fn a_retarget_is_a_pane_and_its_new_ref() {
        let c = LayoutChange::Retarget { pane: "pan_1".into(), target: "review_requested repo:acme/web".into() };
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "op": "retarget", "pane": "pan_1", "target": "review_requested repo:acme/web" })
        );
        assert_eq!(serde_json::from_value::<LayoutChange>(v).unwrap(), c);
        // Not a Show: no kind, title or place comes with it.
        assert!(
            serde_json::from_value::<LayoutChange>(serde_json::json!({ "op": "retarget", "pane": "pan_1" })).is_err()
        );
    }

    #[test]
    fn an_inbox_pane_is_a_pane_kind() {
        assert_eq!(serde_json::to_value(PaneKind::Inbox).unwrap(), "inbox");
    }

    /// Arugula #1799: a machine's block is placed as itself, by its `%N`.
    #[test]
    fn a_block_pane_is_a_pane_on_its_machine() {
        assert_eq!(serde_json::to_value(PaneKind::Block).unwrap(), "block");
        assert!(PaneKind::Block.is_machine_pane() && PaneKind::Prompt.is_machine_pane());
        assert!(!PaneKind::Preview.is_machine_pane() && !PaneKind::Doc.is_machine_pane());
    }

    #[test]
    fn a_place_is_a_board_or_an_overview() {
        assert_eq!(Place::parse("board:brd_abc1"), Some(Place::Board("brd_abc1".into())));
        assert_eq!(Place::parse("overview:prj_x9"), Some(Place::Overview("prj_x9".into())));
        assert_eq!(Place::parse("board:brd_abc1").unwrap().to_string(), "board:brd_abc1");
        for bad in ["board:prj_x", "board:brd_", "overview:brd_x", "desk:brd_x", "brd_x", "board:brd_a/b"] {
            assert_eq!(Place::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn prefs_say_their_words_in_order() {
        let p: LayoutPrefs = serde_json::from_value(serde_json::json!({
            "prefs": { "previews_as_tabs": true, "docs_as_tabs": true, "gone": true },
        }))
        .unwrap();
        assert_eq!(p.on(), ["Docs open as tabs", "Previews as tabs"]);
        assert_eq!(LayoutPrefs::default().on(), Vec::<&str>::new());
        let old: LayoutChanged = serde_json::from_value(serde_json::json!({
            "layout": { "place": "board:brd_1", "rev": 1, "tabs": [] },
        }))
        .unwrap();
        assert_eq!(old.prefs, None, "a server before prefs");
        assert_eq!(old.layout.pinned, None, "a server before pins");
        let tab: Tab = serde_json::from_value(serde_json::json!({
            "id": "home", "title": "", "opened_by": { "account": "a" }, "opened_at": 0, "panes": [],
        }))
        .unwrap();
        assert_eq!(tab.root, None, "a record before the tree");
    }

    #[test]
    fn a_change_reads_as_its_op() {
        let c: LayoutChange = serde_json::from_value(serde_json::json!({
            "op": "show", "pane": { "kind": "prompt", "ref": "%3", "title": "git clone", "machine": "dmn_1" },
            "intent": "for_you",
        }))
        .unwrap();
        let LayoutChange::Show { pane, intent, tab, in_place_of, beside, edge } = c else { panic!("{c:?}") };
        assert_eq!((pane.kind, intent, tab, in_place_of), (PaneKind::Prompt, Intent::ForYou, None, None));
        assert_eq!((beside, edge), (None, None), "a show from before #1589");
        let c: LayoutChange = serde_json::from_value(serde_json::json!({
            "op": "place", "pane": "pan_2", "target": "lanes", "edge": "bottom",
        }))
        .unwrap();
        assert_eq!(c, LayoutChange::Place { pane: "pan_2".into(), target: "lanes".into(), edge: Edge::Bottom });
        let c: LayoutChange = serde_json::from_value(serde_json::json!({ "op": "reset" })).unwrap();
        assert_eq!(c, LayoutChange::Reset {});
        let c: LayoutChange =
            serde_json::from_value(serde_json::json!({ "op": "pin", "board": "brd_1", "on": true })).unwrap();
        assert_eq!(c, LayoutChange::Pin { board: "brd_1".into(), on: true });
        let c: LayoutChange = serde_json::from_value(serde_json::json!({ "op": "seen", "tab": "tab_2" })).unwrap();
        assert_eq!(c, LayoutChange::Seen { tab: "tab_2".into() });
        let k: PaneKind = serde_json::from_value(serde_json::json!("hologram")).unwrap();
        assert_eq!(k, PaneKind::Other);
    }
}
