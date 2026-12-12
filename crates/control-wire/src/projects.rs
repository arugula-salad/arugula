//! Who's reading the platform page, and their projects (M150, "The project is
//! the unit of platform sharing"): their personal project and each team's
//! default one, with the team's members as the platform's projection of the
//! roster keeps them. Read only here: rosters change in the shell, signed by
//! a device ("The platform page is on app.arugula.io, not on the keys'
//! origin").
//!
//! New with M150, so nothing older reads them; the web client's copy is
//! generated (`just proto-ts`, the `ts` feature).

use serde::{Deserialize, Serialize};

/// `GET /api/projects`: who's signed in, and their projects, theirs first.
pub const PROJECTS: &str = "/api/projects";

/// The write powers that do nothing at all for a viewer's agents (Arugula
/// #683): the platform refuses to give one over a project its giver only
/// views, 403 `viewer_write`, to a machine (`POST /api/grants`) or a
/// token (`POST /api/agent-tokens`, which leaves it out per project). The
/// one list: the platform's `WRITE_POWERS` says why each does nothing and
/// a test there checks it against this; `arugula grants add` checks its
/// list against it before giving anything; the web's `VIEWER_REFUSED`
/// (web/src/platform/settings/grants.ts) is its copy, which
/// [`tests::the_webs_refused_list_is_this_one`] keeps equal.
pub const VIEWER_REFUSED: [&str; 6] =
    ["issues.write", "docs.write", "trackers.write", "runs.start", "runs.command", "secrets.write"];

#[cfg(test)]
mod tests {
    /// The web client can't read a Rust constant, so its copy is checked
    /// here: the one line that defines it, as this list would write it.
    #[test]
    fn the_webs_refused_list_is_this_one() {
        let path =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/src/platform/settings/grants.ts");
        let ts = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let want = format!(
            "export const VIEWER_REFUSED = [{}];",
            super::VIEWER_REFUSED.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>().join(", ")
        );
        assert!(ts.lines().any(|l| l == want), "{} must have the line\n{want}", path.display());
    }

    use super::{Project, ProjectCreate, ProjectOwner, ProjectOwnerRef, ProjectPatch};
    use serde_json::json;
    /// CI is "<source> CI", feedback's issues are "Arugula feedback", and
    /// the web client says the same (`ciWriter` in agent-label.ts).
    #[test]
    fn ci_names() {
        assert_eq!(super::ci_name("ci:chant").as_deref(), Some("chant CI"));
        assert_eq!(super::ci_name("ci:feedback").as_deref(), Some(super::FEEDBACK_WRITER));
        assert_eq!(super::ci_name("ci:"), None);
        assert_eq!(super::ci_name("github:x"), None);
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/src/shared/agent-label.ts");
        let ts = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let want = format!("source === {:?} ? {:?}", super::FEEDBACK_SOURCE, super::FEEDBACK_WRITER);
        assert!(ts.contains(&want), "{} must say {want}", path.display());
    }

    /// An older control's project has no `owner`, `slug` or `archived`, and
    /// goes back without them. A newer one's go back as they came.
    #[test]
    fn a_project_parses_with_and_without_its_owner() {
        let older = json!({ "id": "prj_1", "name": "Jake", "team": null });
        let p: Project = serde_json::from_value(older.clone()).unwrap();
        assert_eq!((&p.owner, &p.slug, p.archived), (&None, &None, false));
        assert_eq!(serde_json::to_value(&p).unwrap(), older, "nothing new is sent");

        let newer = json!({ "id": "prj_2", "name": "Acme", "team": { "id": "tm_1", "name": "Acme", "role": "owner",
            "members": [] }, "owner": { "kind": "team", "id": "tm_1", "name": "Acme" }, "slug": "acme",
            "archived": true });
        let p: Project = serde_json::from_value(newer.clone()).unwrap();
        assert_eq!(p.owner, Some(ProjectOwner::Team { id: "tm_1".into(), name: "Acme".into() }));
        assert_eq!(
            (p.slug.as_deref(), p.archived, p.team.as_ref().map(|t| t.id.as_str())),
            (Some("acme"), true, Some("tm_1"))
        );
        assert_eq!(serde_json::to_value(&p).unwrap(), newer, "it goes back as it came");
    }

    #[test]
    fn a_new_project_and_a_patch_round_trip() {
        let team = json!({ "name": "Web", "owner": { "kind": "team", "id": "tm_1" }, "slug": "web" });
        let c: ProjectCreate = serde_json::from_value(team.clone()).unwrap();
        assert_eq!(c.owner, ProjectOwnerRef::Team { id: "tm_1".into() });
        assert_eq!(serde_json::to_value(&c).unwrap(), team);
        let mine = json!({ "name": "Notes", "owner": { "kind": "personal" } });
        let c: ProjectCreate = serde_json::from_value(mine.clone()).unwrap();
        assert_eq!((c.owner, c.slug), (ProjectOwnerRef::Personal, None));

        let p: ProjectPatch = serde_json::from_value(json!({})).unwrap();
        assert_eq!(p, ProjectPatch::default(), "nothing changes");
        assert_eq!(serde_json::to_value(&p).unwrap(), json!({}));
        let moved = json!({ "name": "Web app", "archived": false, "owner": { "kind": "personal" } });
        let p: ProjectPatch = serde_json::from_value(moved.clone()).unwrap();
        assert_eq!(
            p,
            ProjectPatch {
                name: Some("Web app".into()),
                archived: Some(false),
                owner: Some(ProjectOwnerRef::Personal)
            }
        );
        assert_eq!(serde_json::to_value(&p).unwrap(), moved);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "PlatformProjects"))]
pub struct Projects {
    pub me: Me,
    pub projects: Vec<Project>,
    /// Hosted workspaces are open to this person (M179's allowlist): only
    /// then does the shell offer to delegate a project to control (M178).
    /// A platform from before leaves it out.
    #[serde(default)]
    pub hosted: bool,
}

/// The signed-in person, as the hub knows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "PlatformMe"))]
pub struct Me {
    /// Control's id for the account.
    pub account: String,
    /// Its sign-in login (GitHub's), or "".
    pub login: String,
    /// The name it chose, else its login, else "".
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
// The daemon's `Project` (a pane's) is another type, so the web client's
// copy is `PlatformProject`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "PlatformProject"))]
pub struct Project {
    /// `prj_` and 32 hex characters.
    pub id: String,
    pub name: String,
    /// The team it's the default project of; `None` for the person's own.
    pub team: Option<ProjectTeam>,
    /// Whose it is: a team's or a person's own. An older control sends
    /// none, and a reader goes by `team` then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub owner: Option<ProjectOwner>,
    /// Its short name in links, unique among its owner's projects. An older
    /// control sends none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub slug: Option<String>,
    /// Its owner archived it. Its issues, Docs and boards stay.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub archived: bool,
}

/// Whose a project is. The web client has another `Owner` (a pane's), so
/// this one is named for what it owns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectOwner {
    /// A team's: its id and name.
    Team { id: String, name: String },
    /// A person's own: their account.
    Personal { account: String },
}

impl ProjectOwner {
    pub fn is_team(&self) -> bool {
        matches!(self, Self::Team { .. })
    }

    /// The team's id, when it's a team's.
    pub fn team_id(&self) -> Option<&str> {
        match self {
            Self::Team { id, .. } => Some(id),
            Self::Personal { .. } => None,
        }
    }
}

/// An owner named by what it is, without its name: a team by its id, or
/// the reader's own account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectOwnerRef {
    /// A team the reader owns.
    Team { id: String },
    /// The reader's own account.
    Personal,
}

/// `POST /api/projects` (Arugula #892): a new project. Only a team's owners
/// make one for the team; anyone makes their own. Who may read and write it
/// is its owner's: a team's roles, or only its person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectCreate {
    pub name: String,
    pub owner: ProjectOwnerRef,
    /// Its short name in links; when not given, control makes one from the
    /// name. Refused if the owner has a project with it already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub slug: Option<String>,
}

/// `PATCH /api/projects/{project}` (Arugula #892): what changes, the rest
/// as it was. Anyone who may write the project renames it. Only its owner
/// archives it or moves it: a team's owners, or its person for their own;
/// a move needs the same of the new owner. Access stays the owner's, so a
/// move gives it to the new one's people. Its issues keep their numbers,
/// and its Docs, boards, linked repos and workspaces go with it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub name: Option<String>,
    /// Archive it, or bring it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub archived: Option<bool>,
    /// Move it to this owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub owner: Option<ProjectOwnerRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectTeam {
    pub id: String,
    pub name: String,
    /// The reader's role in it: `owner`, `editor` or `viewer`.
    pub role: String,
    pub members: Vec<ProjectMember>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectMember {
    pub account: String,
    /// What the roster calls them.
    pub name: String,
    pub role: String,
}

/// `GET /api/projects/{project}/repos` (M163): the GitHub repos linked to a
/// project, for its members. `POST` links one ([`LinkRepo`]) and `DELETE
/// /api/projects/{project}/repos/{owner}/{name}` unlinks it. `{project}` is
/// a project's id, or `personal` for the caller's own.
pub const PROJECT_REPOS: &str = "/api/projects/{project}/repos";

/// `POST /api/daemon/projects/{project}/split/plan` (Arugula #973): the
/// split planner's `/api/projects/{project}/split/plan` for a machine's
/// agents, acting as its owner with the machine's read grant over the
/// project. It only plans: moving work between projects is the person's
/// (the CLI's `--yes`, or the page), so there's no machine route for the
/// move. The body and answer are the planner's (the web's
/// `platform/move/plan.ts`).
pub const AGENT_SPLIT_PLAN: &str = "/api/daemon/projects/{project}/split/plan";

/// [`AGENT_SPLIT_PLAN`] for `project`.
pub fn agent_split_plan(project: &str) -> String {
    format!("/api/daemon/projects/{project}/split/plan")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LinkedRepos {
    /// The project's id (`personal` asked is answered with the real one).
    pub project: String,
    pub repos: Vec<LinkedRepo>,
}

/// A repo linked to a project, or unlinked and waiting for the purge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LinkedRepo {
    /// GitHub's id for it.
    pub repo_id: u64,
    /// `OWNER/NAME`.
    pub full_name: String,
    pub private: bool,
    /// Who linked it (an account id), when that account is still there.
    pub linked_by: Option<String>,
    pub linked_at: u64,
    /// When it was unlinked: nothing is read from GitHub for it since.
    pub unlinked_at: Option<u64>,
    /// When its rows go, unless it's linked again first.
    pub purge_after: Option<u64>,
    /// The project mirrors its PRs' and issues' bodies and comments (M166).
    #[serde(default)]
    pub mirror_content: bool,
}

/// `PATCH /api/projects/{project}/repos/{owner}/{name}` (M166): a linked
/// repo's settings; the answer is its [`LinkedRepo`]. `mirror_content`
/// on keeps its PRs' and issues' bodies and comments on the platform
/// (search finds their text); off deletes them at once. Turning it on
/// takes what linking takes: a member who maintains the repo on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RepoSettings {
    pub mirror_content: bool,
}

/// `POST /api/projects/{project}/repos`: link `OWNER/NAME`. A project
/// member who is an admin or maintainer of it on GitHub may. When the
/// GitHub App isn't installed where it lives, the answer is a 409 with
/// `reason: "install_app"` and `install_url`, GitHub's page to install it,
/// which brings them back to the project's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LinkRepo {
    pub repo: String,
}

/// `GET /api/projects/{project}/items` (M165): a project's PRs and issues
/// from its linked repos, last updated first, each checked against the
/// reader's own GitHub access. A query narrows it: `repo` (`OWNER/NAME`),
/// `kind` (`pr`, `issue`), `state` (`open`, `closed`, `merged`), `author`
/// and `review_requested` (GitHub logins), `q` (text in the title, or in
/// the body, comments and reviews of a repo that mirrors content) and
/// `limit` (at most 200, 100 by default).
pub const PROJECT_ITEMS: &str = "/api/projects/{project}/items";

/// `GET /api/forge/items/{id}`: one item, [`ForgeItem`]; `/checks` its head
/// commit's checks ([`ForgeChecks`]) and `/events` what happened to it
/// ([`ForgeEvents`]). An item the reader may not see is no item at all to
/// them (404).
pub const FORGE_ITEM: &str = "/api/forge/items/{id}";
pub const FORGE_ITEM_CHECKS: &str = "/api/forge/items/{id}/checks";
pub const FORGE_ITEM_EVENTS: &str = "/api/forge/items/{id}/events";
/// `GET /api/forge/items/{id}/content` (M166): its body, comments, reviews'
/// text and review comments ([`ForgeContent`]), through the same check:
/// from GitHub (kept a few minutes in memory), or from the mirror for a
/// repo whose project mirrors content.
pub const FORGE_ITEM_CONTENT: &str = "/api/forge/items/{id}/content";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeItems {
    /// The project's id (`personal` asked is answered with the real one).
    pub project: String,
    pub items: Vec<ForgeItem>,
    /// The project's linked repos whose items the reader may not see, and
    /// why: their names are the project's, which its members see anyway.
    pub withheld: Vec<WithheldRepo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WithheldRepo {
    /// `OWNER/NAME`.
    pub repo: String,
    /// `no_github` (the reader didn't sign in to control with GitHub),
    /// `no_access` (GitHub doesn't give them access), `busy` (too many
    /// lookups lately: it shows again within the hour), `unsure` (GitHub
    /// couldn't be asked just now: it's asked again next time) or `no_app`
    /// (this control has no GitHub App to ask with).
    pub why: String,
}

fn github() -> String {
    "github".to_owned()
}

/// A PR or an issue, as metadata: never its body. A Plane item (#420) is
/// one too, with `provider` `plane`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeItem {
    /// The platform's id: `fi_` and 32 hex characters.
    pub id: String,
    /// `OWNER/NAME`; none for a Plane item.
    #[serde(default)]
    pub repo: Option<String>,
    /// A Plane item's sequence id (`ALL-2212` is 2212).
    pub number: u64,
    /// `github` or `plane`; an older platform's items are GitHub's.
    #[serde(default = "github")]
    pub provider: String,
    /// A Plane item's project key (`ALL`).
    #[serde(default)]
    pub identifier: Option<String>,
    /// A Plane item's state as Plane names it (`In Review`) and its group
    /// (`backlog`, `unstarted`, `started`, `completed` or `cancelled`).
    #[serde(default)]
    pub state_name: Option<String>,
    #[serde(default)]
    pub state_group: Option<String>,
    /// A Plane item's type (`Epic`, `Task`), when its project has types.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
    /// The names of the modules a Plane item is in; its `labels` are names too.
    #[serde(default)]
    pub modules: Vec<String>,
    /// A Plane item's page in Plane.
    #[serde(default)]
    pub url: Option<String>,
    /// `pr` or `issue`.
    pub kind: String,
    /// `open`, `closed` or `merged`.
    pub state: String,
    pub title: String,
    pub labels: Vec<String>,
    /// The author's GitHub login.
    pub author: Option<String>,
    pub assignees: Vec<String>,
    /// Requested reviewers' logins.
    pub reviewers: Vec<String>,
    pub draft: bool,
    pub merge_state: Option<String>,
    pub head_ref: Option<String>,
    pub head_sha: Option<String>,
    pub base_ref: Option<String>,
    /// GitHub's times, in milliseconds.
    pub created_at: u64,
    pub updated_at: u64,
    /// An open PR in its branch's merge queue: from GitHub's `enqueued`,
    /// until `dequeued` or it closes (Arugula #878). An older platform
    /// doesn't say, so false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub queued: bool,
    /// When it last entered the merge queue, in milliseconds: GitHub's
    /// `enqueued`, as the platform heard it (Arugula #766). Kept after it
    /// leaves, so a reader tells how long it was queued from `left_queue`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub queued_since: Option<u64>,
    /// Why it last left the merge queue unmerged: GitHub's `dequeued`.
    /// Cleared by the next `enqueued` and by a merge; it stays after a
    /// close, so the row still says why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub left_queue: Option<LeftQueue>,
}

impl LeftQueue {
    /// The reason in a reader's words, lower case with spaces:
    /// `checks timed out`. One GitHub adds later reads the same way.
    pub fn words(&self) -> String {
        self.reason.to_lowercase().replace('_', " ")
    }
}

/// A PR's last unmerged exit from its merge queue (Arugula #766).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LeftQueue {
    /// GitHub's `reason` as it came, in upper case: `CHECKS_TIMED_OUT`,
    /// `CHECKS_FAILED`, `MERGE_CONFLICT`, `MANUAL`, `BRANCH_PROTECTIONS`,
    /// `GIT_TREE_INVALID`, `INVALID_MERGE_COMMIT`, `UNKNOWN_REMOVAL_REASON`.
    /// One GitHub adds later is kept as it is.
    pub reason: String,
    /// When the platform heard it, in milliseconds.
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeChecks {
    pub item: String,
    /// The head commit they're on; `None` for an issue.
    pub head_sha: Option<String>,
    pub checks: Vec<ForgeCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeCheck {
    /// `check_run` or `status`.
    pub kind: String,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub url: Option<String>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeEvents {
    pub item: String,
    pub events: Vec<ForgeEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeEvent {
    pub id: String,
    pub kind: String,
    /// Who did it: a GitHub login.
    pub actor: Option<String>,
    /// A review's state (`approved`, `changes_requested`, `commented`).
    pub review_state: Option<String>,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeContent {
    pub item: String,
    /// `github` (read now, or a few minutes ago) or `mirror`.
    pub from: String,
    pub body: Option<ForgeText>,
    /// Comments, reviews' text and review comments, oldest first. A review
    /// comment's thread is the ones whose `reply_to` is its `id`.
    pub comments: Vec<ForgeText>,
}

/// A body, a comment, a review's text or a review comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeText {
    /// `body`, `comment`, `review` or `review_comment`.
    pub kind: String,
    /// GitHub's id: the PR's or issue's for a body.
    pub id: u64,
    /// A GitHub login.
    pub author: Option<String>,
    /// Markdown, as GitHub has it.
    pub body: String,
    /// A review comment's file and line.
    pub path: Option<String>,
    pub line: Option<u64>,
    /// The review comment it answers.
    pub reply_to: Option<u64>,
    /// GitHub's times, in milliseconds.
    pub created_at: u64,
    pub updated_at: u64,
}

/// `GET /api/forge/repos/{owner}/{name}` (M170): whether a GitHub repo is
/// linked to a project the reader may read it in, so a machine keeps its
/// blocks' drafts for it on the platform. Always a 200: `linked: false`
/// for a repo nobody linked, one linked to a project the reader isn't in,
/// and one they may not read (then `why`, as [`WithheldRepo`]'s, when it's
/// their project's).
pub const FORGE_REPO: &str = "/api/forge/repos/{owner}/{name}";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeRepo {
    /// `OWNER/NAME`, as asked.
    pub repo: String,
    pub linked: bool,
    /// The project it's linked to, when it's linked for the reader.
    #[serde(default)]
    pub project: Option<String>,
    /// GitHub's id for it, likewise.
    #[serde(default)]
    pub repo_id: Option<u64>,
    #[serde(default)]
    pub why: Option<String>,
    /// M172: the reader's GitHub login, when it's linked for them: who
    /// "you" are to a block pinned to one of its items, which reads no
    /// GitHub of its own.
    #[serde(default)]
    pub login: Option<String>,
    /// The reader's role in the project it's linked to (`owner`, `editor`
    /// or `viewer`), when it's linked for them: a viewer's machine makes
    /// no drafts on the platform, so its blocks raise only the owner's own.
    /// Absent from a control before this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// #427: the ways the repository lets a pull request be merged, in the
    /// `merge` method's words (`merge`, `squash`, `rebase`), read from
    /// GitHub with the App and kept an hour, for a block pinned to one of
    /// its items, which reads no GitHub of its own. Absent until known;
    /// empty when GitHub won't say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_styles: Option<Vec<String>>,
}

/// Drafts (M170): a comment, a review or a new issue on a linked repo,
/// written by a person or by an agent on their machine, waiting for a
/// person to send it (M168). A draft is read by the people who may read
/// its repo's items (M165) in the repo's project; its author or any of
/// them may discard it.
///
/// - `POST /api/forge/drafts` ([`NewDraft`]) makes one, answered
///   [`DraftCreated`]. `GET` lists the reader's own, across projects.
/// - `GET /api/forge/drafts/{id}`: one ([`ForgeDraft`]); `POST
///   /api/forge/drafts/{id}/discard` discards it.
/// - `GET /api/projects/{project}/drafts`: a project's, and `GET
///   /api/forge/items/{id}/drafts` an item's.
///
/// Every list ([`ForgeDrafts`]) is the waiting ones, oldest first, unless
/// the query says `state` (`waiting`, `sent`, `discarded`, `failed` or
/// `all`); a project's takes `repo` (`OWNER/NAME`), `number` and `mine`
/// too.
pub const FORGE_DRAFTS: &str = "/api/forge/drafts";
pub const FORGE_DRAFT: &str = "/api/forge/drafts/{id}";
pub const FORGE_DRAFT_DISCARD: &str = "/api/forge/drafts/{id}/discard";
pub const PROJECT_DRAFTS: &str = "/api/projects/{project}/drafts";
pub const FORGE_ITEM_DRAFTS: &str = "/api/forge/items/{id}/drafts";

/// The longest body a draft takes: GitHub's own limit for a comment.
pub const MAX_DRAFT_BODY: usize = 65_536;

/// A draft to make. From a person (their own), or from a machine (an
/// agent's on it, for its owner: the platform records the machine, and
/// `agent` names the agent).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NewDraft {
    /// `OWNER/NAME`: a repo linked to a project the author is in.
    pub repo: String,
    /// The PR or issue; `None` for a new issue.
    #[serde(default)]
    pub number: Option<u64>,
    /// `comment`, `review` or `issue`.
    pub kind: String,
    /// A review's: `COMMENT`, `APPROVE` or `REQUEST_CHANGES`.
    #[serde(default)]
    pub event: Option<String>,
    /// A new issue's.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: String,
    /// The agent that wrote it (`mcp:claude-code`), from a machine.
    #[serde(default)]
    pub agent: Option<String>,
    /// A machine's own id for a draft it kept and now uploads: the same
    /// key makes no second draft, and is answered with the first. Only a
    /// machine gives one.
    #[serde(default)]
    pub import_key: Option<String>,
    /// Open on GitHub (M205): a native issue (`iss_…`) to send as a new
    /// issue, with `kind` `issue`. Its title and body are the issue's, read
    /// again when it's sent, and `repo` may be empty for its project's one
    /// linked repo. Sending it sets the issue's GitHub origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub native_issue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DraftCreated {
    pub draft: ForgeDraft,
    /// False when an `import_key` named one made before.
    pub created: bool,
}

/// What `POST /api/forge/drafts/{id}/discard` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DraftDiscarded {
    pub id: String,
    /// `discarded`.
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeDrafts {
    pub drafts: Vec<ForgeDraft>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ForgeDraft {
    /// The platform's id: `dft_` and 32 hex characters.
    pub id: String,
    pub project: String,
    /// `OWNER/NAME`.
    pub repo: String,
    pub repo_id: u64,
    pub number: Option<u64>,
    /// The mirrored item it's on, and its title, when the mirror has it.
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub item_title: Option<String>,
    /// `comment`, `review` or `issue`.
    pub kind: String,
    pub event: Option<String>,
    pub title: Option<String>,
    pub body: String,
    /// `waiting`, `sending` (a send holds it, M168), `sent`, `discarded`
    /// or `failed`.
    pub state: String,
    /// The person it's for: an account id.
    pub author: String,
    /// The agent that wrote it, and the machine it was on (an id, and its
    /// name when the machine is still there).
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub machine: Option<String>,
    #[serde(default)]
    pub machine_name: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub sent_at: Option<u64>,
    #[serde(default)]
    pub sent_url: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    /// The native issue it's for (M205): the issue itself (Open on
    /// GitHub, `kind` `issue`), or one of its comments (`kind` `comment`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub native_issue: Option<String>,
}

/// The inbox (M171): the PRs and issues that want something of the
/// reader, worked out and pushed by the platform from the mirror's rows,
/// for the same reasons a forge block asks for attention. Each entry is an
/// item and a reason ([`INBOX_REASONS`]); an item is in it while the
/// reason holds, and only for those the viewer check lets read its repo
/// (M165). Mentions and assignments on native issues, and mentions in an
/// item's thread, are entries too (M202), until they're called done; a
/// native issue's only for its project's members.
///
/// - `GET /api/inbox` ([`Inbox`]): the operation `inbox.list`. Newest
///   first, without the entries called done unless the query says
///   `done=true`; `limit` up to 500.
/// - `POST /api/inbox/{item}` ([`InboxMark`]): mark its entries (one
///   reason's, or all) seen or done, or not; answered [`InboxMarked`].
///   `{item}` is also an [`InboxItem`]'s id (Arugula #1430).
///
/// Its count changing is an `inbox` event on `GET /api/chat/live`
/// (`chat::ChatLive::Inbox`), so no client polls.
pub const INBOX: &str = "/api/inbox";
pub const INBOX_ITEM: &str = "/api/inbox/{item}";

/// Why an item is in an inbox: a review is requested from you, your PR's
/// checks failed, changes are requested on your PR, you're mentioned, an
/// issue is assigned to you, your PR merged or is approved and green (or
/// your issue closed), a draft on it waits for you to send, or you're
/// mentioned in its thread on the platform (M202: a mirrored item's; on a
/// native issue that's `mentioned`), or a run failed (M215).
pub const INBOX_REASONS: [&str; 9] = [
    "review_requested",
    "checks_failed",
    "changes_requested",
    "mentioned",
    "assigned",
    "done",
    "draft",
    "thread_mention",
    "run_failed",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Inbox {
    /// Today's list, unchanged, for apps released before `items` (One
    /// Inbox, Arugula #1428): removed once the oldest supported app reads
    /// `items`.
    pub entries: Vec<InboxEntry>,
    /// The one count (Arugula #1430): the open items whose `counts` is
    /// true. Every client shows this number and adds nothing to it. Seen
    /// doesn't lower it: an item counts until it clears. 0 from a server
    /// before it.
    #[serde(default)]
    pub count: u32,
    /// The one list: what needs the reader or names them, ranked by group
    /// ([`INBOX_GROUPS`]: Decide, then Names you, then Chat), oldest first
    /// within a group. One item per thing: a mention in a thread is its
    /// `mention` item, never also the thread's `thread_news`.
    #[serde(default)]
    pub items: Vec<InboxItem>,
    /// How many asks agents are handling among themselves (Arugula #1393):
    /// the reader's agents' asks that the agent that started them answers
    /// first, for ten minutes. Shown as a line, never counted.
    #[serde(default)]
    pub handled: u32,
    /// `count`, by project (Arugula #1433): the rail's project marks. Each
    /// counted item under its subject's project; one with no project (a
    /// DM) is in `count` alone, and a project with none isn't listed.
    /// Empty from a server before it.
    #[serde(default)]
    pub by_project: std::collections::BTreeMap<String, u32>,
}

/// An item's group, in the order the list shows them: `decide` (waiting
/// on the reader), `named` (names them), `chat` (a DM or a thread with
/// news), and `ready` (a finished turn, never counted).
pub const INBOX_GROUPS: [&str; 4] = ["decide", "named", "chat", "ready"];

/// An item's kind (Arugula #1430), with its group: `agent_ask`,
/// `permission`, `agent_failed`, `approval`, `todo`, `board_ask`,
/// `deploy_approval`, `checks_failed`, `run_failed` and
/// `changes_requested` decide, as does `for_you` (a tab an agent opened
/// for the reader on a place, Arugula #1496); `review_request`, `mention` and `assigned`
/// name the reader; `dm` and `thread_news` are chat; `turn_finished` is
/// ready. A client shows a kind it doesn't know by its title.
///
/// An agent's card in its person's staff room (Arugula #1467) is an
/// `approval` (start, close, Run this board: Approve or Deny) or a `todo`
/// (work only they can do: Done or Can't, with a note). Before it, both
/// were `proposal`.
pub const INBOX_KINDS: [&str; 17] = [
    "agent_ask",
    "permission",
    "agent_failed",
    "approval",
    "todo",
    "board_ask",
    "deploy_approval",
    "checks_failed",
    "run_failed",
    "changes_requested",
    "review_request",
    "mention",
    "assigned",
    "dm",
    "thread_news",
    "turn_finished",
    "for_you",
];

/// One item of the one Inbox (Arugula #1430): a thing that needs the
/// reader or names them, until its source no longer does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InboxItem {
    /// Stable and unique for the reader, and a push's tag: `prp_…` (an
    /// agent's card: an approval or a to-do), `ask_…` (a board ask), `dep_…`
    /// (a deploy), `ses_…:<since>` (a hosted session's open ask, Arugula
    /// #1393), `room:<id>` (a DM, a thread or a chat mention), or an entry's
    /// item and reason (`fi_…:review_requested`, `iss_…:mentioned`,
    /// `run_…:run_failed`). `POST /api/inbox/{id}` marks it, and answers an
    /// approval or a to-do.
    pub id: String,
    /// One of [`INBOX_KINDS`].
    pub kind: String,
    /// One of [`INBOX_GROUPS`].
    pub group: String,
    /// Whether it's in `count`: false for `turn_finished`, for an alert
    /// (`checks_failed`, `run_failed`: not asks, Arugula #1393), and for an
    /// item `for` someone else.
    pub counts: bool,
    /// The account it waits on (Arugula #1393): the reader, or a teammate
    /// whose ask the reader sees folded ("2 asks for Jake ›"), never
    /// counted for them. `None`: the reader's, as before it. An item
    /// counts only when `counts` is true and `for` is the reader or absent.
    #[serde(rename = "for", default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(rename = "for", optional))]
    pub for_account: Option<String>,
    /// An agent's ask that another agent was to answer, and didn't within
    /// ten minutes: it reached its person, and says so (Arugula #1393).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub escalated: bool,
    /// One line: the PR's title, the question, "Approve deploy v0.70.105".
    pub title: String,
    /// The message, for a DM, a thread or a chat mention. Never an agent's
    /// question, which stays on its machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub snippet: Option<String>,
    /// The card's decision lines, as plain text (Arugula #1467): what its
    /// staff card says, by the same words, so a client shows the expanded
    /// row without reading the card. An `approval`'s are its terms (a Run
    /// this board's lead, its issue agents' machines, the cap, the lapse
    /// and what each machine said of its clone; a close's blocks; a start's
    /// repo and prompt), then `Why: …`. A `todo`'s are `Why: …`, then its
    /// how when it has one: its steps as written, in one line with its
    /// newlines, for the mono well. Never a secret, never a to-do's note.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<String>>", optional))]
    pub lines: Vec<String>,
    /// Who asks or wrote. An agent's card is from its agent (`agent`, the
    /// session's id or a machine's agent's name, and `machine`); a chief of
    /// staff's `name` is `Chief of staff · <the project's name>`.
    #[serde(default)]
    pub from: InboxFrom,
    /// What it's about, and where Open goes.
    pub subject: InboxSubject,
    /// How to answer it in place, when it can be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub answer: Option<InboxAnswer>,
    /// When it started waiting on the reader (ms): it ranks the list.
    pub since: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub seen_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub done_at: Option<u64>,
    /// A guided session's card (an `approval`, Arugula #2243): its summary
    /// and proposed rows, so Needs you draws and files them in place. Its
    /// answer is `POST /api/inbox/{id}` with [`InboxMark::guided`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub guided: Option<Box<crate::guided_card::GuidedCard>>,
}

/// Who an item is from: a person, or an agent and its machine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InboxFrom {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub account: Option<String>,
    /// A person's or a GitHub login's name, as the list shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub name: Option<String>,
    /// An agent session's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub machine: Option<String>,
}

/// What an item is about. `type` is `pane`, `session`, `proposal`,
/// `board_row`, `deploy`, `pr`, `issue`, `run`, `room`, `doc` or `tab`; `url` is
/// where Open goes (a path on the platform's page, or the item on GitHub).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InboxSubject {
    #[serde(rename = "type")]
    #[cfg_attr(feature = "ts", ts(rename = "type"))]
    pub kind: String,
    pub id: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub project: Option<String>,
    /// The asker's machine: an agent's card's is the machine its agent
    /// asked from, never what it would act on (a close's blocks are in
    /// `lines`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub machine: Option<String>,
    /// The asker's block on `machine`, as `%N`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pane: Option<String>,
    /// The chat room it's in: a proposal's card, a thread, a DM.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub room: Option<String>,
    /// The message in `room`: a proposal's card, the first unread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub seq: Option<i64>,
    /// A board ask's board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub board: Option<String>,
    /// The native issue it's about (`iss_…`, Arugula #1469): an agent's
    /// card's, a hosted session's work item. A board and its card draw it
    /// on that issue's row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub issue: Option<String>,
    /// The place an agent put it in front of the reader (`board:brd_…`,
    /// `overview:prj_…`; Arugula #1496), and its tab there: Open goes to
    /// that tab. A `for_you` item's, and a pane's ask an agent showed there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tab: Option<String>,
    /// A PR's state, for its GitHub mark (Arugula #1629): `open`, `draft`,
    /// `queued`, `merged` or `closed`. Only a `pr` subject's, from a
    /// platform that sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pr_state: Option<String>,
    /// A PR's checks on its head, for its mark: `running`, `passed` or
    /// `failed`; none when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub checks: Option<String>,
}

/// How to answer an item in place. `via` is `attention_act`,
/// `session_action`, `card` (an `approval`), `todo`, `board_answer`,
/// `deploy` or `chat_reply`; `options` only where the server holds them (a
/// board ask's, an approval's and a to-do's). An approval or a to-do is
/// answered with `POST /api/inbox/{id}` and [`InboxMark`]'s `choice` (and
/// a to-do's `note`), as its staff card is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InboxAnswer {
    pub via: String,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InboxEntry {
    /// The item: `fi_` and 32 hex characters, a native issue's `iss_` id
    /// (M202), or a run's `run_` id (M215).
    pub item: String,
    /// One of [`INBOX_REASONS`].
    pub reason: String,
    /// `OWNER/NAME`; a native issue's or a run's project's name.
    pub repo: String,
    /// 0 for a run.
    pub number: u64,
    /// `pr`, `issue` or `run`.
    pub kind: String,
    /// `open`, `closed` or `merged`; a run's state.
    pub state: String,
    pub title: String,
    /// A GitHub login; a native issue's author's name.
    #[serde(default)]
    pub author: Option<String>,
    /// The item on GitHub; a native issue's or a run's path on the
    /// platform page (`/issues/<id>`, `/runs/<id>`).
    pub url: String,
    /// A native issue's or a run's project (M202, M215); a mirrored
    /// item's, the project its repo is linked in (Arugula #1433).
    #[serde(default)]
    pub project: Option<String>,
    /// A `thread_mention`'s room: the thread on the item (M202).
    #[serde(default)]
    pub room: Option<String>,
    /// When it came into the inbox, and when the item last changed.
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub seen_at: Option<u64>,
    #[serde(default)]
    pub done_at: Option<u64>,
}

/// Mark an item's entries: `true` sets seen or done (now, if it wasn't),
/// `false` clears it, and one not given stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InboxMark {
    /// Only this reason's entry; all of the item's when `None`.
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub seen: Option<bool>,
    #[serde(default)]
    pub done: Option<bool>,
    /// Answers an `approval` or a `todo` (Arugula #1467) with one of its
    /// `answer.options`, as its staff card's buttons do, and by the same
    /// path: only its person, once. `seen` and `done` are then ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub choice: Option<String>,
    /// A to-do's answer's note: kept on the to-do for its person, never in
    /// an item, a push or a live event. One that looks like a secret is
    /// refused. Only with `choice`, and only a to-do's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub note: Option<String>,
    /// A guided session's card's Approve (Arugula #2243): the rows to
    /// file, as edited, and the board, as `sessions::ChatAskAnswer::guided`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub guided: Option<crate::guided_card::GuidedFile>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InboxMarked {
    pub item: String,
    /// How many entries it changed.
    pub marked: u32,
}

/// `POST /api/forge/drafts/{id}/send` ([`SendDraft`], M168): a person sends
/// a waiting (or failed) draft of their own, as themselves on GitHub: a
/// person or a CLI device, never a machine ("Agents draft, people send").
/// `via: "browser"` answers with `authorize`, GitHub's page to open in the
/// person's browser, which comes back to control and sends with a one-use
/// user token; `via: "machine"` (the default) sends it now through one of
/// their online machines, with `gh`. With neither, it's refused with
/// [`NO_WAY`] and the draft waits, saying so.
pub const FORGE_DRAFT_SEND: &str = "/api/forge/drafts/{id}/send";

/// `POST /api/forge/drafts/{id}/machine` ([`MachineSending`]): a machine
/// sends one of its owner's drafts with `gh` because a person answered its
/// block's card (M168), and says so: `start` holds the draft while it
/// sends, then `sent` or `failed`. Answered with the draft. Nothing is sent
/// by the platform here.
pub const FORGE_DRAFT_MACHINE: &str = "/api/forge/drafts/{id}/machine";

/// What a send that has no way to go says (M168).
pub const NO_WAY: &str = "Open this on a device to send, or wake a machine.";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SendDraft {
    /// `browser` or `machine` (the default).
    #[serde(default)]
    pub via: Option<String>,
    /// For `browser`: the platform page's path to come back to.
    #[serde(default)]
    pub back: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DraftSent {
    pub draft: ForgeDraft,
    /// `via: "browser"`: GitHub's page to open; the draft isn't sent yet.
    #[serde(default)]
    pub authorize: Option<String>,
    /// How it went: `token` (as the person, through GitHub's authorization)
    /// or `machine`.
    #[serde(default)]
    pub via: Option<String>,
    /// The machine's name, when one sent it.
    #[serde(default)]
    pub machine: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineSending {
    /// `start`, `sent` or `failed`.
    pub step: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

/// `GET /api/projects/{project}/trackers`: the Plane projects connected to
/// a project, and those waiting for the purge, for its members. `POST`
/// connects one ([`ConnectTracker`]); `PATCH` and `DELETE` on
/// [`PROJECT_TRACKER`] change its settings and disconnect it.
pub const PROJECT_TRACKERS: &str = "/api/projects/{project}/trackers";

/// `PATCH /api/projects/{project}/trackers/{connection}` ([`TrackerSettings`])
/// and `DELETE` (disconnect).
pub const PROJECT_TRACKER: &str = "/api/projects/{project}/trackers/{connection}";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerConnections {
    /// The project's id (`personal` asked is answered with the real one).
    pub project: String,
    pub connections: Vec<TrackerConnection>,
}

/// `GET /api/projects/{project}/ci-alerts` ([`CiAlerts`], for its members)
/// and `PATCH` ([`CiAlertsSettings`], an owner or editor): CI alerts as
/// native issues (native #774).
pub const PROJECT_CI_ALERTS: &str = "/api/projects/{project}/ci-alerts";

/// `POST /api/projects/{project}/ci-alerts/key`: turn CI alerts on with a
/// new key, or rotate it ([`CiAlertsKey`]). An owner or editor; the key is
/// in this answer only.
pub const PROJECT_CI_ALERTS_KEY: &str = "/api/projects/{project}/ci-alerts/key";

/// `POST /ci/notify/{project}`: where chant's tick sends a project's
/// `chant.notify/v1` events, signed with its key (native #774).
pub const CI_NOTIFY: &str = "/ci/notify/{project}";

/// A project's CI alerts (native #774): chant's signed CI events open,
/// comment on and close a "main is red" native issue. Never the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CiAlerts {
    /// The project's id (`personal` asked is answered with the real one).
    pub project: String,
    /// On: a key is kept and events are taken.
    pub on: bool,
    /// The URL chant posts to: `ci.green.notify.webhook`'s variable.
    pub url: String,
    /// Who a new red issue mentions (accounts), in order.
    pub people: Vec<String>,
    /// They're assigned it as well.
    pub assign: bool,
    /// Who made the key in use (an account, empty once it's deleted), and
    /// when. `None` while off.
    pub key_made_by: Option<String>,
    pub key_made_at: Option<u64>,
    /// When the last signed event arrived.
    pub last_event_at: Option<u64>,
    /// Each branch's open red issue.
    pub open: Vec<CiAlertOpen>,
}

/// A branch's open red issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CiAlertOpen {
    pub branch: String,
    /// The issue's id (`iss_`) and number.
    pub issue: String,
    pub number: u64,
    pub opened_at: u64,
}

/// `PATCH` [`PROJECT_CI_ALERTS`]: whom a new red issue mentions, whether it
/// assigns them, or `on: false` to turn alerts off (the key goes; the
/// issues stay). Each is optional; turning on is [`PROJECT_CI_ALERTS_KEY`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CiAlertsSettings {
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub on: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub people: Option<Vec<String>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub assign: Option<bool>,
}

/// The answer to [`PROJECT_CI_ALERTS_KEY`]: the new key, shown this once,
/// and the alerts as they are now. chant reads it from
/// `ci.green.notify.key`'s variable.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CiAlertsKey {
    pub key: String,
    pub alerts: CiAlerts,
}

impl std::fmt::Debug for CiAlertsKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CiAlertsKey").field("alerts", &self.alerts).finish_non_exhaustive()
    }
}

/// What an issue or a comment CI wrote carries as its agent or `via` (native
/// #774): `ci:chant`, whatever the event's `source`. Only the CI endpoint
/// writes one, always with no author, so it names no person and no
/// machine's agent.
pub const CI_VIA: &str = "ci:";

/// The name a CI writer is shown by: `chant CI` for `ci:chant`, and
/// `Arugula feedback` for `ci:feedback`, the issues control files from
/// feedback (Arugula #1218). `None` for anything else.
pub fn ci_name(via: &str) -> Option<String> {
    match via.strip_prefix(CI_VIA)? {
        "" => None,
        FEEDBACK_SOURCE => Some(FEEDBACK_WRITER.to_string()),
        s => Some(format!("{s} CI")),
    }
}

/// The CI source control's feedback issues are written as (`ci:feedback`).
pub const FEEDBACK_SOURCE: &str = "feedback";

/// What feedback's issues and posts are shown as written by.
pub const FEEDBACK_WRITER: &str = "Arugula feedback";

/// What an agent's write to a tracker does, per kind: `allow` sends it at
/// once, `approve` keeps it for a person. An edit that is several kinds goes
/// at once only if every one of them allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerWritePolicy {
    /// A new work item, whatever fields it carries.
    pub create: String,
    pub comment: String,
    /// An edit of the title or the body.
    pub edit: String,
    /// A close, a reopen, or an edit naming a state.
    pub state: String,
    /// An edit naming a module, parent, type or labels.
    pub fields: String,
}

/// A tracker project connected to a project, or disconnected and waiting
/// for the purge. Never the key or the webhook secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerConnection {
    /// `tc_` and hex.
    pub id: String,
    /// `plane`.
    pub provider: String,
    pub workspace_slug: String,
    /// The tracker's own id for the project (Plane's uuid).
    pub source_project_id: String,
    /// The project's short key, such as `ARUGU`.
    pub identifier: String,
    pub name: String,
    /// A summary for a client that predates `write_policy`: `allow` if every
    /// kind of agent write is allowed, else `approve`. Read-only.
    pub agent_writes: String,
    /// Which kinds of agent write go at once and which wait for a person.
    pub write_policy: TrackerWritePolicy,
    /// What a write's footer says: `full`, `short` or `none`.
    pub attribution: String,
    /// A webhook secret is kept for it.
    pub has_webhook_secret: bool,
    /// The payload URL to give Plane's webhook for it.
    pub webhook_url: String,
    /// When a signed delivery from Plane last arrived.
    pub last_delivery_at: Option<u64>,
    /// Who connected it (an account id), when that account is still there.
    pub linked_by: Option<String>,
    pub created_at: u64,
    /// When it was disconnected: nothing is read from the tracker for it since.
    pub unlinked_at: Option<u64>,
    /// When its rows go, unless it's connected again first.
    pub purge_after: Option<u64>,
    /// When the first read of its items finished.
    pub backfilled_at: Option<u64>,
    /// How many of its items the platform holds.
    pub items: u64,
    /// Agents' writes waiting for a person to approve.
    pub waiting_writes: u64,
    /// Moves to Done Arugula gave up on after a merged PR (#441), which a
    /// person may retry ([`TRACKER_MOVE_RETRY`]).
    #[serde(default)]
    pub failed_moves: u64,
    /// Whether each open epic has a board that follows it (#483). On unless
    /// turned off; off, the boards stay and stop following.
    #[serde(default = "yes")]
    pub epics_as_boards: bool,
    /// Whether a merged PR that names an item moves it to Done (#852). On
    /// unless turned off.
    #[serde(default = "yes")]
    pub close_on_merge: bool,
}

fn yes() -> bool {
    true
}

/// `POST /api/projects/{project}/trackers`: connect a Plane project. A
/// project's owner or editor may. `project` is Plane's project id or its
/// identifier. Control reads the project with the key first: a key Plane
/// refuses or a project it doesn't know is a 422 and nothing is kept. The
/// key and the webhook secret are sealed and never come back.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConnectTracker {
    pub workspace_slug: String,
    pub project: String,
    pub api_key: String,
    #[serde(default)]
    pub webhook_secret: Option<String>,
}

impl std::fmt::Debug for ConnectTracker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectTracker")
            .field("workspace_slug", &self.workspace_slug)
            .field("project", &self.project)
            .field("api_key", &"<redacted>")
            .field("webhook_secret", &self.webhook_secret.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// `PATCH /api/projects/{project}/trackers/{connection}`: which kinds of
/// agent write wait for a person (`write_policy`), what their footer says
/// (`attribution`: `full`, `short` or `none`), the older `agent_writes`
/// (`approve` or `allow`, which sets every kind), and the webhook secret;
/// any of them, the answer is its
/// [`TrackerConnection`]. A webhook secret is sealed like the key and never
/// shown back; an empty one removes it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerSettings {
    #[serde(default)]
    pub agent_writes: Option<String>,
    #[serde(default)]
    pub write_policy: Option<TrackerWritePolicy>,
    #[serde(default)]
    pub attribution: Option<String>,
    #[serde(default)]
    pub webhook_secret: Option<String>,
    /// Whether each open epic has a board that follows it.
    #[serde(default)]
    pub epics_as_boards: Option<bool>,
    /// Whether a merged PR moves the items it names to Done.
    #[serde(default)]
    pub close_on_merge: Option<bool>,
}

impl std::fmt::Debug for TrackerSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrackerSettings")
            .field("agent_writes", &self.agent_writes)
            .field("write_policy", &self.write_policy)
            .field("attribution", &self.attribution)
            .field("webhook_secret", &self.webhook_secret.as_ref().map(|_| "<redacted>"))
            .field("epics_as_boards", &self.epics_as_boards)
            .field("close_on_merge", &self.close_on_merge)
            .finish()
    }
}

/// `POST /api/projects/{project}/trackers/{connection}/writes`
/// ([`TrackerWrite`], answered with a [`TrackerWriteDone`]): a person's
/// write to a tracker, which lands at once. An owner or editor may.
pub const TRACKER_WRITES: &str = "/api/projects/{project}/trackers/{connection}/writes";

/// `GET /api/projects/{project}/tracker-writes`: the agents' writes waiting
/// for a person to approve ([`TrackerPendingWrites`]), for an owner or editor.
pub const PROJECT_TRACKER_WRITES: &str = "/api/projects/{project}/tracker-writes";

/// `PATCH /api/projects/{project}/tracker-writes/{write}` (a [`TrackerWrite`]
/// of the same kind and target: its new text), `POST …/approve` (send it)
/// and `POST …/drop`, each answered with a [`TrackerPendingWrite`]. A person's
/// alone: no machine or agent route reaches them.
pub const PROJECT_TRACKER_WRITE: &str = "/api/projects/{project}/tracker-writes/{write}";
pub const PROJECT_TRACKER_WRITE_APPROVE: &str = "/api/projects/{project}/tracker-writes/{write}/approve";
pub const PROJECT_TRACKER_WRITE_DROP: &str = "/api/projects/{project}/tracker-writes/{write}/drop";

/// `GET /api/projects/{project}/trackers/{connection}/history`: what Arugula
/// changed in a connected Plane project lately ([`TrackerHistory`]), for
/// anyone who reads the project's connections.
pub const TRACKER_HISTORY: &str = "/api/projects/{project}/trackers/{connection}/history";

/// `POST /api/projects/{project}/trackers/{connection}/moves/{job}/retry`: queue
/// a failed move to Done again, for an owner or editor. Answers the
/// connection's new [`TrackerHistory`]. A job that isn't that connection's
/// failed move is a 404.
pub const TRACKER_MOVE_RETRY: &str = "/api/projects/{project}/trackers/{connection}/moves/{job}/retry";

/// What Arugula changed in a connection's Plane project: the newest changes
/// and the moves that failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerHistory {
    /// The newest 20 changes, newest first, other than a failed move.
    pub entries: Vec<TrackerEvent>,
    /// The connection's failed moves (`move_failed`), newest first, up to 100:
    /// each has its `job` for a retry.
    #[serde(default)]
    pub failed: Vec<TrackerEvent>,
}

/// One change in a [`TrackerHistory`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerEvent {
    /// When it happened.
    pub at: u64,
    /// `moved` (a merged PR moved an item to Done), `move_failed` (it gave
    /// up: in `failed`), or an agent's write a person decided: `sent`, `dropped` or
    /// `write_failed`.
    pub kind: String,
    /// What happened, in a sentence.
    pub line: String,
    /// Who decided it, for a write.
    #[serde(default)]
    pub by: Option<String>,
    /// Why it failed.
    #[serde(default)]
    pub error: Option<String>,
    /// A failed move's job, for the retry.
    #[serde(default)]
    pub job: Option<String>,
}

/// `POST /api/daemon/projects/{project}/tracker-writes` ([`TrackerWrite`], answered with a
/// [`TrackerWriteDone`]): a machine's agent writes to a tracker, with `trackers.write` over the
/// project. It lands at once or waits for a person, as the connection says.
pub const AGENT_TRACKER_WRITES: &str = "/api/daemon/projects/{project}/tracker-writes";

/// `GET /api/daemon/trackers/reach`: the projects the machine holds
/// `trackers.write` over ([`TrackerReach`]).
pub const AGENT_TRACKER_REACH: &str = "/api/daemon/trackers/reach";

/// `GET /api/daemon/trackers/homes?also=prj_…`: which of the projects the
/// machine's grants reach hold a Plane connection, by identifier
/// ([`TrackerHomes`]), so an `IDENT-N` with no project finds its project.
/// `also` adds one project the owner reads (the default one) even when no
/// grant names it.
pub const AGENT_TRACKER_HOMES: &str = "/api/daemon/trackers/homes";

/// [`AGENT_TRACKER_WRITES`] for `project`.
pub fn agent_tracker_writes(project: &str) -> String {
    AGENT_TRACKER_WRITES.replace("{project}", project)
}

/// How a tracker item is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TrackerClose {
    Completed,
    Cancelled,
}

/// A write to a tracker's work item, the same for people and agents. `item`
/// is the mirror's `fi_` id, or `IDENT-N` (the connection's identifier and
/// the item's number). Assignees are not here: a tracker's members aren't
/// Arugula's people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrackerWrite {
    /// A new item. On an agent's route `connection` or `tracker` (the
    /// connection's identifier, in any case) says where; with neither, the
    /// project's only live connection is used. On a person's, the path's
    /// connection is it. `state` is a state's name or id, or a state group
    /// (`backlog`, `unstarted`, `started`, `completed`, `cancelled`: its
    /// first state); `state_group` is the same, as an older daemon sends
    /// it. `module`, `type` and `labels` are names or ids and `parent` is
    /// `IDENT-N`; control turns them into the tracker's ids when it sends
    /// the write.
    Create {
        #[serde(default)]
        connection: Option<String>,
        #[serde(default)]
        tracker: Option<String>,
        title: String,
        #[serde(default)]
        body: Option<String>,
        #[serde(default, alias = "state_group")]
        state: Option<String>,
        #[serde(default)]
        module: Option<String>,
        #[serde(default)]
        parent: Option<String>,
        #[serde(default, rename = "type")]
        item_type: Option<String>,
        #[serde(default)]
        labels: Vec<String>,
    },
    Comment {
        item: String,
        text: String,
    },
    Close {
        item: String,
        #[serde(rename = "as")]
        close_as: TrackerClose,
    },
    /// Open it again, in the project's default state.
    Reopen {
        item: String,
    },
    /// Change an item: what is `None` or empty stays. The fields are a
    /// create's; `labels` are added and `labels_remove` taken off.
    Edit {
        item: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        body: Option<String>,
        #[serde(default)]
        state: Option<String>,
        #[serde(default)]
        module: Option<String>,
        #[serde(default)]
        parent: Option<String>,
        #[serde(default, rename = "type")]
        item_type: Option<String>,
        #[serde(default)]
        labels: Vec<String>,
        #[serde(default)]
        labels_remove: Vec<String>,
    },
}

/// A state of a Plane project, as `tracker.fields` lists them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerFieldState {
    pub id: String,
    pub name: String,
    /// `backlog`, `unstarted`, `started`, `completed` or `cancelled`.
    pub group: String,
    /// The state a new item starts in.
    pub default: bool,
}

/// A module, a type or a label of a Plane project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerFieldName {
    pub id: String,
    pub name: String,
}

/// What a connected Plane project offers a work item (#422): the names a
/// [`TrackerWrite`] may use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerFields {
    /// The connection (`tc_…`) and its identifier, such as `ARUGU`.
    pub connection: String,
    pub identifier: String,
    /// In the order Plane keeps them.
    pub states: Vec<TrackerFieldState>,
    pub modules: Vec<TrackerFieldName>,
    /// Empty when the project doesn't have item types.
    pub types: Vec<TrackerFieldName>,
    pub labels: Vec<TrackerFieldName>,
    /// When control last read them from Plane (milliseconds).
    pub read_at: u64,
}

/// What a write came to: it landed (`sent`, with the item's `fi_` id), or
/// it waits for a person (`waiting`, with its `tw_` id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerWriteDone {
    /// `sent` or `waiting`.
    pub state: String,
    /// The waiting write's id (`tw_` and hex).
    pub write: Option<String>,
    /// The mirror row the write reached or made (`fi_` and hex), and its
    /// `IDENT-N`.
    pub item: Option<String>,
    pub reference: Option<String>,
    /// A sentence for whoever asked.
    pub text: String,
}

/// A write waiting for a person, as the Triage page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerPendingWrite {
    /// `tw_` and hex.
    pub id: String,
    pub connection: String,
    /// `waiting`, `sent`, `dropped` or `failed`.
    pub state: String,
    /// The write, as it will be sent (without the footer).
    pub write: TrackerWrite,
    /// `IDENT-N` of the item it targets, or none for a new item.
    pub target: Option<String>,
    /// Whose agent, and on which machine.
    pub person: String,
    pub machine: String,
    pub machine_name: String,
    /// Why it failed, in a sentence.
    pub error: Option<String>,
    pub created_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackerPendingWrites {
    pub project: String,
    pub writes: Vec<TrackerPendingWrite>,
}

/// The projects a machine holds `trackers.write` over, as its owner reads
/// them now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TrackerReach {
    pub projects: Vec<TrackerReachProject>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TrackerReachProject {
    pub id: String,
    pub name: String,
    /// Its live connections: never a key or a secret.
    #[serde(default)]
    pub connections: Vec<TrackerReachConnection>,
}

/// The projects a machine reaches that hold a live Plane connection, and
/// the identifiers of those.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TrackerHomes {
    pub projects: Vec<TrackerHome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TrackerHome {
    pub id: String,
    pub name: String,
    /// Its live connections' identifiers, like `ARUGU`.
    pub identifiers: Vec<String>,
}

/// A live Plane connection of a project an agent reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TrackerReachConnection {
    pub id: String,
    /// The Plane project's identifier, like `ARUGU`.
    pub identifier: String,
    pub name: String,
    pub workspace_slug: String,
    /// `allow` if every kind of write is allowed, else `approve`.
    pub agent_writes: String,
    /// Per kind: `allow` or `approve`.
    pub write_policy: TrackerWritePolicy,
    /// Whether each open epic has a board that follows it (#483).
    #[serde(default = "yes")]
    pub epics_as_boards: bool,
    /// Whether a merged PR moves the items it names to Done (#852).
    #[serde(default = "yes")]
    pub close_on_merge: bool,
}
