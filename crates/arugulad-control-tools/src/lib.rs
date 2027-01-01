//! MCP's tools for what lives in Arugula control, as this machine's owner,
//! through their grants (#232): Cloud workspaces (`cloud`, `read_cloud`,
//! #1094), linked repos (`forge_read`, `forge_draft`, `link_repo`, M169),
//! conversations (`read_thread`, `search_threads`, `post_thread`, M198),
//! native issues (`issue_write`, M200), boards (`board_read`,
//! `board_write`), links between items (`link`, #761), planning to move
//! work out of a project (`project_split`, Arugula #973), runs (`start_run`, `read_run`, M216), deploys
//! (`plan_deploy`, `read_deploy`, M252) and agent sessions
//! (`session_start`, `session_reply`, `session_stop`, aru-121; `read_session`, Fleet 5),
//! guided sessions on a call (`guided_session`, Arugula #2240),
//! with `list`'s kinds `cloud_workspaces`, `cloud_agents`, `linked_repos`,
//! `threads` and `sessions`.
//!
//! Each call is a route on control's platform signed with this machine's
//! key; nothing is kept here. They're registered into the base's tool list
//! where they were (`mcp::registry`), and tell the base what it asks of
//! them ([`ControlTools`]): whether they reach control from here, for
//! `capabilities` and the card, and `wait` on a run or on sessions. Reading a native
//! issue stays the base's (`mcp::issues`), since `read_forge` does it too.
//!
//! This is the crate `arugulad-control-tools` (#232): the binary calls
//! [`register`] before `arugulad_base::main`, and the daemon reaches it
//! only through `mcp::registry`.

mod agent_sessions;
mod approvals;
mod boards;
pub mod call_acts;
pub mod call_guided;
mod call_leave;
pub mod call_pack;
pub mod call_reads;
pub mod call_talker;
mod cloud;
mod deploys;
mod forge_ops;
mod guided;
mod issues;
mod links;
mod places;
mod plane_home;
mod repos;
mod runs;
mod splits;
mod threads;
mod todos;
mod trackers;
mod watches;

use std::time::Duration;

use futures_util::future::BoxFuture;
use rmcp::handler::server::common::schema_for_type;
use serde_json::Value;

// What the code here names as `crate::…`: the mux's modules and the daemon's,
// as it named them when it was the daemon's.
use arugula_mux::mux;
use arugulad_base::{control, fs, mcp, server};

use crate::{
    mcp::{
        registry::{self, ControlTools},
        results::{BoardsReach, CloudReach, RunsReach, ThreadsReach, TrackersReach},
        tools::{Args, Call, Def, Human, Needs, NoArgs, Out, line, parse, table},
    },
    server::App,
};

/// The chief of staff's first prompt as an agent block on one of the
/// person's machines, a Cloud workspace included (Arugula #1337): its
/// character template's recipe (`characters/cos.md`, #1902), then `prompt`.
/// Every tool it names is an agent block's (the binary's `whole_tests`).
pub fn chief_of_staff_on_a_machine(prompt: Option<&str>) -> String {
    agent_sessions::recipe_prompt(arugula_proto::characters::cos().body, prompt)
}

/// The chief of staff's first prompt on a new account's first run, behind
/// First run v2's switch (Arugula #2452, #2448): its recipe, then its first
/// conversation (`recipes/cos-first-run.md`: hello, "What are you working
/// on?", the setup that fits, and `first_run_ready` when the app is), then
/// `prompt`. With the switch off, [`chief_of_staff_on_a_machine`] is used.
pub fn chief_of_staff_first_run_on_a_machine(prompt: Option<&str>) -> String {
    let body = format!("{}\n\n{}", arugula_proto::characters::cos().body.trim_end(), agent_sessions::COS_FIRST_RUN);
    agent_sessions::recipe_prompt(&body, prompt)
}

/// A board lead's first prompt as an agent block (Arugula #1440): its
/// standing instructions, then `prompt`. Every tool it names is an agent
/// block's (the binary's `whole_tests`).
pub fn board_lead_on_a_machine(prompt: Option<&str>) -> String {
    agent_sessions::recipe_prompt(agent_sessions::BOARD_LEAD_ON_A_MACHINE, prompt)
}

/// The first prompt of an agent started on an issue (Arugula #1440): it
/// leads the issue's thread. Its standing instructions, then `prompt`.
pub fn issue_agent_on_a_machine(prompt: Option<&str>) -> String {
    agent_sessions::recipe_prompt(agent_sessions::ISSUE_AGENT_ON_A_MACHINE, prompt)
}

/// Lists the tools where they were: `forge_read` and `forge_draft` after
/// `draft`, the rest after `device_call`, and `list`'s kinds after
/// `agents`. Before any other crate that lists a tool after one of these.
pub fn register() {
    // An answered to-do leaves `todo list` when its answer arrives.
    arugulad_base::agent_mentions::on_answer(todos::drop_kept);
    // A character's talker on a call: its pack and its reads (Arugula #2002).
    arugulad_base::calls::talkers(Box::new(call_talker::Hooks));
    /// What a tool is listed after, its row and its call.
    type Listed = (&'static str, fn() -> Def, registry::Run);
    let tools: [Listed; 27] = [
        ("draft", forge_read_def, run_forge_read),
        ("forge_read", forge_draft_def, run_forge_draft),
        ("device_call", read_cloud_def, run_read_cloud),
        ("read_cloud", cloud_def, run_cloud),
        ("cloud", link_repo_def, run_link_repo),
        ("link_repo", read_thread_def, run_read_thread),
        (threads::READ_TOOL, search_threads_def, run_search_threads),
        (threads::SEARCH_TOOL, post_thread_def, run_post_thread),
        (threads::POST_TOOL, issue_write_def, run_issue_write),
        (issues::WRITE_TOOL, board_read_def, run_board_read),
        (boards::READ_TOOL, board_write_def, run_board_write),
        (boards::WRITE_TOOL, start_run_def, run_start_run),
        (runs::START_TOOL, read_run_def, run_read_run),
        (runs::READ_TOOL, plan_deploy_def, run_plan_deploy),
        (deploys::PLAN_TOOL, read_deploy_def, run_read_deploy),
        (deploys::READ_TOOL, session_start_def, run_session_start),
        (agent_sessions::START_TOOL, session_reply_def, run_session_reply),
        (agent_sessions::REPLY_TOOL, read_session_def, run_read_session),
        (agent_sessions::READ_TOOL, session_stop_def, run_session_stop),
        (agent_sessions::STOP_TOOL, tracker_write_def, run_tracker_write),
        (trackers::WRITE_TOOL, link_def, run_link),
        (links::TOOL, project_split_def, run_project_split),
        (splits::TOOL, watch_def, run_watch),
        (watches::TOOL, ask_approval_def, run_ask_approval),
        (approvals::TOOL, todo_def, run_todo),
        (todos::TOOL, leave_call_def, run_leave_call),
        (call_leave::TOOL, guide_def, run_guide),
    ];
    for (after, def, run) in tools {
        registry::tool(registry::Tool { after: Some(after), def, run });
    }
    let kinds: [(&'static str, &'static crate::mcp::tools::Kind, registry::Run); 5] = [
        ("agents", &cloud::LIST_WORKSPACES, run_list_cloud_workspaces),
        ("cloud_workspaces", &cloud::LIST_AGENTS, run_list_cloud_agents),
        ("cloud_agents", &repos::LIST_LINKED, run_list_linked_repos),
        ("linked_repos", &threads::LIST, run_list_threads),
        ("threads", &agent_sessions::LIST, run_list_sessions),
    ];
    for (after, kind, run) in kinds {
        registry::kind(registry::ToolKind { tool: "list", after: Some(after), kind, run });
    }
    static PLACE: registry::ShowSpec =
        registry::ShowSpec { kind: places::SHOW, open: registry::Open::Run(run_show_place) };
    registry::show(Some("board"), &PLACE);
    registry::control_tools(Box::new(Reach));
}

/// What the base asks of these tools.
struct Reach;

impl ControlTools for Reach {
    fn cloud_reach<'a>(&'a self, app: &'a App) -> BoxFuture<'a, CloudReach> {
        Box::pin(cloud::cloud_reach(app))
    }

    fn threads_reach<'a>(&'a self, app: &'a App) -> BoxFuture<'a, ThreadsReach> {
        Box::pin(threads::threads_reach(app))
    }

    fn runs_reach<'a>(&'a self, app: &'a App) -> BoxFuture<'a, RunsReach> {
        Box::pin(runs::runs_reach(app))
    }

    fn trackers_reach<'a>(&'a self, app: &'a App) -> BoxFuture<'a, TrackersReach> {
        Box::pin(trackers::trackers_reach(app))
    }

    fn boards_reach<'a>(&'a self, app: &'a App) -> BoxFuture<'a, BoardsReach> {
        Box::pin(boards::boards_reach(app))
    }

    fn wait_run<'a>(&'a self, call: &'a Call<'a>, run: &'a str, limit: Duration) -> BoxFuture<'a, Out> {
        Box::pin(runs::wait_run(call, run, limit))
    }

    fn wait_sessions<'a>(&'a self, call: &'a Call<'a>, ids: &'a str, limit: Duration) -> BoxFuture<'a, Out> {
        Box::pin(agent_sessions::wait_sessions(call, ids, limit))
    }

    fn wait_event<'a>(
        &'a self,
        call: &'a Call<'a>,
        event: &'a str,
        matches: Option<serde_json::Map<String, Value>>,
        limit: Duration,
    ) -> BoxFuture<'a, Out> {
        Box::pin(watches::wait_event(call, event, matches, limit))
    }

    fn chief_of_staff_prompt(&self, prompt: &str) -> String {
        chief_of_staff_on_a_machine(Some(prompt))
    }

    fn chief_of_staff_first_run_prompt(&self, prompt: &str) -> String {
        chief_of_staff_first_run_on_a_machine(Some(prompt))
    }

    fn board_lead_prompt(&self, prompt: &str) -> String {
        board_lead_on_a_machine(Some(prompt))
    }

    fn issue_agent_prompt(&self, prompt: &str) -> String {
        issue_agent_on_a_machine(Some(prompt))
    }

    fn lead_staff<'a>(
        &'a self,
        app: &'a App,
        project: &'a str,
        session: &'a str,
        conversation: Option<&'a str>,
    ) -> BoxFuture<'a, Out> {
        Box::pin(threads::lead_staff(app, project, session, conversation))
    }

    fn staff_room<'a>(&'a self, app: &'a App, project: &'a str) -> BoxFuture<'a, Out> {
        Box::pin(threads::staff_room(app, project))
    }

    fn lead_home<'a>(
        &'a self,
        app: &'a App,
        room: &'a str,
        session: &'a str,
        conversation: Option<&'a str>,
    ) -> BoxFuture<'a, Out> {
        Box::pin(threads::lead_home(app, room, session, conversation))
    }

    fn character<'a>(&'a self, app: &'a App, template: &'a str, project: &'a str) -> BoxFuture<'a, Out> {
        Box::pin(threads::character(app, template, project))
    }

    fn stand_down<'a>(
        &'a self,
        app: &'a App,
        room: &'a str,
        session: &'a str,
        notice: &'a str,
        by: &'a str,
    ) -> BoxFuture<'a, Out> {
        Box::pin(threads::stand_down(app, room, session, notice, by))
    }

    fn post_line<'a>(&'a self, app: &'a App, room: &'a str, session: &'a str, text: &'a str) -> BoxFuture<'a, Out> {
        Box::pin(threads::post_as(app, room, session, text, true))
    }
}

// ---------------------------------------------------------------- calls

/// A tool whose arguments are one struct: they're parsed, then it runs.
macro_rules! one {
    ($run:ident, $f:path) => {
        fn $run<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
            Box::pin(async move { $f(c, parse(args)?).await })
        }
    };
}

/// A grouped tool: its kind and arguments.
macro_rules! grouped {
    ($run:ident, $tool:expr, |$c:ident, $kind:ident, $args:ident| $body:expr) => {
        fn $run<'a>($c: &'a Call<'a>, kind: Option<&'static str>, $args: Value) -> BoxFuture<'a, Out> {
            Box::pin(async move {
                let Some($kind) = kind else {
                    return Err(format!("{} needs a kind", $tool));
                };
                $body.await
            })
        }
    };
}

/// A list of `list`'s, with no arguments.
macro_rules! no_args {
    ($run:ident, $f:path) => {
        fn $run<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
            Box::pin(async move {
                parse::<NoArgs>(args)?;
                $f(c).await
            })
        }
    };
}

grouped!(run_forge_read, "forge_read", |c, kind, args| forge_ops::forge_ops(c, "forge_read", kind, args));
grouped!(run_forge_draft, "forge_draft", |c, kind, args| forge_ops::forge_ops(c, "forge_draft", kind, args));
grouped!(run_read_cloud, "read_cloud", |c, kind, args| cloud::read_cloud(c, kind, args));
grouped!(run_cloud, "cloud", |c, kind, args| cloud::drive_cloud(c, kind, args));
grouped!(run_link_repo, "link_repo", |c, kind, args| async move {
    match kind {
        "link" | "unlink" => repos::link_repo(c, kind, parse(args)?).await,
        k => Err(format!("link_repo kind {k} isn't wired up")),
    }
});
one!(run_read_thread, threads::read_thread);
one!(run_search_threads, threads::search_threads);
one!(run_post_thread, threads::post_thread);
grouped!(run_issue_write, issues::WRITE_TOOL, |c, kind, args| issues::issue_write(c, kind, args));
fn run_board_read<'a>(c: &'a Call<'a>, _: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
    Box::pin(async move { boards::board_read(c, boards::read_args(args)?).await })
}
grouped!(run_board_write, boards::WRITE_TOOL, |c, kind, args| boards::board_write(c, kind, args));
grouped!(run_tracker_write, trackers::WRITE_TOOL, |c, kind, args| trackers::tracker_write(c, kind, args));
one!(run_link, links::link);
grouped!(run_watch, watches::TOOL, |c, kind, args| watches::watch(c, kind, args));
one!(run_project_split, splits::project_split);
one!(run_ask_approval, approvals::ask_approval);
one!(run_leave_call, call_leave::leave_call);
grouped!(run_todo, todos::TOOL, |c, kind, args| todos::todo(c, kind, args));
grouped!(run_guide, guided::TOOL, |c, kind, args| guided::guide(c, kind, args));
one!(run_start_run, runs::start_run);
one!(run_read_run, runs::read_run);
one!(run_plan_deploy, deploys::plan_deploy);
one!(run_read_deploy, deploys::read_deploy);
one!(run_session_start, agent_sessions::session_start);
one!(run_session_reply, agent_sessions::session_reply);
one!(run_read_session, agent_sessions::read_session);
one!(run_session_stop, agent_sessions::session_stop);
one!(run_list_sessions, agent_sessions::list_sessions);
no_args!(run_list_cloud_workspaces, cloud::list_cloud_workspaces);
one!(run_list_cloud_agents, cloud::list_cloud_agents);
one!(run_list_linked_repos, repos::list_linked_repos);
one!(run_list_threads, threads::list_threads);
one!(run_show_place, places::show_place);

// ---------------------------------------------------------------- the tools

fn forge_read_def() -> Def {
    Def {
        name: "forge_read",
        title: "Read a linked repo's PRs and issues",
        description: "Read PRs and issues on GitHub repos linked to the user's projects in Arugula cloud (list kind linked_repos lists them), with no block open: a PR, an issue, a list of them, a PR's checks, or drafts waiting for a person. As the user (the owner of this machine), and only what GitHub lets them read. For a repo that isn't linked, show (kind pr or issue) opens a block instead. Also Arugula's own (native) issues: kind issue with item \"#N\" (in the current project) or \"iss_…\", and kind native_issues (with this machine's threads.read grant).",
        args: Args::Kinds { kinds: table(forge_ops::READ), default: None },
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In("forge_draft"),
    }
}

fn forge_draft_def() -> Def {
    Def {
        name: "forge_draft",
        title: "Draft on a linked repo",
        description: "Draft a comment, a review or a new issue on a GitHub repo linked to the user's projects in Arugula cloud, with no block open, or discard a draft. Nothing reaches GitHub in an agent's name: the draft waits for a person to send (from the web page, their phone or the arugula CLI) or discard. Returns the draft at once; forge_read kind draft shows what became of it. Native issues in Arugula cloud aren't drafted (issue_write writes to them at once), except opening one on GitHub (kind open_on_github), which its person sends.",
        args: Args::Kinds { kinds: table(forge_ops::DRAFT), default: None },
        read_only: false,
        destructive: true,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "read your projects' linked GitHub repos and draft comments, reviews or issues for you to send",
            "List the open PRs on our linked repo and draft a review of the oldest.",
            Needs::Control,
        ),
    }
}

fn read_cloud_def() -> Def {
    Def {
        name: "read_cloud",
        title: "Read a Cloud workspace",
        description: "Read one of the user's Cloud workspaces in Arugula cloud (list kind cloud_workspaces lists them, cloud_agents their agent blocks): an agent block's transcript or what it asks, or its machine's files, diff or git status. A Cloud workspace (hw_…) is a machine of a project: its agents are the agent blocks on it, each named by its pane number (agent_block), and reading one wakes it.",
        args: Args::Kinds { kinds: table(cloud::READ), default: None },
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In("cloud"),
    }
}

fn cloud_def() -> Def {
    Def {
        name: "cloud",
        title: "Drive a Cloud workspace",
        description: "Drive the user's Cloud workspaces in Arugula cloud, as the user (the owner of this machine): make one in a project, open an agent block on its machine (open_agent), prompt it and wait for its turn, interrupt it, answer what it asks, close it (close_agent), rebuild the machine. A Cloud workspace (hw_…) is a machine of its project; its agent blocks (claude or codex), named by pane number (agent_block), are the project's people's too; the machine tools reach it with cloud_workspace. Changing its settings or deleting it is the user's, on Control.",
        args: Args::Kinds { kinds: table(cloud::DRIVE), default: None },
        read_only: false,
        destructive: true,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "drive your Cloud workspaces: open an agent there, prompt it and follow its turn",
            "Open a Claude agent in my Cloud workspace and have it fix the flaky test.",
            Needs::Cloud,
        ),
    }
}

fn link_repo_def() -> Def {
    Def {
        name: "link_repo",
        title: "Link a GitHub repo to a project",
        description: "Link a GitHub repo to one of the user's projects in Arugula cloud, or unlink it, as the user (the owner of this machine). Linking takes admin or maintain on the repo on GitHub; unlinking purges its rows within a day. list kind linked_repos lists them.",
        args: Args::Kinds { kinds: table(repos::LINK), default: None },
        read_only: false,
        destructive: true,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In("forge_draft"),
    }
}

// M198: agents in conversations, through the owner's grants.
fn read_thread_def() -> Def {
    Def {
        name: threads::READ_TOOL,
        title: "Read a conversation",
        description: threads::READ_DESCRIPTION,
        args: Args::One(schema_for_type::<threads::ReadThreadArgs>),
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "read, search and post in your projects' conversations",
            "Search our project's channel for what we decided about sign-in.",
            Needs::Threads,
        ),
    }
}

fn search_threads_def() -> Def {
    Def {
        name: threads::SEARCH_TOOL,
        title: "Search conversations",
        description: threads::SEARCH_DESCRIPTION,
        args: Args::One(schema_for_type::<threads::SearchThreadsArgs>),
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In(threads::READ_TOOL),
    }
}

fn post_thread_def() -> Def {
    Def {
        name: threads::POST_TOOL,
        title: "Post in a conversation",
        description: threads::POST_DESCRIPTION,
        args: Args::One(schema_for_type::<threads::PostThreadArgs>),
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In(threads::READ_TOOL),
    }
}

// M200: native issues, written at once through the owner's grants.
fn issue_write_def() -> Def {
    Def {
        name: issues::WRITE_TOOL,
        title: "Write to a native issue",
        description: issues::WRITE_DESCRIPTION,
        args: Args::Kinds { kinds: table(issues::WRITE), default: None },
        read_only: false,
        destructive: true,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "file your project's issues and keep them up to date",
            "File an issue for the crash we just found, with the steps.",
            Needs::Issues,
        ),
    }
}

// Boards, step 3: a project's board, through the owner's
// grants.
fn board_read_def() -> Def {
    Def {
        name: boards::READ_TOOL,
        title: "Read a board",
        description: boards::READ_DESCRIPTION,
        args: Args::One(schema_for_type::<boards::ReadBoardArgs>),
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "read your project's board and keep its rows current",
            "Mark the sign-in row done on our board.",
            Needs::Control,
        ),
    }
}

fn board_write_def() -> Def {
    Def {
        name: boards::WRITE_TOOL,
        title: "Write to a board",
        description: boards::WRITE_DESCRIPTION,
        args: Args::Kinds { kinds: table(boards::WRITE), default: None },
        read_only: false,
        destructive: true,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In(boards::READ_TOOL),
    }
}

// #761: links between a project's items, through the owner's grants.
fn link_def() -> Def {
    Def {
        name: links::TOOL,
        title: "Link work items",
        description: links::DESCRIPTION,
        args: Args::One(schema_for_type::<links::LinkArgs>),
        read_only: false,
        destructive: true,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In(boards::READ_TOOL),
    }
}

// Arugula #973: planning to move work out of a project; the person moves it.
fn project_split_def() -> Def {
    Def {
        name: splits::TOOL,
        title: "Plan moving work out of a project",
        description: splits::DESCRIPTION,
        args: Args::One(schema_for_type::<splits::SplitArgs>),
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "plan moving repos, boards, issues and Docs out of a project into another, and give you the command that moves them",
            "Plan moving acme/app and its board out of this project into a new one called App.",
            Needs::Control,
        ),
    }
}

// Arugula #631: wake this session when something happens to a PR, or to
// a pane or an agent on this machine.
fn watch_def() -> Def {
    Def {
        name: watches::TOOL,
        title: "Watch for something to happen",
        description: watches::DESCRIPTION,
        args: Args::Kinds { kinds: table(watches::KINDS), default: None },
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "wake your agent when a PR merges, closes, finishes its checks or is ready, or another agent here finishes its turn, after it has stopped, without it polling",
            "Watch acme/app#7 and tell me when it merges.",
            Needs::Nothing,
        ),
    }
}

// Arugula #1417: the chief of staff on a machine asks its person to approve
// a start or a close here, on a card in their staff room.
fn ask_approval_def() -> Def {
    Def {
        name: approvals::TOOL,
        title: "Ask your person to approve",
        description: approvals::DESCRIPTION,
        args: Args::One(schema_for_type::<approvals::AskApprovalArgs>),
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "ask you on a card in your staff room to start an agent on an issue, or close agent blocks, on this machine: your Approve does it, never the agent",
            "Ask me to approve an agent on #12.",
            Needs::Control,
        ),
    }
}

// Arugula #1463: an agent hands its person work only they can do, as a
// to-do on the approval card's path.
fn todo_def() -> Def {
    Def {
        name: todos::TOOL,
        title: "Hand your person a to-do",
        description: todos::DESCRIPTION,
        args: Args::Kinds { kinds: table(todos::KINDS), default: None },
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "hand you a to-do it can't do itself (an approval, a script with your credentials, a secret), under Needs you until you mark it Done or Can't",
            "If you need me to approve the deploy, add a to-do.",
            Needs::Threads,
        ),
    }
}

// Arugula #2230: a character's session takes its talker off a voice call,
// or ends the call for its person, when a hand-off from the call asks.
fn leave_call_def() -> Def {
    Def {
        name: call_leave::TOOL,
        title: "Leave a voice call",
        description: call_leave::DESCRIPTION,
        args: Args::One(schema_for_type::<call_leave::LeaveCallArgs>),
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: false,
        flag: None,
        output: None,
        human: line(
            "take its voice off a call when you ask it to hang up, or end the call for you",
            "Hang up the call.",
            Needs::Nothing,
        ),
    }
}

// Arugula #2240: a guided session on a room's call.
fn guide_def() -> Def {
    Def {
        name: guided::TOOL,
        title: "Run a guided session on a call",
        description: guided::DESCRIPTION,
        args: Args::Kinds { kinds: table(guided::KINDS), default: None },
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "run a checklist or an interview guide on a call: its steps, a clock, each step passed or snagged, and a log of notes",
            "Start a guided session on this call from the rehearsal kit's macOS checklist.",
            Needs::Threads,
        ),
    }
}

// #359: a project's connected Plane project, through the owner's grants.
fn tracker_write_def() -> Def {
    Def {
        name: trackers::WRITE_TOOL,
        title: "Write to Plane",
        description: trackers::WRITE_DESCRIPTION,
        args: Args::Kinds { kinds: table(trackers::WRITE), default: None },
        read_only: false,
        destructive: true,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "write to your project's Plane work items, with your approval where you ask for it",
            "Comment on ARUGU-7 that the fix is in.",
            Needs::Control,
        ),
    }
}

// M216: a project's runs, through the owner's grants.
fn start_run_def() -> Def {
    Def {
        name: runs::START_TOOL,
        title: "Start a run",
        description: runs::START_DESCRIPTION,
        args: Args::One(schema_for_type::<runs::StartRunArgs>),
        read_only: false,
        destructive: true,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "start your project's runs and follow them to the end",
            "Start the nightly eval run and tell me how it went.",
            Needs::Runs,
        ),
    }
}

fn read_run_def() -> Def {
    Def {
        name: runs::READ_TOOL,
        title: "Read a run",
        description: runs::READ_DESCRIPTION,
        args: Args::One(schema_for_type::<runs::ReadRunArgs>),
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In(runs::START_TOOL),
    }
}

// M252: plan a project's deploy and ask; an owner approves.
fn plan_deploy_def() -> Def {
    Def {
        name: deploys::PLAN_TOOL,
        title: "Plan a deploy and ask for approval",
        description: deploys::PLAN_DESCRIPTION,
        args: Args::One(schema_for_type::<deploys::PlanDeployArgs>),
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "plan a deploy and ask an owner to approve it",
            "Plan a deploy of main to staging.",
            Needs::Control,
        ),
    }
}

fn read_deploy_def() -> Def {
    Def {
        name: deploys::READ_TOOL,
        title: "Read a deploy",
        description: deploys::READ_DESCRIPTION,
        args: Args::One(schema_for_type::<deploys::ReadDeployArgs>),
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In(deploys::PLAN_TOOL),
    }
}

// Fleet 3 (aru-121): a person's agent starts, answers and prompts
// agent sessions as them, by their grants.
fn session_start_def() -> Def {
    Def {
        name: agent_sessions::START_TOOL,
        title: "Start an agent session",
        description: agent_sessions::START_DESCRIPTION,
        args: Args::One(schema_for_type::<agent_sessions::SessionStartArgs>),
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "hand an issue to an agent session on your project's cloud workspaces, and answer it",
            "Start a session on issue #260 and tell me when it pushes.",
            Needs::Control,
        ),
    }
}

fn session_reply_def() -> Def {
    Def {
        name: agent_sessions::REPLY_TOOL,
        title: "Answer or prompt an agent session",
        description: agent_sessions::REPLY_DESCRIPTION,
        args: Args::One(schema_for_type::<agent_sessions::SessionReplyArgs>),
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In(agent_sessions::START_TOOL),
    }
}

fn session_stop_def() -> Def {
    Def {
        name: agent_sessions::STOP_TOOL,
        title: "Stop an agent session",
        description: agent_sessions::STOP_DESCRIPTION,
        args: Args::One(schema_for_type::<agent_sessions::SessionStopArgs>),
        read_only: false,
        destructive: true,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: Human::In(agent_sessions::START_TOOL),
    }
}

// Fleet 5: following a wave of them.
fn read_session_def() -> Def {
    Def {
        name: agent_sessions::READ_TOOL,
        title: "Read an agent session",
        description: agent_sessions::READ_DESCRIPTION,
        args: Args::One(schema_for_type::<agent_sessions::ReadSessionArgs>),
        read_only: true,
        destructive: false,
        idempotent: true,
        open_world: true,
        flag: None,
        output: None,
        human: line(
            "follow a wave of agent sessions: which are done, their branches, and what each said",
            "Wait for the sessions on #262's issues and tell me what each one did.",
            Needs::Control,
        ),
    }
}
