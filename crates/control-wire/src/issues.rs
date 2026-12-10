//! Native issues (M195, platform step 6): a project's own issues, numbered
//! per project, with a timeline, search and export, and where a project's
//! "new issue" goes (its issue home). The platform keeps them
//! (`crate::db::issues` there); an issue's comments are the messages of its
//! object thread (M196, [`crate::chat`]).
//!
//! A project in a path is its id (`prj_…`), or `personal` for the
//! reader's own. New with M195, so nothing older reads them; the web
//! client's copy is generated (`just proto-ts`, the `ts` feature).

use serde::{Deserialize, Serialize};

/// Whose a project is: [`crate::projects`]' now, kept here for the code
/// that names it from before.
pub use crate::projects::ProjectOwner;

/// The agent that wrote something for its owner (M197), labelled
/// "<owner>'s agent on <machine>": chat's.
pub use crate::chat::ChatAgent;

/// `GET`: a project's issues ([`IssueQuery`]), answered [`IssueList`];
/// `POST` [`NewIssue`]: open one, answered [`Issue`].
pub const PROJECT_ISSUES: &str = "/api/projects/{project}/issues";
/// `GET`: one of a project's issues by its number, [`Issue`].
pub const PROJECT_ISSUE: &str = "/api/projects/{project}/issues/{number}";
/// `GET ?format=json|md`: every issue in a project with its timeline and
/// comments, [`IssueExport`] or Markdown.
pub const PROJECT_ISSUES_EXPORT: &str = "/api/projects/{project}/issues/export";
/// `GET`: where a project's "new issue" goes, [`IssueHome`]; `PUT`
/// [`IssueHomeChange`] changes it.
pub const PROJECT_ISSUE_HOME: &str = "/api/projects/{project}/issue-home";
/// `GET`: an issue by its id, [`Issue`]; `PATCH` [`IssuePatch`], answered
/// [`IssuePatched`].
pub const ISSUE: &str = "/api/issues/{id}";
/// `GET`: an issue's timeline, [`IssueEvents`].
pub const ISSUE_EVENTS: &str = "/api/issues/{id}/events";

/// A machine's agents' (M200), signed by the machine: the same reads and
/// writes, each checked against its owner's role and the machine's grants
/// (M197: `threads.read` to read, `issues.write` to write). `GET
/// ?project=&session_project=&repo=`: the project an agent's `#N` means,
/// and where its new issues go, [`IssueHome`]: `project` (an id or
/// `personal`: the call's, or its block's), else `session_project` (the
/// agent's session's), else the one `repo` (`owner/name`) is linked to,
/// else, on a team's machine, the team's default project (where a team's
/// Docs live too, Arugula #862), else the owner's personal one. Its `rule`
/// says which answered.
pub const AGENT_ISSUE_HOME: &str = "/api/daemon/issue-home";
/// [`PROJECT_ISSUES`], [`PROJECT_ISSUE`], [`ISSUE`] and [`ISSUE_EVENTS`]
/// for a machine's agents. Comments are posted to the issue's thread
/// (`chat::agent_messages` with its id).
pub const AGENT_PROJECT_ISSUES: &str = "/api/daemon/projects/{project}/issues";
pub const AGENT_PROJECT_ISSUE: &str = "/api/daemon/projects/{project}/issues/{number}";
pub const AGENT_ISSUE: &str = "/api/daemon/issues/{id}";
pub const AGENT_ISSUE_EVENTS: &str = "/api/daemon/issues/{id}/events";

/// [`AGENT_PROJECT_ISSUES`] for `project`.
pub fn agent_project_issues(project: &str) -> String {
    format!("/api/daemon/projects/{project}/issues")
}

/// [`AGENT_PROJECT_ISSUE`] for `project`'s `number`.
pub fn agent_project_issue(project: &str, number: u64) -> String {
    format!("/api/daemon/projects/{project}/issues/{number}")
}

/// [`AGENT_ISSUE`] for `id`.
pub fn agent_issue(id: &str) -> String {
    format!("/api/daemon/issues/{id}")
}

/// [`AGENT_ISSUE_EVENTS`] for `id`.
pub fn agent_issue_events(id: &str) -> String {
    format!("/api/daemon/issues/{id}/events")
}

/// [`AGENT_ISSUE_HOME`]'s query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentIssueHomeQuery {
    #[serde(default)]
    pub project: Option<String>,
    /// The project the agent's session is in. An older control ignores it
    /// and answers by `repo`, which the machine sends beside it.
    #[serde(default)]
    pub session_project: Option<String>,
    #[serde(default)]
    pub repo: Option<String>,
}

/// The longest title, in characters, and the longest body, in bytes:
/// GitHub's, so an issue can go there (M205).
pub const TITLE_MAX: usize = 256;
pub const BODY_MAX: usize = 65_536;
/// The longest label, in characters; the most labels and assignees an
/// issue has.
pub const LABEL_MAX: usize = 50;
pub const LABELS_MAX: usize = 50;
pub const ASSIGNEES_MAX: usize = 10;

/// Where an issue was exported to on GitHub (M205).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueGithub {
    /// `owner/name`.
    pub repo: String,
    pub number: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
// The daemon's forge `Issue` (a GitHub issue block's) is another type, so
// the web client's copy is `NativeIssue`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "NativeIssue"))]
pub struct Issue {
    /// `iss_` and 32 hex characters.
    pub id: String,
    pub project: String,
    /// Its number in the project.
    pub number: u64,
    pub title: String,
    pub body: String,
    /// `open` or `closed`.
    pub state: String,
    /// A closed one's: `completed`, `not_planned` or `duplicate`.
    pub close_reason: Option<String>,
    /// The account that opened it (an agent's owner's), or "" once it's
    /// deleted, or for one an agent session opened.
    pub author: String,
    /// The agent that opened it for its owner; or the agent session that
    /// opened it as itself (aru-115), its `machine` the session's id
    /// (`ses_…`) and its name `Agent session <id>`.
    pub agent: Option<ChatAgent>,
    pub labels: Vec<String>,
    /// Accounts.
    pub assignees: Vec<String>,
    pub github: Option<IssueGithub>,
    pub created_at: u64,
    pub updated_at: u64,
    pub closed_at: Option<u64>,
    /// Who closed a closed one (an agent's owner's account), as its latest
    /// `closed` event says: a list's row names them (UI audit #163).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub closed_by: Option<String>,
    /// The agent that closed it for its owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub closed_by_agent: Option<ChatAgent>,
}

/// `GET /api/projects/{project}/issues`'s query. Each that's given narrows
/// the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueQuery {
    /// `open` (when not given), `closed` or `all`.
    #[serde(default)]
    pub state: Option<String>,
    /// Labels, comma-separated: issues with every one.
    #[serde(default)]
    pub labels: Option<String>,
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    /// Search words, in the title or the body: each one (`dep*`: a word
    /// starting with `dep`).
    #[serde(default)]
    pub q: Option<String>,
    /// Issues numbered below this: the next page.
    #[serde(default)]
    pub before: Option<u64>,
    /// At most this many (default 50, at most 200).
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueList {
    /// The project's id (`personal` resolved).
    pub project: String,
    /// Newest (highest number) first.
    pub issues: Vec<Issue>,
    /// There are more past the last one (`before` its number).
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "NewNativeIssue"))]
pub struct NewIssue {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub labels: Vec<String>,
    /// Accounts, each a member of the project.
    #[serde(default)]
    pub assignees: Vec<String>,
}

/// A change to an issue's labels or assignees: the whole list, or some
/// added or taken off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum IssueListEdit {
    Set(Vec<String>),
    Add(Vec<String>),
    Remove(Vec<String>),
}

/// `PATCH /api/issues/{id}`: what's given changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssuePatch {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    /// `open` or `closed`.
    #[serde(default)]
    pub state: Option<String>,
    /// Why it's closed (with `state: closed`): `completed` (when not
    /// given), `not_planned` or `duplicate`.
    #[serde(default)]
    pub reason: Option<String>,
    /// What the closer went with for the issue's open ask (with `state:
    /// closed`): one of its options, or words of its own. Stored on the ask
    /// as it clears, and the line telling its person says it instead of the
    /// recommendation (Arugula #1871).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub picked: Option<String>,
    #[serde(default)]
    pub labels: Option<IssueListEdit>,
    #[serde(default)]
    pub assignees: Option<IssueListEdit>,
}

/// An event on an issue's timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueEvent {
    /// Orders an issue's events.
    pub id: u64,
    /// `opened`, `edited`, `closed`, `reopened`, `labelled`, `unlabelled`,
    /// `assigned`, `unassigned` or `exported`.
    pub kind: String,
    /// The account that did it (an agent's owner's), or "" once it's
    /// deleted.
    pub actor: String,
    pub agent: Option<ChatAgent>,
    pub at: u64,
    /// `edited`: `title` (the old one) and/or `body: true`; `closed`:
    /// `reason`; `labelled`/`unlabelled`: `label`;
    /// `assigned`/`unassigned`: `assignee`; `exported`: `repo`, `number`.
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub detail: serde_json::Value,
}

/// What a patch made of the issue, and the events it wrote (none when
/// nothing changed).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssuePatched {
    pub issue: Issue,
    pub events: Vec<IssueEvent>,
    /// What the patch did that the issue alone doesn't say (Arugula #2096):
    /// the open asks its close cleared unanswered. None from a server
    /// before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub said: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueEvents {
    pub issue: String,
    /// Oldest first.
    pub events: Vec<IssueEvent>,
}

/// Where a project's "new issue" goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueHome {
    pub project: String,
    /// The project's name (an older control sends none).
    #[serde(default)]
    pub name: String,
    /// `native` (the platform's own issues) or `github` (its linked repo).
    pub home: String,
    /// Someone chose it; otherwise it's the default: `github` while the
    /// project has a linked repo, `native` when it has none.
    pub chosen: bool,
    /// The project's linked repos (`owner/name`).
    pub repos: Vec<String>,
    /// How many native issues it has.
    pub native_issues: u64,
    /// It has issues in both places: native ones and a linked repo. The
    /// page says so.
    pub both: bool,
    /// Every label on its native issues, open or closed, sorted: what the
    /// label menus offer (UI audit #163).
    #[serde(default)]
    pub labels: Vec<String>,
    /// A team's project, not its owner's personal one: where a team's Docs
    /// live (Arugula #862). An older control sends none, which a machine
    /// reads as not a team's.
    #[serde(default)]
    pub team: bool,
    /// Whose project it is: a team's or a person's own. It replaces `team`
    /// as the test of a team's project; an older control sends none, and a
    /// machine reads `team` then. `team` stays for a release, for older
    /// machines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub owner: Option<ProjectOwner>,
    /// Which step chose the project, for [`AGENT_ISSUE_HOME`]. An older
    /// control sends none; the machine then says its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub rule: Option<IssueHomeRule>,
}

/// The steps that choose an agent's project, in order: the first that has
/// one answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum IssueHomeRule {
    /// The call named it.
    Explicit,
    /// The agent's block was started on one of its issues (`work.project`).
    Block,
    /// The agent's session is in it.
    Session,
    /// The clone's GitHub repo is linked to it.
    Repo,
    /// None of those: the owner's default project.
    Default,
}

impl IssueHome {
    /// A team's project: `owner` when control sent one, else `team`.
    pub fn is_team(&self) -> bool {
        self.owner.as_ref().map_or(self.team, ProjectOwner::is_team)
    }
}

/// `PUT /api/projects/{project}/issue-home`: `native`, `github` (only with
/// a linked repo), or `None` for the default again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueHomeChange {
    pub home: Option<String>,
}

/// `GET /api/projects/{project}/issues/export?format=`: `json` (when not
/// given) or `md`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueExportQuery {
    #[serde(default)]
    pub format: Option<String>,
}

/// A comment on an issue: a message in its thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueComment {
    /// Its number in the thread.
    pub seq: i64,
    /// The account that wrote it, or "": a deleted account's, or one
    /// nobody here wrote (then `via` says who did).
    pub author: String,
    pub agent: Option<ChatAgent>,
    pub at: u64,
    pub text: String,
    /// Lines it quoted from a pane.
    pub quote: Option<String>,
    pub edited: Option<u64>,
    /// As its message's [`via`](crate::chat::ChatMessage::via): with no
    /// author, Arugula's own post (`system`, a session's card or ask),
    /// GitHub's (`github:<login>`), CI's (`ci:<source>`) or what an agent
    /// session said (`said:<ses>`) (Arugula #626).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub via: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ExportedIssue {
    pub issue: Issue,
    pub events: Vec<IssueEvent>,
    /// Oldest first; deleted ones left out.
    pub comments: Vec<IssueComment>,
}

/// Someone an export names, with what they're called now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ExportedPerson {
    pub account: String,
    pub name: String,
}

/// Every issue in a project, by number, with its timeline and comments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IssueExport {
    pub project: String,
    pub project_name: String,
    pub exported_at: u64,
    pub issues: Vec<ExportedIssue>,
    /// Everyone it names (authors, actors, assignees, commenters).
    pub people: Vec<ExportedPerson>,
    /// The comments were left out: they're in chat, which is off for the
    /// reader (Arugula #746). Absent when they're there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub comments_in_chat: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An older control sends no `owner`: `team` says then. A newer one's
    /// `owner` wins.
    #[test]
    fn an_issue_home_parses_with_and_without_its_owner() {
        let older = serde_json::json!({ "project": "prj_t", "name": "Acme", "home": "native", "chosen": false,
            "repos": [], "native_issues": 0, "both": false, "labels": [], "team": true });
        let home: IssueHome = serde_json::from_value(older.clone()).unwrap();
        assert_eq!((home.owner.as_ref(), home.is_team()), (None, true));
        assert!(serde_json::to_value(&home).unwrap().get("owner").is_none(), "none isn't sent");

        let mut newer = older;
        newer["owner"] = serde_json::json!({ "kind": "team", "id": "tm_1", "name": "Acme" });
        let home: IssueHome = serde_json::from_value(newer.clone()).unwrap();
        assert_eq!(home.owner, Some(ProjectOwner::Team { id: "tm_1".into(), name: "Acme".into() }));
        assert_eq!(serde_json::to_value(&home).unwrap(), newer, "it goes back as it came");

        newer["owner"] = serde_json::json!({ "kind": "personal", "account": "acc_1" });
        let home: IssueHome = serde_json::from_value(newer).unwrap();
        assert!(!home.is_team(), "owner wins over team");
    }

    /// An older control sends no `rule`; a newer one says which step chose.
    #[test]
    fn an_issue_home_parses_with_and_without_its_rule() {
        let older = serde_json::json!({ "project": "prj_1", "home": "native", "chosen": false,
            "repos": [], "native_issues": 0, "both": false });
        let home: IssueHome = serde_json::from_value(older.clone()).unwrap();
        assert_eq!(home.rule, None);
        assert!(serde_json::to_value(&home).unwrap().get("rule").is_none(), "none isn't sent");

        let mut newer = older;
        for (said, rule) in [
            ("explicit", IssueHomeRule::Explicit),
            ("block", IssueHomeRule::Block),
            ("session", IssueHomeRule::Session),
            ("repo", IssueHomeRule::Repo),
            ("default", IssueHomeRule::Default),
        ] {
            newer["rule"] = said.into();
            let home: IssueHome = serde_json::from_value(newer.clone()).unwrap();
            assert_eq!(home.rule, Some(rule), "{said}");
            assert_eq!(serde_json::to_value(&home).unwrap()["rule"], said);
        }

        let q: AgentIssueHomeQuery = serde_json::from_value(serde_json::json!({ "repo": "acme/app" })).unwrap();
        assert_eq!((q.session_project, q.repo.as_deref()), (None, Some("acme/app")), "an older machine's query");
    }
}
