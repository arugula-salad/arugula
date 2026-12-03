//! Sessions, tabs and split trees, and the intents that change them.
//!
//! This is pure state. Applying an intent returns [`Effect`]s (start or stop
//! a pane's process) for the daemon to carry out; sizes come from
//! [`Mux::pane_rects`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    ClientId, NodeId, PaneId, SessionId, TabId,
    layout::{self, Layout, Rect},
    tree::{Edge, Node, normalize_weights},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Session {
    pub id: SessionId,
    pub name: String,
    pub tabs: Vec<TabId>,
    /// The project it's in (Arugula projects RFC): inferred from the repo
    /// of the first pane whose clone is linked to one
    /// ([`Mux::infer_project`]), following that repo when it moves to
    /// another project ([`Mux::follow_repo`]), or set by hand
    /// ([`Intent::SetSessionProject`], or with [`Intent::NewSession`]),
    /// which nothing moves. Else the owner's personal project
    /// ([`Mux::default_project`]). A layout from before has none, and an
    /// older daemon drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project: Option<ProjectRef>,
    /// Its project was set by hand, or taken away ([`Intent::SetSessionProject`]):
    /// nothing infers one after, even while it has none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub project_by_hand: bool,
    /// What it's working on (Arugula inversion): a project and, maybe, a
    /// card in it. Its panes' card unless a block has its own. Inferred
    /// from a pane's branch ([`Mux::infer_work`]), or set by hand
    /// ([`Intent::SetSessionWork`]). Its project is the session's
    /// `project` too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub work: Option<WorkRef>,
    /// Its work was set by hand, or taken away: nothing infers it after.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub work_by_hand: bool,
    /// The GitHub repo (`owner/name`) an inferred project came from: it
    /// follows that repo's project. `None` when set by hand (or moved by
    /// work set by hand), or inferred before it was kept (that one stays
    /// put).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project_repo: Option<String>,
    /// Its project is the owner's default (Arugula #1163), there because
    /// nothing else placed it ([`Mux::default_project`]): it counts as
    /// inferred, so a pane's linked repo or branch still moves it. An
    /// older daemon drops the mark, and the project stays put.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub project_default: bool,
}

impl Session {
    /// Whether a pane's linked repo may still give it a project: it has
    /// none, or only the default one, and none was set or taken away by
    /// hand.
    pub fn inferable(&self) -> bool {
        (self.project.is_none() || self.project_default) && !self.project_by_hand
    }

    /// Whether nothing has placed it: no project, and none taken away by
    /// hand. The owner's default may go there ([`Mux::default_project`]).
    pub fn unplaced(&self) -> bool {
        self.project.is_none() && !self.project_by_hand
    }

    /// Whether a pane's branch may still give it a card: it has none, and
    /// none was set or taken away by hand.
    pub fn work_inferable(&self) -> bool {
        self.work.is_none() && !self.work_by_hand
    }

    /// Why `work` can't be its work: its project was set by hand, to
    /// another one or to none.
    fn refuses(&self, work: &WorkRef) -> Result<(), Error> {
        match &self.project {
            _ if !self.project_by_hand => Ok(()),
            Some(p) if p.id == work.project => Ok(()),
            _ => Err(Error::Invalid("the session's project was set by hand to another: change it first")),
        }
    }

    /// Take `work`, and its project as the session's (named `name` when
    /// it's a new one). [`Session::refuses`] first.
    fn take_work(&mut self, work: WorkRef, name: Option<String>) {
        if self.project.as_ref().is_none_or(|p| p.id != work.project) {
            self.project = Some(ProjectRef { id: work.project.clone(), name: name.unwrap_or_default(), team: None });
            self.project_repo = None;
        }
        self.project_default = false;
        self.work = Some(work);
    }
}

/// What a session works on: a project and, maybe, its card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WorkRef {
    /// `prj_…`.
    pub project: String,
    /// The card: a native issue, `#N` in the project or `iss_…`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub item: Option<String>,
}

/// A project in Arugula control, as a session keeps it: its id, and its
/// name when it was set, to show without asking control.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectRef {
    /// `prj_…`.
    pub id: String,
    pub name: String,
    /// The team whose project it is, as control said (Arugula #1162):
    /// that team's members watch the session on a machine of the team.
    /// None for a person's own project, and until control says (an older
    /// control never does): then no team sees it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub team: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub id: TabId,
    pub name: Option<String>,
    pub root: Node,
    /// Size of the whole tab in cells, set by its size owner.
    pub cols: u16,
    pub rows: u16,
    /// The client whose window size the tab has (the last to claim it).
    pub owner: Option<ClientId>,
    /// While set, this pane fills the tab and the others keep their sizes
    /// (a phone showing one pane at a time).
    pub zoom: Option<PaneId>,
    /// While set, this pane fills the tab (desktop focus mode,
    /// [`Intent::Focus`]); it never touches `root`, so unfocusing gives back
    /// the same layout. Like `zoom` it belongs to the client holding the
    /// tab ([`Tab::focus_by`]): another client's claim, or the holder going
    /// away, ends it, so it can't trap a client that took the tab since.
    /// Not saved: a focus from an older save has no holder and is dropped.
    #[serde(skip)]
    pub focus: Option<PaneId>,
    /// The client that set `focus`: the tab's owner at the time.
    #[serde(skip)]
    pub focus_by: Option<ClientId>,
    /// Panes shown in a window of their own (Arugula #497,
    /// [`Intent::PopOut`]), each with the client that popped it out: that
    /// window. The pane keeps its place in `root`, where every other
    /// screen shows that it's out; its window closing (the client going
    /// away) brings it back. Not saved.
    #[serde(skip)]
    pub popped: std::collections::BTreeMap<PaneId, Option<ClientId>>,
}

/// A whole-tab arrangement for [`Intent::Arrange`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Preset {
    /// One row of equal columns.
    Columns,
    /// ⌈√n⌉ columns, filled row by row; the last row's panes widen to fill
    /// it.
    Grid,
    /// `main` on the left (0.6), the rest stacked on the right.
    MainStack,
}

/// Where an option lives, as in tmux: the server, a session, a window (tab)
/// or a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum OptionScope {
    Global,
    Session(SessionId),
    Tab(TabId),
    Pane(PaneId),
}

pub type OptionMap = BTreeMap<String, String>;

/// Opaque named strings that clients keep with the layout (tmux's `@user`
/// options: iTerm2's tab grouping and attach guard, `@affinities`). Saved
/// with the layout; an entry goes when what it belongs to does. Only the
/// tmux front end set them, and it was removed (DECISIONS.md "The TUI and
/// tmux -CC are removed"); they stay in the protocol and the saved layout so
/// a layout and an older client still load. The web's places mark a shell
/// they started with the pane option `@place` (Arugula #1863): closing its
/// pane there ends it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Options {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub global: OptionMap,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", with = "by_id")]
    #[cfg_attr(feature = "ts", ts(as = "Vec<(SessionId, OptionMap)>"))]
    pub sessions: BTreeMap<SessionId, OptionMap>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", with = "by_id")]
    #[cfg_attr(feature = "ts", ts(as = "Vec<(TabId, OptionMap)>"))]
    pub tabs: BTreeMap<TabId, OptionMap>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", with = "by_id")]
    #[cfg_attr(feature = "ts", ts(as = "Vec<(PaneId, OptionMap)>"))]
    pub panes: BTreeMap<PaneId, OptionMap>,
}

/// A map keyed by id as `[[id, value], ...]`. JSON object keys are strings,
/// and serde can't turn them back into numbers inside an internally tagged
/// enum (`ServerMsg::State` carries these).
mod by_id {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer, V: Serialize>(m: &BTreeMap<u32, V>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(m.iter())
    }

    pub fn deserialize<'de, D: Deserializer<'de>, V: Deserialize<'de>>(d: D) -> Result<BTreeMap<u32, V>, D::Error> {
        Ok(Vec::<(u32, V)>::deserialize(d)?.into_iter().collect())
    }
}

impl Options {
    pub fn get(&self, scope: OptionScope) -> Option<&OptionMap> {
        match scope {
            OptionScope::Global => Some(&self.global),
            OptionScope::Session(s) => self.sessions.get(&s),
            OptionScope::Tab(t) => self.tabs.get(&t),
            OptionScope::Pane(p) => self.panes.get(&p),
        }
    }

    fn map_mut(&mut self, scope: OptionScope) -> &mut OptionMap {
        match scope {
            OptionScope::Global => &mut self.global,
            OptionScope::Session(s) => self.sessions.entry(s).or_default(),
            OptionScope::Tab(t) => self.tabs.entry(t).or_default(),
            OptionScope::Pane(p) => self.panes.entry(p).or_default(),
        }
    }
}

pub const DEFAULT_COLS: u16 = 80;
pub const DEFAULT_ROWS: u16 = 24;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Intent {
    /// A session with one tab and one pane. `from_pane` lends its working
    /// directory to the new pane. `project`, when given, is its project,
    /// set by hand (Arugula #1163: the page's current project); an older
    /// daemon ignores it.
    NewSession {
        name: Option<String>,
        from_pane: Option<PaneId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        project: Option<ProjectRef>,
    },
    RenameSession {
        session: SessionId,
        name: String,
    },
    /// Put a session in a project, or in none (`None`), by hand: it
    /// replaces an inferred one, and nothing infers one after.
    SetSessionProject {
        session: SessionId,
        project: Option<ProjectRef>,
    },
    /// Put a session on a project and card, or on none (`None`), by hand:
    /// it replaces an inferred one, and nothing infers one after. Its
    /// project becomes the session's (`project_name` names a new one),
    /// refused when the session's project was set by hand to another.
    SetSessionWork {
        session: SessionId,
        work: Option<WorkRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        project_name: Option<String>,
    },
    CloseSession {
        session: SessionId,
    },
    /// `cwd`, when given, is the new pane's directory instead of
    /// `from_pane`'s.
    NewTab {
        session: SessionId,
        from_pane: Option<PaneId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        cwd: Option<String>,
    },
    RenameTab {
        tab: TabId,
        name: Option<String>,
    },
    CloseTab {
        tab: TabId,
    },
    /// Reorder a tab, or move it to another session.
    MoveTab {
        tab: TabId,
        session: SessionId,
        index: usize,
    },
    /// A new pane beside `pane` on the given side. `local`: on this host
    /// even in a tab that has a machine (the daemon's business; the layout
    /// doesn't care). `cwd`: the new pane's directory [default: `pane`'s].
    Split {
        pane: PaneId,
        edge: Edge,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        local: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        cwd: Option<String>,
    },
    ClosePane {
        pane: PaneId,
    },
    /// Dock `pane` at an edge of `target` (or swap with it, for Center).
    MovePane {
        pane: PaneId,
        target: PaneId,
        edge: Edge,
    },
    /// Take `pane` out into a tab of its own.
    BreakPane {
        pane: PaneId,
        session: SessionId,
        index: Option<usize>,
    },
    /// Dock a whole tab's layout at an edge of `target`.
    DockTab {
        tab: TabId,
        target: PaneId,
        edge: Edge,
    },
    ResizeSplit {
        split: NodeId,
        weights: Vec<f64>,
    },
    /// Rebuild a tab's tree from its panes, in reading order, as `preset`.
    /// No pane is started or stopped. `main` is the big pane of
    /// [`Preset::MainStack`] [default: the first]; it must be in the tab.
    Arrange {
        tab: TabId,
        preset: Preset,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        main: Option<PaneId>,
    },
    /// Show one pane filling the tab, until another client takes the tab,
    /// or (`pane: None`) the whole tab again. See [`Tab::focus`].
    Focus {
        tab: TabId,
        pane: Option<PaneId>,
    },
    /// Show `pane` in a window of its own (`out`), or bring it back
    /// (Arugula #497). See [`Tab::popped`]. `by` is the client that sent it,
    /// which the daemon fills in: the window that shows it.
    PopOut {
        pane: PaneId,
        out: bool,
        #[serde(skip)]
        #[cfg_attr(feature = "ts", ts(skip))]
        by: Option<ClientId>,
    },
    /// Set an option, or unset it (`value: None`). No client sends it
    /// since the tmux front end was removed; kept in the protocol (see
    /// [`Options`]).
    SetOption {
        scope: OptionScope,
        name: String,
        value: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Start a pane's process, in `cwd` if given, else in `cwd_from`'s
    /// directory.
    Spawn {
        pane: PaneId,
        cwd_from: Option<PaneId>,
        cwd: Option<String>,
    },
    Kill {
        pane: PaneId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NoSession(SessionId),
    NoTab(TabId),
    NoPane(PaneId),
    NoSplit(NodeId),
    Invalid(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoSession(s) => write!(f, "no session ${s}"),
            Error::NoTab(t) => write!(f, "no tab @{t}"),
            Error::NoPane(p) => write!(f, "no pane %{p}"),
            Error::NoSplit(n) => write!(f, "no split {n}"),
            Error::Invalid(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

/// The whole multiplexer. IDs are never reused.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mux {
    pub sessions: Vec<Session>,
    pub tabs: BTreeMap<TabId, Tab>,
    /// Bumped on every change.
    pub rev: u64,
    #[serde(default)]
    pub options: Options,
    next_session: SessionId,
    next_tab: TabId,
    next_pane: PaneId,
    next_node: NodeId,
}

impl Mux {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn session(&self, id: SessionId) -> Result<&Session, Error> {
        self.sessions.iter().find(|s| s.id == id).ok_or(Error::NoSession(id))
    }

    fn session_mut(&mut self, id: SessionId) -> Result<&mut Session, Error> {
        self.sessions.iter_mut().find(|s| s.id == id).ok_or(Error::NoSession(id))
    }

    pub fn tab(&self, id: TabId) -> Result<&Tab, Error> {
        self.tabs.get(&id).ok_or(Error::NoTab(id))
    }

    pub fn tab_of(&self, pane: PaneId) -> Result<TabId, Error> {
        self.tabs.values().find(|t| t.root.contains(pane)).map(|t| t.id).ok_or(Error::NoPane(pane))
    }

    pub fn session_of_tab(&self, tab: TabId) -> Result<SessionId, Error> {
        self.sessions.iter().find(|s| s.tabs.contains(&tab)).map(|s| s.id).ok_or(Error::NoTab(tab))
    }

    pub fn panes(&self) -> Vec<PaneId> {
        self.tabs.values().flat_map(|t| t.root.panes()).collect()
    }

    fn new_pane(&mut self) -> PaneId {
        self.next_pane += 1;
        self.next_pane
    }

    /// An id from the panes' space for something outside the layout (M28:
    /// an editor that joined the swarm), never reused.
    pub fn reserve_pane(&mut self) -> PaneId {
        self.new_pane()
    }

    fn node_ids(&mut self) -> impl FnMut() -> NodeId + '_ {
        || {
            self.next_node += 1;
            self.next_node
        }
    }

    /// A new tab holding `root`, inserted into `session` at `index`.
    fn add_tab(&mut self, session: SessionId, root: Node, index: Option<usize>) -> Result<TabId, Error> {
        self.session(session)?;
        self.next_tab += 1;
        let id = self.next_tab;
        self.tabs.insert(
            id,
            Tab {
                id,
                name: None,
                root,
                cols: DEFAULT_COLS,
                rows: DEFAULT_ROWS,
                owner: None,
                zoom: None,
                focus: None,
                focus_by: None,
                popped: Default::default(),
            },
        );
        let s = self.session_mut(session)?;
        let at = index.unwrap_or(s.tabs.len()).min(s.tabs.len());
        s.tabs.insert(at, id);
        Ok(id)
    }

    /// Drop a tab whose panes are gone or moved; drop its session if empty.
    fn remove_tab(&mut self, tab: TabId) {
        self.tabs.remove(&tab);
        for s in &mut self.sessions {
            s.tabs.retain(|t| *t != tab);
        }
        self.sessions.retain(|s| !s.tabs.is_empty());
    }

    /// Take a pane out of its tree, removing the tab if it was the last.
    fn detach_pane(&mut self, pane: PaneId) -> Result<(), Error> {
        let tab_id = self.tab_of(pane)?;
        let tab = self.tabs.get_mut(&tab_id).unwrap();
        let root = std::mem::replace(&mut tab.root, Node::pane(0));
        match root.remove(pane) {
            Some(rest) => {
                tab.root = rest;
                if tab.zoom == Some(pane) {
                    tab.zoom = None;
                }
                if tab.focus == Some(pane) {
                    tab.focus = None;
                }
                tab.popped.remove(&pane);
            }
            None => self.remove_tab(tab_id),
        }
        Ok(())
    }

    /// A session's project from its pane's linked repo, `repo`: set only
    /// while it has none and none was set or taken away by hand
    /// ([`Session::inferable`]). Whether it was set. After that only
    /// `repo` moving it to another project changes it ([`Mux::follow_repo`]).
    pub fn infer_project(&mut self, session: SessionId, project: ProjectRef, repo: &str) -> Result<bool, Error> {
        let s = self.session_mut(session)?;
        if !s.inferable() {
            return Ok(false);
        }
        s.project = Some(project);
        s.project_repo = Some(repo.to_owned());
        s.project_default = false;
        self.rev += 1;
        Ok(true)
    }

    /// The owner's personal project for a session nothing placed (Arugula
    /// #1163): set only while it has none and none was taken away by hand
    /// ([`Session::unplaced`]). It counts as inferred: a pane's linked repo
    /// still gives it another ([`Mux::infer_project`]), and so does a
    /// branch's card ([`Mux::infer_work`]). Whether it was set.
    pub fn default_project(&mut self, session: SessionId, project: ProjectRef) -> Result<bool, Error> {
        let s = self.session_mut(session)?;
        if !s.unplaced() {
            return Ok(false);
        }
        (s.project, s.project_repo, s.project_default) = (Some(project), None, true);
        self.rev += 1;
        Ok(true)
    }

    /// A session's card from its pane's branch: set only while it has none
    /// and none was set or taken away by hand ([`Session::work_inferable`]),
    /// and only in the session's project, if it has one. Whether it was set.
    pub fn infer_work(&mut self, session: SessionId, work: WorkRef, name: Option<String>) -> Result<bool, Error> {
        let s = self.session_mut(session)?;
        // The default project is no project here: the card's takes its place.
        let elsewhere = !s.project_default && s.project.as_ref().is_some_and(|p| p.id != work.project);
        if !s.work_inferable() || elsewhere || s.refuses(&work).is_err() {
            return Ok(false);
        }
        s.take_work(work, name);
        self.rev += 1;
        Ok(true)
    }

    /// A session's card back to the one its branch gives (Arugula #1019):
    /// its work goes, set by hand or not, and a pane's branch may give it
    /// one again ([`Session::work_inferable`]). Its project stays. Whether
    /// it had work, or work set by hand, to take back.
    pub fn unset_work(&mut self, session: SessionId) -> Result<bool, Error> {
        let s = self.session_mut(session)?;
        if s.work.is_none() && !s.work_by_hand {
            return Ok(false);
        }
        (s.work, s.work_by_hand) = (None, false);
        self.rev += 1;
        Ok(true)
    }

    /// The repos inferred projects came from (`Session::project_repo`),
    /// each once.
    pub fn project_repos(&self) -> Vec<String> {
        let mut repos: Vec<String> = self.sessions.iter().filter_map(|s| s.project_repo.clone()).collect();
        repos.sort();
        repos.dedup();
        repos
    }

    /// `repo` is linked to `project` now: every session whose project was
    /// inferred from it takes that one (Arugula #992). A project set by
    /// hand stays, and so does one under work set by hand
    /// ([`Intent::SetSessionWork`]). Inferred work in the old project
    /// comes along, and its card with it, as the repo's issues move too:
    /// an `iss_…` card is the same one in the new project, but a `#N` is
    /// numbered again there, so that one is dropped. Only the label
    /// changes. The sessions it moved.
    pub fn follow_repo(&mut self, repo: &str, project: &ProjectRef) -> Vec<SessionId> {
        let moved: Vec<SessionId> = self
            .sessions
            .iter_mut()
            .filter(|s| !s.project_by_hand && s.project_repo.as_deref() == Some(repo))
            .filter(|s| !(s.work_by_hand && s.work.is_some()))
            .filter(|s| s.project.as_ref() != Some(project))
            .map(|s| {
                let old = s.project.replace(project.clone());
                if let Some(w) = s.work.as_mut()
                    && old.is_some_and(|o| o.id == w.project && o.id != project.id)
                {
                    w.project = project.id.clone();
                    w.item.take_if(|i| !i.starts_with("iss_"));
                }
                s.id
            })
            .collect();
        if !moved.is_empty() {
            self.rev += 1;
        }
        moved
    }

    /// Control's word on `project` (Arugula #1162): every session in it
    /// takes its name and its team, which say who sees the session. Nothing
    /// moves, and how it got its project stays. The sessions it changed.
    pub fn project_known(&mut self, project: &ProjectRef) -> Vec<SessionId> {
        let changed: Vec<SessionId> = self
            .sessions
            .iter_mut()
            .filter_map(|s| {
                let p = s.project.as_mut().filter(|p| p.id == project.id && *p != project)?;
                *p = project.clone();
                Some(s.id)
            })
            .collect();
        if !changed.is_empty() {
            self.rev += 1;
        }
        changed
    }

    pub fn apply(&mut self, intent: Intent) -> Result<Vec<Effect>, Error> {
        let effects = self.apply_inner(intent)?;
        self.fit_tabs();
        self.prune_options();
        self.rev += 1;
        debug_assert_eq!(self.validate(), Ok(()));
        Ok(effects)
    }

    fn apply_inner(&mut self, intent: Intent) -> Result<Vec<Effect>, Error> {
        use Intent::*;
        match intent {
            NewSession { name, from_pane, project } => {
                self.next_session += 1;
                let id = self.next_session;
                self.sessions.push(Session {
                    id,
                    name: name.unwrap_or_else(|| id.to_string()),
                    tabs: vec![],
                    project_by_hand: project.is_some(),
                    project,
                    work: None,
                    work_by_hand: false,
                    project_repo: None,
                    project_default: false,
                });
                let pane = self.new_pane();
                self.add_tab(id, Node::pane(pane), None)?;
                Ok(vec![Effect::Spawn { pane, cwd_from: from_pane, cwd: None }])
            }
            RenameSession { session, name } => {
                self.session_mut(session)?.name = name;
                Ok(vec![])
            }
            SetSessionProject { session, project } => {
                let s = self.session_mut(session)?;
                // Its work is in its project, or it has none.
                if s.work.as_ref().is_some_and(|w| project.as_ref().is_none_or(|p| p.id != w.project)) {
                    s.work = None;
                }
                s.project = project;
                s.project_by_hand = true;
                s.project_repo = None;
                s.project_default = false;
                Ok(vec![])
            }
            SetSessionWork { session, work, project_name } => {
                let s = self.session_mut(session)?;
                match work {
                    Some(w) => {
                        s.refuses(&w)?;
                        s.take_work(w, project_name);
                    }
                    None => s.work = None,
                }
                s.work_by_hand = true;
                Ok(vec![])
            }
            CloseSession { session } => {
                let tabs = self.session(session)?.tabs.clone();
                let mut effects = vec![];
                for t in tabs {
                    effects.extend(self.tab(t)?.root.panes().into_iter().map(|pane| Effect::Kill { pane }));
                    self.remove_tab(t);
                }
                Ok(effects)
            }
            NewTab { session, from_pane, cwd } => {
                let pane = self.new_pane();
                self.add_tab(session, Node::pane(pane), None)?;
                Ok(vec![Effect::Spawn { pane, cwd_from: from_pane, cwd }])
            }
            RenameTab { tab, name } => {
                self.tabs.get_mut(&tab).ok_or(Error::NoTab(tab))?.name = name.filter(|n| !n.trim().is_empty());
                Ok(vec![])
            }
            CloseTab { tab } => {
                let panes = self.tab(tab)?.root.panes();
                self.remove_tab(tab);
                Ok(panes.into_iter().map(|pane| Effect::Kill { pane }).collect())
            }
            MoveTab { tab, session, index } => {
                self.tab(tab)?;
                self.session(session)?;
                for s in &mut self.sessions {
                    s.tabs.retain(|t| *t != tab);
                }
                let s = self.session_mut(session)?;
                let at = index.min(s.tabs.len());
                s.tabs.insert(at, tab);
                self.sessions.retain(|s| !s.tabs.is_empty());
                Ok(vec![])
            }
            Split { pane, edge, cwd, .. } => {
                if edge == Edge::Center {
                    return Err(Error::Invalid("split needs a side"));
                }
                let tab_id = self.tab_of(pane)?;
                let new = self.new_pane();
                let mut root = std::mem::replace(&mut self.tabs.get_mut(&tab_id).unwrap().root, Node::pane(0));
                root.insert(pane, edge, Node::pane(new), &mut self.node_ids());
                let tab = self.tabs.get_mut(&tab_id).unwrap();
                tab.root = root;
                tab.zoom = None;
                tab.focus = None;
                Ok(vec![Effect::Spawn { pane: new, cwd_from: Some(pane), cwd }])
            }
            ClosePane { pane } => {
                self.detach_pane(pane)?;
                Ok(vec![Effect::Kill { pane }])
            }
            MovePane { pane, target, edge } => {
                if pane == target {
                    return Err(Error::Invalid("a pane can't move onto itself"));
                }
                let from = self.tab_of(pane)?;
                let to = self.tab_of(target)?;
                if edge == Edge::Center {
                    // Swap, possibly across tabs.
                    const TEMP: PaneId = PaneId::MAX;
                    let tabs = &mut self.tabs;
                    tabs.get_mut(&from).unwrap().root.replace_pane(pane, TEMP);
                    tabs.get_mut(&to).unwrap().root.replace_pane(target, pane);
                    tabs.get_mut(&from).unwrap().root.replace_pane(TEMP, target);
                    // Across tabs, a zoom or focus on either pane would
                    // now point into the other tab.
                    for t in [from, to] {
                        let t = tabs.get_mut(&t).unwrap();
                        t.zoom = t.zoom.filter(|z| t.root.contains(*z));
                        t.focus = None;
                    }
                    return Ok(vec![]);
                }
                self.detach_pane(pane)?;
                let to = self.tab_of(target)?;
                let mut root = std::mem::replace(&mut self.tabs.get_mut(&to).unwrap().root, Node::pane(0));
                root.insert(target, edge, Node::pane(pane), &mut self.node_ids());
                let tab = self.tabs.get_mut(&to).unwrap();
                tab.root = root;
                tab.zoom = None;
                tab.focus = None;
                Ok(vec![])
            }
            BreakPane { pane, session, index } => {
                self.session(session)?;
                let from = self.tab_of(pane)?;
                if self.tab(from)?.root == Node::pane(pane) && self.session_of_tab(from)? == session {
                    return Err(Error::Invalid("pane already has its own tab"));
                }
                self.detach_pane(pane)?;
                // Detaching can remove the session if it held only this pane.
                let session = if self.session(session).is_ok() {
                    session
                } else {
                    return Err(Error::Invalid("target session went away"));
                };
                self.add_tab(session, Node::pane(pane), index)?;
                Ok(vec![])
            }
            DockTab { tab, target, edge } => {
                if edge == Edge::Center {
                    return Err(Error::Invalid("docking needs a side"));
                }
                let to = self.tab_of(target)?;
                if to == tab {
                    return Err(Error::Invalid("a tab can't dock into itself"));
                }
                let root = self.tab(tab)?.root.clone();
                // Removing the tab can't remove the target's session: the
                // target's tab is still in it.
                self.remove_tab(tab);
                let mut dest = std::mem::replace(&mut self.tabs.get_mut(&to).unwrap().root, Node::pane(0));
                dest.insert(target, edge, root, &mut self.node_ids());
                let t = self.tabs.get_mut(&to).unwrap();
                t.root = dest;
                t.zoom = None;
                t.focus = None;
                Ok(vec![])
            }
            ResizeSplit { split, weights } => {
                let tab = self.tabs.values_mut().find(|t| t.root.has_split(split)).ok_or(Error::NoSplit(split))?;
                let (_, children) = tab.root.find_split_mut(split).unwrap();
                if weights.len() != children.len() {
                    return Err(Error::Invalid("one weight per child"));
                }
                for (c, w) in children.iter_mut().zip(weights) {
                    c.weight = w;
                }
                normalize_weights(children);
                Ok(vec![])
            }
            Arrange { tab, preset, main } => {
                let t = self.tab(tab)?;
                let panes = t.root.panes();
                if let Some(m) = main
                    && !panes.contains(&m)
                {
                    return Err(Error::NoPane(m));
                }
                let (cols, rows) = (t.cols, t.rows);
                let root = arrange(&panes, preset, main, &mut self.node_ids());
                let (min_cols, min_rows) = root.min_size();
                if min_cols > cols || min_rows > rows {
                    return Err(Error::Invalid("the tab is too small for that layout"));
                }
                let t = self.tabs.get_mut(&tab).unwrap();
                t.root = root;
                // Every pane is still there, so a focus could stay; but
                // then the new arrangement wouldn't show until unfocus, and
                // asking for one means wanting to see it. So it goes, as it
                // does on a Split. A phone's zoom is its own view and stays.
                t.focus = None;
                Ok(vec![])
            }
            Focus { tab, pane } => {
                let t = self.tabs.get_mut(&tab).ok_or(Error::NoTab(tab))?;
                if let Some(p) = pane
                    && !t.root.contains(p)
                {
                    return Err(Error::NoPane(p));
                }
                t.focus = pane;
                t.focus_by = pane.and(t.owner);
                Ok(vec![])
            }
            PopOut { pane, out, by } => {
                let tab = self.tab_of(pane)?;
                let t = self.tabs.get_mut(&tab).ok_or(Error::NoTab(tab))?;
                if out {
                    t.popped.insert(pane, by);
                    // Out of the tab, it can't fill it.
                    if t.focus == Some(pane) {
                        (t.focus, t.focus_by) = (None, None);
                    }
                } else {
                    t.popped.remove(&pane);
                }
                Ok(vec![])
            }
            SetOption { scope, name, value } => {
                match scope {
                    OptionScope::Global => {}
                    OptionScope::Session(s) => _ = self.session(s)?,
                    OptionScope::Tab(t) => _ = self.tab(t)?,
                    OptionScope::Pane(p) => _ = self.tab_of(p)?,
                }
                let map = self.options.map_mut(scope);
                match value {
                    Some(v) => _ = map.insert(name, v),
                    None => _ = map.remove(&name),
                }
                Ok(vec![])
            }
        }
    }

    /// Grow any tab smaller than its tree's minimum size.
    fn fit_tabs(&mut self) {
        for t in self.tabs.values_mut() {
            let (cols, rows) = t.root.min_size();
            t.cols = t.cols.max(cols);
            t.rows = t.rows.max(rows);
        }
    }

    /// Drop options whose session, tab or pane has gone (and empty maps).
    fn prune_options(&mut self) {
        let panes: std::collections::HashSet<PaneId> = self.panes().into_iter().collect();
        let sessions: Vec<SessionId> = self.sessions.iter().map(|s| s.id).collect();
        let o = &mut self.options;
        o.sessions.retain(|s, m| sessions.contains(s) && !m.is_empty());
        o.tabs.retain(|t, m| self.tabs.contains_key(t) && !m.is_empty());
        o.panes.retain(|p, m| panes.contains(p) && !m.is_empty());
    }

    /// A client shows `tab` in a `cols`×`rows` cell area. With `claim`, its
    /// size becomes the tab's; otherwise it only does if the client already
    /// owns the tab or nobody does. Returns whether anything changed.
    pub fn view(
        &mut self,
        client: ClientId,
        tab: TabId,
        cols: u16,
        rows: u16,
        zoom: Option<PaneId>,
        claim: bool,
    ) -> Result<bool, Error> {
        let t = self.tabs.get_mut(&tab).ok_or(Error::NoTab(tab))?;
        if !(claim || t.owner.is_none() || t.owner == Some(client)) {
            return Ok(false);
        }
        let zoom = zoom.filter(|p| t.root.contains(*p) && t.root.panes().len() > 1);
        // Never smaller than the tree: a client too small for it sees a
        // bigger tab, as tmux does.
        let (min_cols, min_rows) = t.root.min_size();
        let next = (cols.max(2).max(min_cols), rows.max(1).max(min_rows), Some(client), zoom);
        // A focus is its holder's view: anyone else taking the tab, or the
        // holder zooming to another pane (a phone's tap), ends it.
        let unfocus = t.focus.is_some() && (t.focus_by != Some(client) || zoom.is_some_and(|z| Some(z) != t.focus));
        if unfocus {
            (t.focus, t.focus_by) = (None, None);
        }
        if (t.cols, t.rows, t.owner, t.zoom) == next {
            if unfocus {
                self.rev += 1;
            }
            return Ok(unfocus);
        }
        (t.cols, t.rows, t.owner, t.zoom) = next;
        self.rev += 1;
        Ok(true)
    }

    /// A screen that doesn't hold `tab`'s size showed it or picked a pane
    /// in it (#473, #439): a focus the holder set ends, and the size stays.
    pub fn end_focus_for(&mut self, client: ClientId, tab: TabId) -> bool {
        let Some(t) = self.tabs.get_mut(&tab) else { return false };
        if t.owner == Some(client) || t.focus.is_none() {
            return false;
        }
        (t.focus, t.focus_by) = (None, None);
        self.rev += 1;
        true
    }

    /// A client went away: its tabs keep their size until someone else
    /// views them.
    pub fn release(&mut self, client: ClientId) -> bool {
        let mut changed = false;
        for t in self.tabs.values_mut() {
            if t.owner == Some(client) {
                t.owner = None;
                t.zoom = None;
                changed = true;
            }
            if t.focus_by == Some(client) {
                (t.focus, t.focus_by) = (None, None);
                changed = true;
            }
            // Its pop-out windows closed: those panes come back (#497).
            let n = t.popped.len();
            t.popped.retain(|_, by| *by != Some(client));
            changed |= t.popped.len() != n;
        }
        if changed {
            self.rev += 1;
        }
        changed
    }

    pub fn layout(&self, tab: TabId) -> Result<Layout, Error> {
        let t = self.tab(tab)?;
        Ok(match t.focus.or(t.zoom) {
            Some(p) => Layout { panes: vec![(p, Rect { x: 0, y: 0, cols: t.cols, rows: t.rows })], splits: vec![] },
            None => layout::layout(&t.root, t.cols, t.rows),
        })
    }

    /// The size every visible pane should have. Panes hidden behind a focus
    /// or a zoom are left out, so they keep their last size.
    pub fn pane_rects(&self) -> BTreeMap<PaneId, Rect> {
        self.tabs.keys().flat_map(|t| self.layout(*t).unwrap().panes).collect()
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for t in self.tabs.values() {
            t.root.validate().map_err(|e| format!("tab {}: {e}", t.id))?;
            for p in t.root.panes() {
                if !seen.insert(p) {
                    return Err(format!("pane {p} is in two tabs"));
                }
            }
            if t.zoom.is_some_and(|z| !t.root.contains(z)) {
                return Err(format!("tab {} zooms a pane it doesn't have", t.id));
            }
            if t.focus.is_some_and(|f| !t.root.contains(f)) {
                return Err(format!("tab {} focuses a pane it doesn't have", t.id));
            }
            let homes = self.sessions.iter().filter(|s| s.tabs.contains(&t.id)).count();
            if homes != 1 {
                return Err(format!("tab {} is in {homes} sessions", t.id));
            }
        }
        for s in &self.sessions {
            if s.tabs.is_empty() {
                return Err(format!("session {} has no tabs", s.id));
            }
            if let Some(t) = s.tabs.iter().find(|t| !self.tabs.contains_key(t)) {
                return Err(format!("session {} lists missing tab {t}", s.id));
            }
        }
        Ok(())
    }
}

/// `panes` (in reading order) laid out as `preset`, normalized.
fn arrange(panes: &[PaneId], preset: Preset, main: Option<PaneId>, next_id: &mut impl FnMut() -> NodeId) -> Node {
    use crate::tree::{Child, Dir};
    let mut split = |dir, nodes: Vec<(f64, Node)>| -> Node {
        if nodes.len() == 1 {
            return nodes.into_iter().next().unwrap().1;
        }
        let children = nodes.into_iter().map(|(weight, node)| Child { weight, node }).collect();
        Node::Split { id: next_id(), dir, children }
    };
    let even = |ps: &[PaneId]| ps.iter().map(|p| (1.0, Node::pane(*p))).collect::<Vec<_>>();
    let mut root = match preset {
        Preset::Columns => split(Dir::Row, even(panes)),
        Preset::Grid => {
            let c = (panes.len() as f64).sqrt().ceil().max(1.0) as usize;
            let rows: Vec<(f64, Node)> = panes.chunks(c).map(|r| (1.0, split(Dir::Row, even(r)))).collect();
            split(Dir::Column, rows)
        }
        Preset::MainStack => {
            let main = main.or(panes.first().copied()).expect("a tab has a pane");
            let rest: Vec<PaneId> = panes.iter().copied().filter(|p| *p != main).collect();
            match rest.len() {
                0 => Node::pane(main),
                1 => split(Dir::Row, even(&[main, rest[0]])),
                _ => {
                    let stack = split(Dir::Column, even(&rest));
                    split(Dir::Row, vec![(0.6, Node::pane(main)), (0.4, stack)])
                }
            }
        }
    };
    root.normalize();
    root
}
