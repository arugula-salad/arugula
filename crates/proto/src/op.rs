//! Operations (#451, #572): one declaration per thing a client can ask
//! the daemon to do, holding its wire half: the name, the route, the
//! request and answer types, and who may call it. The daemon implements
//! each one once (`crates/daemon/src/ops/`), and its HTTP route, the
//! access check for it and its MCP tool come from that; the CLI calls it
//! through [`Op`] instead of spelling the method and path itself.
//!
//! The design, and what doesn't fit it, is in `docs/operations.md`. Only
//! the operations in [`ops`] are declared so far (the pilot's, `rules` and
//! `wait` #573, and the pane verbs #574); every other route is still written out in the
//! daemon's `api.rs`.

use arugula_core::Role;
use serde::{Serialize, de::DeserializeOwned};

use crate::PaneId;

/// An HTTP method, as the routes use them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }
}

/// Who may call an operation besides the owner, who may call anything.
/// The daemon's access check (`authz.rs`) reads it for the routes that are
/// operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Only the owner.
    Owner,
    /// Someone with this role on the session of the pane (or block) the
    /// path names.
    Pane(Role),
    /// The handler checks: it knows what the call reaches.
    Handler,
    /// Anyone who reached the daemon.
    Anyone,
}

/// What fills a route's `{…}` segment: nothing, or a pane.
pub trait PathArgs: Clone + Send + 'static {
    fn fill(&self, template: &str) -> String;
}

impl PathArgs for () {
    fn fill(&self, template: &str) -> String {
        template.to_owned()
    }
}

/// A pane, or a session (`/api/sessions/{id}/…`): `SessionId` is the same
/// `u32`.
impl PathArgs for PaneId {
    fn fill(&self, template: &str) -> String {
        fill_hole(template, self)
    }
}

/// A name, as a flag's (`PUT /api/flags/{name}`).
impl PathArgs for String {
    fn fill(&self, template: &str) -> String {
        fill_hole(template, self)
    }
}

/// A Doc's picture (`/api/docs/{id}/assets/{name}`): two names, filled in
/// order.
impl PathArgs for (String, String) {
    fn fill(&self, template: &str) -> String {
        fill_hole(&fill_hole(template, &self.0), &self.1)
    }
}

/// An index, as a standing rule's (`DELETE /api/rules/{index}`).
impl PathArgs for usize {
    fn fill(&self, template: &str) -> String {
        fill_hole(template, self)
    }
}

/// `template` with its `{…}` replaced by `value`.
fn fill_hole(template: &str, value: &dyn std::fmt::Display) -> String {
    match (template.find('{'), template.find('}')) {
        (Some(a), Some(b)) if a < b => format!("{}{value}{}", &template[..a], &template[b + 1..]),
        _ => template.to_owned(),
    }
}

/// A request's body, or for a GET its query string (the CLI writes it as
/// the same `key=value` pairs, and the daemon reads it with axum's `Query`).
/// A type the route takes as JSON says nothing more; one that stands for "no
/// body" says what it is without one.
pub trait Request: Serialize + DeserializeOwned + Send + 'static {
    /// The request when a route takes no body (a GET, or a POST like
    /// close's): then nothing is sent and nothing is read.
    fn without_body() -> Option<Self> {
        None
    }

    /// The request when the call has no JSON body to read (no
    /// `Content-Type`), for a route that always took its body as optional.
    fn absent() -> Option<Self> {
        None
    }
}

impl Request for crate::api::Empty {
    fn without_body() -> Option<Self> {
        Some(crate::api::Empty {})
    }
}

impl Request for crate::flags::FlagSetRequest {}

impl Request for crate::api::ClaudeLoginCode {}

impl Request for crate::telemetry::TelemetrySetRequest {}

impl Request for crate::sharing::SharingSetRequest {}

impl Request for crate::telemetry::TelemetryNoteRequest {}

impl Request for crate::feedback::FeedbackSendRequest {}

impl Request for crate::calls::CallSummariseRequest {}

impl Request for crate::api::WaitRequest {}

impl Request for crate::api::PortsQuery {}

impl Request for crate::api::LinksQuery {}

impl Request for crate::api::SendRequest {}

impl Request for crate::api::KeysRequest {}

impl Request for crate::api::MouseRequest {}

impl Request for crate::api::NvimHelpRequest {}

impl Request for crate::api::AttentionRequest {}
impl Request for crate::api::MentionsRequest {}

impl Request for crate::api::SessionSignal {}

impl Request for crate::api::ConversationSignal {}

impl Request for crate::api::PromptRequest {}

impl Request for crate::api::AskRequest {}

impl Request for crate::api::WithdrawRequest {}

impl Request for crate::api::PermitRequest {}

/// The hook input `arugula inbox` passes on as it got it.
impl Request for serde_json::Value {}

impl Request for crate::api::FollowUpRequest {}

impl Request for crate::api::FollowUpAck {}

impl Request for crate::api::IdeDiffsRequest {}

impl Request for crate::api::IdeMentionRequest {}

impl Request for crate::api::NvimOpenRequest {}

impl Request for crate::api::NvimBlockRequest {}

impl Request for crate::api::NvimTheme {}

impl Request for crate::api::ConversationsQuery {}
impl Request for crate::api::PaneConversationQuery {}

impl Request for crate::api::OpenConversationRequest {}

impl Request for crate::api::ContinueConversationRequest {}

impl Request for crate::api::ConversationsViewRequest {}

impl Request for crate::api::DocOpenRequest {}

impl Request for crate::api::DocShareRequest {}

impl Request for crate::api::DocMoveRequest {}

impl Request for crate::api::Subscription {}

impl Request for crate::api::NotifyRequest {}

impl Request for crate::api::StudioLoginRequest {}

impl Request for crate::api::AcpAgent {}

impl Request for crate::api::FollowerLinkRequest {}

impl Request for crate::api::InstallAdapterRequest {
    fn absent() -> Option<Self> {
        Some(Self::default())
    }
}

// #578 part a: fs, hosts, setup.
impl Request for crate::fs::FsQuery {}

impl Request for crate::fs::CdRequest {}

impl Request for crate::hosts::AddHost {}

impl Request for crate::setup::SetupQuery {}

/// The body may be left off (the page sends none to start a join).
impl Request for crate::setup::ControlJoinRequest {
    fn absent() -> Option<Self> {
        Some(Self::default())
    }
}

// #578 part b: access and credentials.
impl Request for crate::api::ShareRequest {}

impl Request for crate::api::GuestInviteRequest {}

impl Request for crate::api::AclSetRequest {}

impl Request for crate::api::LinkRequest {}

impl Request for crate::api::InviteRequest {}

impl Request for crate::api::TeamPinsRequest {}

impl Request for crate::api::McpTokenRequest {}

/// One operation's wire half.
pub trait Op: Send + Sync + 'static {
    /// Its own name, `noun.verb`, not any surface's (the CLI command or MCP
    /// tool it is reached by may be renamed or dropped): for logs, errors
    /// and the checked-in tables.
    const NAME: &'static str;
    const METHOD: Method;
    /// Its route, with `{id}` where [`Op::Path`] goes.
    const PATH: &'static str;
    const ACCESS: Access;
    /// The flag (`arugula_proto::flags`) the machine needs on for this
    /// operation: its MCP tool or kind is listed only with it, and every way
    /// in (its route, its tool by name) is refused without it (#347).
    const FLAG: Option<&'static str> = None;
    /// Types into a pane, or speaks for what runs in it (its agent's hooks:
    /// attention, questions, permission prompts, the inbox), so needs the
    /// owner's trust on their machine (M14): `authz::check` asks the mux
    /// whether the caller may (`ops::drives`).
    const DRIVES: bool = false;
    /// A GET whose answer grants access (a sign-in link, a list of tokens):
    /// a read-only MCP token can't call it. Any other GET is read-only.
    const CREDENTIAL: bool = false;
    /// What fills the route's `{…}`.
    type Path: PathArgs;
    type Req: Request;
    type Res: Serialize + DeserializeOwned + Send + 'static;

    /// The route with its path filled in.
    fn path(p: &Self::Path) -> String {
        p.fill(Self::PATH)
    }
}

/// Every operation, in one place: the access check, the MCP tool list and
/// the web client's table (`proto.gen.ts`) look each one up here. Called as
/// `every_op!(m)`, it calls `m!(path::to::Op)` for each, in this order.
#[macro_export]
macro_rules! every_op {
    ($m:ident) => {
        $m!($crate::op::ops::ListPanes);
        $m!($crate::op::ops::ClosePane);
        $m!($crate::op::ops::ShellEnvGet);
        $m!($crate::op::ops::ShellEnvRefresh);
        $m!($crate::op::ops::ClaudeLoginStart);
        $m!($crate::op::ops::ClaudeLoginFinish);
        $m!($crate::op::ops::ClaudeLoginCancel);
        $m!($crate::op::ops::FlagsList);
        $m!($crate::op::ops::FlagSet);
        $m!($crate::op::ops::TelemetryGet);
        $m!($crate::op::ops::TelemetrySet);
        $m!($crate::op::ops::TelemetryNote);
        $m!($crate::op::ops::FeedbackSend);
        $m!($crate::op::ops::CallSummarise);
        $m!($crate::op::ops::SharingGet);
        $m!($crate::op::ops::SharingSet);
        $m!($crate::op::ops::RemoteSessionsList);
        $m!($crate::op::ops::RulesList);
        $m!($crate::op::ops::RulesForgetAll);
        $m!($crate::op::ops::RuleForget);
        $m!($crate::op::ops::DocLinkGet);
        $m!($crate::op::ops::DocLinkDelete);
        $m!($crate::op::ops::DocsList);
        $m!($crate::op::ops::DocOpen);
        $m!($crate::op::ops::DocShare);
        $m!($crate::op::ops::DocDelete);
        $m!($crate::op::ops::DocMove);
        $m!($crate::op::ops::DocsTeam);
        $m!($crate::op::ops::DocPreviewGet);
        $m!($crate::op::ops::DocRead);
        $m!($crate::op::ops::DocAssetGet);
        $m!($crate::op::ops::AgentCanGet);
        $m!($crate::op::ops::PaneWait);
        $m!($crate::op::ops::PaneSend);
        $m!($crate::op::ops::PaneKeys);
        $m!($crate::op::ops::PaneMouse);
        $m!($crate::op::ops::PaneAttention);
        $m!($crate::op::ops::PaneMentions);
        $m!($crate::op::ops::PaneFollowUp);
        $m!($crate::op::ops::PanePrompt);
        $m!($crate::op::ops::PaneAsk);
        $m!($crate::op::ops::PaneAskWithdraw);
        $m!($crate::op::ops::PanePermit);
        $m!($crate::op::ops::PaneInbox);
        $m!($crate::op::ops::PaneFollowUpAck);
        $m!($crate::op::ops::PaneProcess);
        $m!($crate::op::ops::PanePorts);
        $m!($crate::op::ops::PaneDetection);
        $m!($crate::op::ops::PaneDiffOf);
        $m!($crate::op::ops::PaneDrivers);
        $m!($crate::op::ops::PaneNvimOpen);
        $m!($crate::op::ops::IdeGet);
        $m!($crate::op::ops::IdeSet);
        $m!($crate::op::ops::IdeMention);
        $m!($crate::op::ops::NvimPluginInstall);
        $m!($crate::op::ops::NvimPluginGet);
        $m!($crate::op::ops::NvimPluginRemove);
        $m!($crate::op::ops::PaneNvimHelp);
        $m!($crate::op::ops::NvimBlockOpen);
        $m!($crate::op::ops::NvimBlockTheme);
        $m!($crate::op::ops::AgentsGet);
        $m!($crate::op::ops::AgentsRefresh);
        $m!($crate::op::ops::AdaptersList);
        $m!($crate::op::ops::AdapterInstall);
        $m!($crate::op::ops::AcpAgentsList);
        $m!($crate::op::ops::AcpAgentAdd);
        $m!($crate::op::ops::AcpAgentRemove);
        $m!($crate::op::ops::ConversationsList);
        $m!($crate::op::ops::ConversationOpen);
        $m!($crate::op::ops::ConversationContinue);
        $m!($crate::op::ops::ConversationsViewSet);
        $m!($crate::op::ops::PaneSessionSignal);
        $m!($crate::op::ops::ConversationSessionSignal);
        $m!($crate::op::ops::PaneConversationOf);
        $m!($crate::op::ops::PaneRestartAgent);
        $m!($crate::op::ops::MachinesList);
        $m!($crate::op::ops::MachineReset);
        $m!($crate::op::ops::PushKeyGet);
        $m!($crate::op::ops::PushSubscribe);
        $m!($crate::op::ops::PushTest);
        $m!($crate::op::ops::NotifyGet);
        $m!($crate::op::ops::NotifySet);
        // #578 part a: fs, hosts, setup.
        $m!($crate::op::ops::FsListGet);
        $m!($crate::op::ops::FsStatGet);
        $m!($crate::op::ops::FsRecentGet);
        $m!($crate::op::ops::PaneCd);
        $m!($crate::op::ops::HostGet);
        $m!($crate::op::ops::HostsList);
        $m!($crate::op::ops::HostAdd);
        $m!($crate::op::ops::HostRemove);
        $m!($crate::op::ops::SetupGet);
        $m!($crate::op::ops::SetupTailscale);
        $m!($crate::op::ops::SetupControl);
        $m!($crate::op::ops::SetupClaude);
        $m!($crate::op::ops::SetupHooks);
        $m!($crate::op::ops::SetupAgent);
        // #578 part b: access and credentials.
        $m!($crate::op::ops::SharesList);
        $m!($crate::op::ops::ShareMint);
        $m!($crate::op::ops::ShareRevoke);
        $m!($crate::op::ops::GuestsList);
        $m!($crate::op::ops::GuestMint);
        $m!($crate::op::ops::GuestRevoke);
        $m!($crate::op::ops::AclGet);
        $m!($crate::op::ops::AclSet);
        $m!($crate::op::ops::AccessGet);
        $m!($crate::op::ops::LinkMint);
        $m!($crate::op::ops::LinksList);
        $m!($crate::op::ops::LinkRevoke);
        $m!($crate::op::ops::InviteSend);
        $m!($crate::op::ops::TeamPinsGet);
        $m!($crate::op::ops::TeamPinsSet);
        $m!($crate::op::ops::McpTokensList);
        $m!($crate::op::ops::McpTokenMint);
        $m!($crate::op::ops::McpTokenRevoke);
        $m!($crate::op::ops::SigninLinkGet);
        // #578 part c: sandboxes, studio.
        $m!($crate::op::ops::SandboxesList);
        $m!($crate::op::ops::StudioGet);
        $m!($crate::op::ops::StudioLogin);
        $m!($crate::op::ops::StudioLogout);
        $m!($crate::op::ops::StudioAppsList);
        $m!($crate::op::ops::StudioFollow);
        $m!($crate::op::ops::StudioUnfollow);
        // A hosted workspace's setup (M183).
        $m!($crate::op::ops::HostedSetupGet);
    };
}

/// The operations declared so far.
pub mod ops {
    use super::{Access, Method, Op, Role};
    use crate::{
        Machine, PaneId,
        api::{
            AccessView, AclSetRequest, AcpAgent, AcpAgents, Adapters, AgentCan, AgentsInventory, AskAnswer, AskRequest,
            AttentionRequest, ContinueConversationRequest, ContinueConversationResponse, ConversationList,
            ConversationsQuery, ConversationsView, ConversationsViewRequest, DetectionAnswer, DocAsset, DocContent,
            DocLinkUrl, DocMoveRequest, DocMoved, DocOpenRequest, DocOpened, DocPreview, DocRow, DocShareRequest,
            DocTeams, DriverEntry, Empty, FollowUpAck, FollowUpRequest, FollowedUp, FollowerLinkRequest, GuestInvite,
            GuestInviteRequest, IdeDiffs, IdeDiffsRequest, IdeInfo, IdeMentionRequest, IdeMentioned, InboxAnswer,
            InstallAdapterRequest, InviteRequest, Invited, KeysRequest, LinkRequest, LinksQuery, McpTokenRequest,
            MentionsRequest, MouseRequest, NotifyPref, NotifyRequest, NvimBlockOpened, NvimBlockRequest,
            NvimHelpRequest, NvimOpenRequest, NvimOpened, NvimPluginCopies, NvimPluginInstalled, NvimPluginRemoved,
            NvimTheme, NvimThemed, OpenConversationRequest, OpenConversationResponse, PaneConversation,
            PaneConversationQuery, PaneDiff, PaneSummary, PermitAnswer, PermitRequest, Ports, PortsQuery, Process,
            PromptRequest, PromptResult, PushKey, PushSubscriptions, Rules, RunResponse, SendRequest, SessionLink,
            Share, ShareRequest, ShellEnv, SigninLink, StudioApps, StudioLoggedIn, StudioLoginRequest, StudioStatus,
            Subscription, TeamPins, TeamPinsRequest, TokenInfo, WaitRequest, WaitResult, WithdrawRequest,
        },
        calls::{CallSummariseRequest, CallSummarised},
        feedback::{FeedbackSendRequest, FeedbackSent},
        flags::{FlagInfo, FlagSetRequest},
        hosts::SandboxList,
        sharing::{RemoteSessions, Sharing, SharingSetRequest},
        telemetry::{TelemetryInfo, TelemetryNoteRequest, TelemetrySetRequest},
    };

    /// `GET /api/panes`: every pane and block (`arugula ls`, MCP's `list`
    /// kind panes).
    pub struct ListPanes;

    impl Op for ListPanes {
        const NAME: &'static str = "panes.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/panes";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Vec<PaneSummary>;
    }

    /// `POST /api/panes/N/close`: close a pane, ending what runs in it; its
    /// output stays in history (`arugula close`, MCP's `close`).
    pub struct ClosePane;

    impl Op for ClosePane {
        const NAME: &'static str = "pane.close";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/close";
        const ACCESS: Access = Access::Pane(Role::Editor);
        type Path = PaneId;
        type Req = Empty;
        type Res = crate::api::Closed;
    }

    /// `GET /api/hosts/self/shell-env` (#74): the shell environment blocks
    /// that run your tools get (`arugula shell-env`).
    pub struct ShellEnvGet;

    impl Op for ShellEnvGet {
        const NAME: &'static str = "shell_env.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/hosts/self/shell-env";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = ShellEnv;
    }

    /// `POST /api/hosts/self/shell-env/refresh`: the same, resolved again
    /// (`arugula shell-env --refresh`).
    pub struct ShellEnvRefresh;

    impl Op for ShellEnvRefresh {
        const NAME: &'static str = "shell_env.refresh";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/hosts/self/shell-env/refresh";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = ShellEnv;
    }

    /// `POST /api/hosted/claude-login` (Arugula #2203): on a cloud
    /// workspace's box, start Sign in with Claude: its `claude setup-token`,
    /// answering the claude.ai link to open. The owner's: on a box, the
    /// project's owners, who set its keys.
    pub struct ClaudeLoginStart;

    impl Op for ClaudeLoginStart {
        const NAME: &'static str = "claude_login.start";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/hosted/claude-login";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = crate::api::ClaudeLoginLink;
    }

    /// `POST /api/hosted/claude-login/code` (Arugula #2203): the code
    /// claude.ai showed, answering the Claude plan's token, which the page
    /// sets as the project's Anthropic key. Never kept on the box.
    pub struct ClaudeLoginFinish;

    impl Op for ClaudeLoginFinish {
        const NAME: &'static str = "claude_login.finish";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/hosted/claude-login/code";
        const ACCESS: Access = Access::Owner;
        // Its answer is a credential.
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = crate::api::ClaudeLoginCode;
        type Res = crate::api::ClaudeLoginToken;
    }

    /// `DELETE /api/hosted/claude-login` (Arugula #2203): end the sign-in
    /// under way.
    pub struct ClaudeLoginCancel;

    impl Op for ClaudeLoginCancel {
        const NAME: &'static str = "claude_login.cancel";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/hosted/claude-login";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/flags` (#464): every flag with its state, for the owner's
    /// Settings.
    pub struct FlagsList;

    impl Op for FlagsList {
        const NAME: &'static str = "flags.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/flags";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Vec<FlagInfo>;
    }

    /// `PUT /api/flags/NAME` (#464): turn a flag on or off here. It takes
    /// effect at once; pages read `HostFeatures` when they load.
    pub struct FlagSet;

    impl Op for FlagSet {
        const NAME: &'static str = "flag.set";
        const METHOD: Method = Method::Put;
        const PATH: &'static str = "/api/flags/{name}";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = FlagSetRequest;
        type Res = FlagInfo;
    }

    /// `GET /api/telemetry` (M101): whether this machine sends telemetry,
    /// why, and the next report as it would be sent. The owner's in person:
    /// it holds the install id, so no agent or read-only token reads it.
    pub struct TelemetryGet;

    impl Op for TelemetryGet {
        const NAME: &'static str = "telemetry.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/telemetry";
        const ACCESS: Access = Access::Owner;
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = Empty;
        type Res = TelemetryInfo;
    }

    /// `PUT /api/telemetry` (M101): the owner's answer. Yes sends the first
    /// report at once; no deletes the install id and what wasn't sent.
    pub struct TelemetrySet;

    impl Op for TelemetrySet {
        const NAME: &'static str = "telemetry.set";
        const METHOD: Method = Method::Put;
        const PATH: &'static str = "/api/telemetry";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = TelemetrySetRequest;
        type Res = TelemetryInfo;
    }

    /// `POST /api/telemetry/note` (M103): the web client's counts since its
    /// last note (views it opened, errors it hit), added to the day's while
    /// telemetry is on. Nothing while it's off. The owner's in person.
    pub struct TelemetryNote;

    impl Op for TelemetryNote {
        const NAME: &'static str = "telemetry.note";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/telemetry/note";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = TelemetryNoteRequest;
        type Res = Empty;
    }

    /// `POST /api/feedback` (Arugula #1213, #1216): send what the person or
    /// agent wrote to the hosted control, with the context the daemon fills
    /// in (`arugula feedback`, MCP's `feedback`). Where control can't be
    /// reached it's queued and sent later. An agent's is refused where the
    /// owner turned agents' feedback off; a person's never is.
    pub struct FeedbackSend;

    impl Op for FeedbackSend {
        const NAME: &'static str = "feedback.send";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/feedback";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = FeedbackSendRequest;
        type Res = FeedbackSent;
    }

    /// `POST /api/calls/summary` (Arugula #2173): summarise a room's call
    /// again, from its transcript posts up to `to`, on the machine that
    /// transcribed it (`arugula calls summarise`): for a call whose summary
    /// never ran. Control gives the ticket, only to a machine of the
    /// account that transcribed the call, and once per call.
    pub struct CallSummarise;

    impl Op for CallSummarise {
        const NAME: &'static str = "calls.summarise";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/calls/summary";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = CallSummariseRequest;
        type Res = CallSummarised;
    }

    /// `GET /api/sharing` (native #205): the machine's sharing settings
    /// (Guest SSH access). The owner's in person, as telemetry's are.
    pub struct SharingGet;

    impl Op for SharingGet {
        const NAME: &'static str = "sharing.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/sharing";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Sharing;
    }

    /// `PUT /api/sharing` (native #205): the owner turns a sharing setting
    /// on or off here. It counts at once; pages read `HostFeatures` again.
    pub struct SharingSet;

    impl Op for SharingSet {
        const NAME: &'static str = "sharing.set";
        const METHOD: Method = Method::Put;
        const PATH: &'static str = "/api/sharing";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = SharingSetRequest;
        type Res = Sharing;
    }

    /// `GET /api/remote-sessions` (Arugula #1094): who reached this machine
    /// through control, newest first, from its own log (aru-141), and
    /// whether they may type now. The owner's: a viewer or an editor of a
    /// session learns nothing of who else came.
    pub struct RemoteSessionsList;

    impl Op for RemoteSessionsList {
        const NAME: &'static str = "remote_sessions.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/remote-sessions";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = RemoteSessions;
    }

    /// `GET /api/rules`: standing tool permission rules.
    pub struct RulesList;

    impl Op for RulesList {
        const NAME: &'static str = "rules.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/rules";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Rules;
    }

    /// `DELETE /api/rules`: forget every standing rule (`arugula rules
    /// --forget-all`).
    pub struct RulesForgetAll;

    impl Op for RulesForgetAll {
        const NAME: &'static str = "rules.forget_all";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/rules";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Empty;
    }

    /// `DELETE /api/rules/N`: forget one standing rule (`arugula rules
    /// --forget N`).
    pub struct RuleForget;

    impl Op for RuleForget {
        const NAME: &'static str = "rule.forget";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/rules/{index}";
        const ACCESS: Access = Access::Owner;
        type Path = usize;
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/doc-links/ID` (#1066): the URL, key and all, of a Doc this
    /// machine shared, for the account's list to copy. The owner's, and
    /// never an agent's: it would read the key back.
    pub struct DocLinkGet;

    impl Op for DocLinkGet {
        const NAME: &'static str = "doc_link.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/doc-links/{id}";
        const ACCESS: Access = Access::Owner;
        // The URL holds the key that opens the Doc.
        const CREDENTIAL: bool = true;
        type Path = String;
        type Req = Empty;
        type Res = DocLinkUrl;
    }

    /// `DELETE /api/doc-links/ID` (#1066): unshare a Doc this machine
    /// shared, whether or not its block is still open.
    pub struct DocLinkDelete;

    impl Op for DocLinkDelete {
        const NAME: &'static str = "doc_link.delete";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/doc-links/{id}";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/docs` (#1493): the Docs in the library, newest first, each
    /// with the block that shows it and its link's dates.
    pub struct DocsList;

    impl Op for DocsList {
        const NAME: &'static str = "docs.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/docs";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Vec<DocRow>;
    }

    /// `POST /api/docs/open` (#1493): a Doc from the library in a block; the
    /// block that has it open already, if one does.
    pub struct DocOpen;

    impl Op for DocOpen {
        const NAME: &'static str = "doc.open";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/docs/open";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = DocOpenRequest;
        type Res = DocOpened;
    }

    /// `POST /api/docs/ID/share` (Arugula #819): share a Doc with a link, or
    /// update the link it has, whether or not a block shows it. The owner's,
    /// and never an agent's, as the block's own `doc_share` is. The answer
    /// holds the key, as `DocLinkGet`'s does.
    pub struct DocShare;

    impl Op for DocShare {
        const NAME: &'static str = "doc.share";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/docs/{id}/share";
        const ACCESS: Access = Access::Owner;
        // The URL holds the key that opens the Doc.
        const CREDENTIAL: bool = true;
        type Path = String;
        type Req = DocShareRequest;
        type Res = DocLinkUrl;
    }

    /// `GET /api/docs/ID/preview` (#588): a Doc's first paragraphs, read
    /// without opening a block, so its list can show them.
    pub struct DocPreviewGet;

    impl Op for DocPreviewGet {
        const NAME: &'static str = "doc.preview";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/docs/{id}/preview";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = Empty;
        type Res = DocPreview;
    }

    /// `GET /api/docs/ID/content` (#608): a whole Doc, read without opening a
    /// block or changing which block has it, so its list can show it.
    pub struct DocRead;

    impl Op for DocRead {
        const NAME: &'static str = "doc.read";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/docs/{id}/content";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = Empty;
        type Res = DocContent;
    }

    /// `GET /api/docs/ID/assets/NAME` (#608): one of a Doc's pictures.
    pub struct DocAssetGet;

    impl Op for DocAssetGet {
        const NAME: &'static str = "doc.asset";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/docs/{id}/assets/{name}";
        const ACCESS: Access = Access::Owner;
        type Path = (String, String);
        type Req = Empty;
        type Res = DocAsset;
    }

    /// `DELETE /api/docs/ID` (#1493): unshare a Doc, close its block and
    /// remove it. The machine's own account's, and never an agent's.
    pub struct DocDelete;

    impl Op for DocDelete {
        const NAME: &'static str = "doc.delete";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/docs/{id}";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = Empty;
        type Res = Empty;
    }

    /// `POST /api/docs/ID/move` (Arugula #863): give a Doc to a team's
    /// project, or the owner's personal one (Arugula #1026). The project's Doc is made from it, its copy on the platform comes
    /// down, and the library keeps a hidden pointer that open blocks, `doc
    /// open` and old links follow. The owner's, and their own agents'.
    pub struct DocMove;

    impl Op for DocMove {
        const NAME: &'static str = "doc.move";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/docs/{id}/move";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = DocMoveRequest;
        type Res = DocMoved;
    }

    /// `GET /api/docs/team` (Arugula #863): the team a Doc would move to.
    pub struct DocsTeam;

    impl Op for DocsTeam {
        const NAME: &'static str = "docs.team";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/docs/team";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = DocTeams;
    }

    /// `GET /api/agent-can`: the card *What your agent can do here*, a line
    /// per MCP tool this machine offers its agents.
    pub struct AgentCanGet;

    impl Op for AgentCanGet {
        const NAME: &'static str = "agent_can.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/agent-can";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Vec<AgentCan>;
    }

    /// `GET /api/panes/N/wait?until=…`: wait for a command's end, an exit, a
    /// match or an agent's attention (`arugula wait`). The query string is
    /// the request.
    pub struct PaneWait;

    impl Op for PaneWait {
        const NAME: &'static str = "pane.wait";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/panes/{id}/wait";
        const ACCESS: Access = Access::Pane(Role::Viewer);
        type Path = PaneId;
        type Req = WaitRequest;
        type Res = WaitResult;
    }
    /// `POST /api/panes/N/send`: type text into a pane, with Enter or not
    /// (`arugula send`).
    pub struct PaneSend;

    impl Op for PaneSend {
        const NAME: &'static str = "pane.send";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/send";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = SendRequest;
        type Res = Empty;
    }

    /// `POST /api/panes/N/keys`: press named keys in a pane (`arugula keys`).
    pub struct PaneKeys;

    impl Op for PaneKeys {
        const NAME: &'static str = "pane.keys";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/keys";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = KeysRequest;
        type Res = Empty;
    }

    /// `POST /api/panes/N/mouse`: a click, press, release or drag at a cell
    /// (`arugula mouse`).
    pub struct PaneMouse;

    impl Op for PaneMouse {
        const NAME: &'static str = "pane.mouse";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/mouse";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = MouseRequest;
        type Res = Empty;
    }

    /// `POST /api/panes/N/attention`: say what a pane wants (`arugula
    /// attention STATE`, a hook's call). It types nothing.
    pub struct PaneAttention;

    impl Op for PaneAttention {
        const NAME: &'static str = "pane.attention";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/attention";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = AttentionRequest;
        type Res = Empty;
    }

    /// `POST /api/panes/N/mentions` (#579): let teammates' agents mention
    /// this session, or not (`arugula mentions on|off %N`). The owner's.
    pub struct PaneMentions;

    impl Op for PaneMentions {
        const NAME: &'static str = "pane.mentions";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/mentions";
        const ACCESS: Access = Access::Owner;
        type Path = PaneId;
        type Req = MentionsRequest;
        type Res = Empty;
    }

    /// `POST /api/panes/N/followup` (M29): the agent in a pane's next
    /// instruction.
    pub struct PaneFollowUp;

    impl Op for PaneFollowUp {
        const NAME: &'static str = "pane.followup";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/followup";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = FollowUpRequest;
        type Res = FollowedUp;
    }

    /// `POST /api/panes/N/prompt` (#147): prompt the agent in a pane and
    /// wait for its turn (`arugula send --wait`, MCP's `prompt_agent`). It
    /// types an instruction, so it's `DRIVES` (#959).
    pub struct PanePrompt;

    impl Op for PanePrompt {
        const NAME: &'static str = "pane.prompt";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/prompt";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = PromptRequest;
        type Res = PromptResult;
    }

    /// `POST /api/panes/N/ask` (`arugula ask`): AskUserQuestion's questions
    /// on a card beside the pane, until someone answers. The card goes if
    /// the caller does.
    pub struct PaneAsk;

    impl Op for PaneAsk {
        const NAME: &'static str = "pane.ask";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/ask";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = AskRequest;
        type Res = AskAnswer;
    }

    /// `POST /api/panes/N/ask/withdraw`: the asker gave up.
    pub struct PaneAskWithdraw;

    impl Op for PaneAskWithdraw {
        const NAME: &'static str = "pane.ask_withdraw";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/ask/withdraw";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = WithdrawRequest;
        type Res = Empty;
    }

    /// `POST /api/panes/N/permit` (M29, `arugula hook`): Claude Code's
    /// permission prompt on a card, until someone answers. The card goes if
    /// the caller does.
    pub struct PanePermit;

    impl Op for PanePermit {
        const NAME: &'static str = "pane.permit";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/permit";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = PermitRequest;
        type Res = PermitAnswer;
    }

    /// `POST /api/panes/N/inbox` (M29, `arugula inbox`): wait for a
    /// follow-up for the agent. The waiter goes if the caller does.
    pub struct PaneInbox;

    impl Op for PaneInbox {
        const NAME: &'static str = "pane.inbox";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/inbox";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = serde_json::Value;
        type Res = InboxAnswer;
    }

    /// `POST /api/panes/N/followup-ack` (#630, `arugula inbox` and `arugula
    /// hook`): a follow-up the CLI was given is printed for Claude Code, so
    /// the daemon stops keeping it.
    pub struct PaneFollowUpAck;

    impl Op for PaneFollowUpAck {
        const NAME: &'static str = "pane.followup_ack";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/followup-ack";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = FollowUpAck;
        type Res = Empty;
    }

    /// `GET /api/panes/N/process`: a pane's foreground process (`arugula
    /// process`).
    pub struct PaneProcess;

    impl Op for PaneProcess {
        const NAME: &'static str = "pane.process";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/panes/{id}/process";
        const ACCESS: Access = Access::Pane(Role::Viewer);
        type Path = PaneId;
        type Req = Empty;
        type Res = Process;
    }

    /// `GET /api/panes/N/ports` (#150): the ports listening where *Open a
    /// port…* beside the pane would open one, for it to offer. The owner's,
    /// like port blocks.
    pub struct PanePorts;

    impl Op for PanePorts {
        const NAME: &'static str = "pane.ports";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/panes/{id}/ports";
        const ACCESS: Access = Access::Owner;
        type Path = PaneId;
        type Req = PortsQuery;
        type Res = Ports;
    }

    /// `GET /api/panes/N/detection` (#145): how the screen of the agent in a
    /// pane reads, rule by rule (`arugula describe --detection`).
    pub struct PaneDetection;

    impl Op for PaneDetection {
        const NAME: &'static str = "pane.detection";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/panes/{id}/detection";
        const ACCESS: Access = Access::Pane(Role::Viewer);
        type Path = PaneId;
        type Req = Empty;
        type Res = DetectionAnswer;
    }

    /// `GET /api/panes/N/diff` (M28): the edit a pane's diff card shows,
    /// before and after.
    pub struct PaneDiffOf;

    impl Op for PaneDiffOf {
        const NAME: &'static str = "pane.diff";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/panes/{id}/diff";
        const ACCESS: Access = Access::Pane(Role::Viewer);
        type Path = PaneId;
        type Req = Empty;
        type Res = PaneDiff;
    }

    /// `GET /api/panes/N/drivers` (M13): who typed in a pane, by handoff
    /// (`arugula log --who`). The owner's: a guest has no route to it.
    pub struct PaneDrivers;

    impl Op for PaneDrivers {
        const NAME: &'static str = "pane.drivers";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/panes/{id}/drivers";
        const ACCESS: Access = Access::Owner;
        type Path = PaneId;
        type Req = Empty;
        type Res = Vec<DriverEntry>;
    }

    /// `GET /api/ide` (M28): arugulad as Claude Code's IDE, and the other
    /// IDEs registered beside it (`arugula ide`).
    pub struct IdeGet;

    impl Op for IdeGet {
        const NAME: &'static str = "ide.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/ide";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = IdeInfo;
    }

    /// `PUT /api/ide {"diffs": NAME}`: which IDE gets Claude Code's diffs
    /// (`arugula ide --diffs`).
    pub struct IdeSet;

    impl Op for IdeSet {
        const NAME: &'static str = "ide.set";
        const METHOD: Method = Method::Put;
        const PATH: &'static str = "/api/ide";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = IdeDiffsRequest;
        type Res = IdeDiffs;
    }

    /// `POST /api/panes/N/nvim` (#1731): Open in editor when the Editor
    /// preference is nvim: the file at its line in the nvim already running
    /// in the pane, else in its tab, else in a new pane beside it running
    /// nvim. The owner's, as editor blocks are.
    pub struct PaneNvimOpen;

    impl Op for PaneNvimOpen {
        const NAME: &'static str = "pane.nvim_open";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/nvim";
        const ACCESS: Access = Access::Owner;
        type Path = PaneId;
        type Req = NvimOpenRequest;
        type Res = NvimOpened;
    }

    /// `POST /api/ide/mention` (M28): put `@file#Lstart-end` in Claude
    /// Code's prompt in a pane, as an IDE does. Typing there needs editor
    /// access, which the handler checks on the pane named in the body.
    pub struct IdeMention;

    impl Op for IdeMention {
        const NAME: &'static str = "ide.mention";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/ide/mention";
        const ACCESS: Access = Access::Handler;
        type Path = ();
        type Req = IdeMentionRequest;
        type Res = IdeMentioned;
    }

    /// `POST /api/panes/N/nvim-plugin` (#1733): install arugula.nvim into
    /// the nvim pane N runs, in its own package directory on the pane's
    /// machine (never `init.lua`), then load it into that nvim and let it
    /// join as the pane, without restarting nvim. Refused when the nvim
    /// already has arugula.nvim from elsewhere (a plugin manager's copy).
    /// The "Add arugula.nvim" tip calls it (#1735).
    pub struct NvimPluginInstall;

    impl Op for NvimPluginInstall {
        const NAME: &'static str = "nvim_plugin.install";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/nvim-plugin";
        const ACCESS: Access = Access::Owner;
        type Path = PaneId;
        type Req = Empty;
        type Res = NvimPluginInstalled;
    }

    /// `GET /api/nvim-plugin` (#1733): the copies of arugula.nvim Arugula
    /// installed on this machine, and the version it carries.
    pub struct NvimPluginGet;

    impl Op for NvimPluginGet {
        const NAME: &'static str = "nvim_plugin.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/nvim-plugin";
        const ACCESS: Access = Access::Owner;
        /// It names install paths on this machine: the owner's, like
        /// install and remove, and not a read-only MCP token's.
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = Empty;
        type Res = NvimPluginCopies;
    }

    /// `DELETE /api/nvim-plugin` (#1733): Settings > Editor > "Remove
    /// arugula.nvim": deletes the copies Arugula installed here,
    /// and only those.
    pub struct NvimPluginRemove;

    impl Op for NvimPluginRemove {
        const NAME: &'static str = "nvim_plugin.remove";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/nvim-plugin";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = NvimPluginRemoved;
    }

    /// `POST /api/panes/N/nvim/help` (#1735): `:help <tag>` in the nvim
    /// pane N runs, over its own RPC socket, with or without arugula.nvim:
    /// nvim's key tip's button. Refused (409) when the pane runs no nvim
    /// Arugula can reach, or nvim has no such help; the page then opens
    /// nvim's online docs instead.
    pub struct PaneNvimHelp;

    impl Op for PaneNvimHelp {
        const NAME: &'static str = "pane.nvim_help";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/nvim/help";
        const ACCESS: Access = Access::Owner;
        type Path = PaneId;
        type Req = NvimHelpRequest;
        type Res = Empty;
    }

    /// `POST /api/panes/N/nvim-block` (#1734): "New editor block" with
    /// nvim: a terminal beside pane N, typed as an editor, running nvim in
    /// a folder (or at a file and line) on N's machine, with arugula.nvim
    /// loaded from the daemon and the page's colors. The owner's, as
    /// editor blocks are.
    pub struct NvimBlockOpen;

    impl Op for NvimBlockOpen {
        const NAME: &'static str = "nvim_block.open";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/nvim-block";
        const ACCESS: Access = Access::Owner;
        type Path = PaneId;
        type Req = NvimBlockRequest;
        type Res = NvimBlockOpened;
    }

    /// `POST /api/nvim/theme` (#1734): the page's colors for this machine's
    /// nvim blocks, applied at once and to each one that starts. The
    /// owner's.
    pub struct NvimBlockTheme;

    impl Op for NvimBlockTheme {
        const NAME: &'static str = "nvim_block.theme";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/nvim/theme";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = NvimTheme;
        type Res = NvimThemed;
    }

    /// `GET /api/hosts/self/agents` (#145): the agents configured on this
    /// machine, as `chant audit --agents` last found them, and which screen
    /// rule sets run here because of it (`arugula describe --agents`).
    pub struct AgentsGet;

    impl Op for AgentsGet {
        const NAME: &'static str = "agents.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/hosts/self/agents";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = AgentsInventory;
    }

    /// `POST /api/hosts/self/agents/refresh`: ask chant again, and wait
    /// (`arugula describe --agents --refresh`).
    pub struct AgentsRefresh;

    impl Op for AgentsRefresh {
        const NAME: &'static str = "agents.refresh";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/hosts/self/agents/refresh";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = AgentsInventory;
    }

    /// `GET /api/agents/adapters` (#111): whether Claude Code's and Codex's
    /// adapters can start here, and the command that installs each.
    pub struct AdaptersList;

    impl Op for AdaptersList {
        const NAME: &'static str = "adapters.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/agents/adapters";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = Adapters;
    }

    /// `POST /api/agents/adapters/KIND/install` (#111): its `npm install`,
    /// in a new pane (beside `split`, else a tab) to watch. The body is
    /// optional.
    pub struct AdapterInstall;

    impl Op for AdapterInstall {
        const NAME: &'static str = "adapter.install";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/agents/adapters/{kind}/install";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = InstallAdapterRequest;
        type Res = RunResponse;
    }

    /// `GET /api/agents/acp` (Arugula #1598): this machine's named ACP
    /// agents, which an approval card may start by name.
    pub struct AcpAgentsList;

    impl Op for AcpAgentsList {
        const NAME: &'static str = "acp_agents.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/agents/acp";
        const ACCESS: Access = Access::Owner;
        // A command line can carry a key: the owner's in person, as
        // telemetry's is.
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = Empty;
        type Res = AcpAgents;
    }

    /// `POST /api/agents/acp` (Arugula #1598): set up a named ACP agent
    /// here. A name already taken, or one that isn't a short slug, is
    /// refused.
    pub struct AcpAgentAdd;

    impl Op for AcpAgentAdd {
        const NAME: &'static str = "acp_agent.add";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/agents/acp";
        const ACCESS: Access = Access::Owner;
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = AcpAgent;
        type Res = AcpAgents;
    }

    /// `DELETE /api/agents/acp/NAME` (Arugula #1598): take a named ACP
    /// agent away. A card that names it fails when it's approved.
    pub struct AcpAgentRemove;

    impl Op for AcpAgentRemove {
        const NAME: &'static str = "acp_agent.remove";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/agents/acp/{name}";
        const ACCESS: Access = Access::Owner;
        const CREDENTIAL: bool = true;
        type Path = String;
        type Req = Empty;
        type Res = AcpAgents;
    }

    /// `GET /api/conversations` (M33): Claude Code conversations on this
    /// machine, newest first, with the block that has each one open
    /// (`arugula claude ls`). The query string is the request.
    pub struct ConversationsList;

    impl Op for ConversationsList {
        const NAME: &'static str = "conversations.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/conversations";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = ConversationsQuery;
        type Res = ConversationList;
    }

    /// `POST /api/panes/N/session-signal` (#396, a spike): what Claude Code
    /// in a pane says about its session from inside it (the window's fill,
    /// the model and effort, a compaction), from the Claude Code mod
    /// through `arugula session-signal`. Answers the pane's context.
    pub struct PaneSessionSignal;

    impl Op for PaneSessionSignal {
        const NAME: &'static str = "pane.session_signal";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/session-signal";
        const ACCESS: Access = Access::Pane(Role::Editor);
        type Path = PaneId;
        type Req = crate::api::SessionSignal;
        type Res = crate::api::SessionSignaled;
    }

    /// `POST /api/conversations/session-signal` (#453): the same signal
    /// keyed by Claude Code's session id, with the pane optional: what
    /// `arugula session-signal` sends, from a terminal pane or from no pane
    /// at all (an editor, the desktop app). Answers the session's context
    /// and the pane it shows on, if any.
    pub struct ConversationSessionSignal;

    impl Op for ConversationSessionSignal {
        const NAME: &'static str = "conversation.session_signal";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/conversations/session-signal";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = crate::api::ConversationSignal;
        type Res = crate::api::SessionSignaled;
    }

    /// `GET /api/panes/N/conversation` (Arugula #1591): the Claude Code
    /// conversation a terminal pane runs, as an agent block's Markdown, for
    /// the agent panel's Transcript. The query string is the request.
    pub struct PaneConversationOf;

    impl Op for PaneConversationOf {
        const NAME: &'static str = "pane.conversation";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/panes/{id}/conversation";
        const ACCESS: Access = Access::Pane(Role::Viewer);
        type Path = PaneId;
        type Req = PaneConversationQuery;
        type Res = PaneConversation;
    }

    /// `POST /api/panes/N/restart-agent` (Arugula #2164): the Claude Code
    /// a terminal pane runs, stopped gently and started again in the same
    /// pane with `claude --resume` on its conversation, so it loads
    /// Arugula's hooks installed since it started. Only on a click.
    pub struct PaneRestartAgent;

    impl Op for PaneRestartAgent {
        const NAME: &'static str = "pane.restart_agent";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/restart-agent";
        const ACCESS: Access = Access::Owner;
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = Empty;
        type Res = Empty;
    }

    /// `POST /api/conversations/open` (M33): a conversation as an agent
    /// block, stopped, showing its transcript; the block that already has
    /// it, if one does. `then` continues or forks it.
    pub struct ConversationOpen;

    impl Op for ConversationOpen {
        const NAME: &'static str = "conversation.open";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/conversations/open";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = OpenConversationRequest;
        type Res = OpenConversationResponse;
    }

    /// `POST /api/conversations/continue`: a conversation going on in a
    /// terminal pane running the person's own `claude --resume <id>` (or
    /// `codex resume <id>`) in its folder, a new tab named after it; the pane or block that has it
    /// already, if one does. Continue here, in the conversations list.
    pub struct ConversationContinue;

    impl Op for ConversationContinue {
        const NAME: &'static str = "conversation.continue";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/conversations/continue";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = ContinueConversationRequest;
        type Res = ContinueConversationResponse;
    }

    /// `POST /api/conversations/view` (Arugula #2135): Your work folded to
    /// one line or opened, a folder hidden from it or shown again. Kept on
    /// this machine for its owner, so every browser, phone and app that
    /// reaches it sees the same; `conversations.list` answers it too.
    pub struct ConversationsViewSet;

    impl Op for ConversationsViewSet {
        const NAME: &'static str = "conversations.view";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/conversations/view";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = ConversationsViewRequest;
        type Res = ConversationsView;
    }

    /// `GET /api/machines`: the machines panes run on (`arugula machines`).
    pub struct MachinesList;

    impl Op for MachinesList {
        const NAME: &'static str = "machines.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/machines";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::SANDBOX_PROVIDERS);
        type Path = ();
        type Req = Empty;
        type Res = Vec<Machine>;
    }

    /// `POST /api/machines/N/reset`: throw a machine away and start it
    /// again from its image.
    pub struct MachineReset;

    impl Op for MachineReset {
        const NAME: &'static str = "machine.reset";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/machines/{id}/reset";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::SANDBOX_PROVIDERS);
        type Path = u32;
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/push/key` (M29): the daemon's public VAPID key, for a
    /// browser to subscribe with. Anyone here may: it is not a credential.
    pub struct PushKeyGet;

    impl Op for PushKeyGet {
        const NAME: &'static str = "push.key";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/push/key";
        const ACCESS: Access = Access::Anyone;
        type Path = ();
        type Req = Empty;
        type Res = PushKey;
    }

    /// `POST /api/push/subscribe` (M29): a browser's subscription. Anyone
    /// with access here may; it is theirs, never someone else's (the
    /// handler checks).
    pub struct PushSubscribe;

    impl Op for PushSubscribe {
        const NAME: &'static str = "push.subscribe";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/push/subscribe";
        const ACCESS: Access = Access::Handler;
        type Path = ();
        type Req = Subscription;
        type Res = PushSubscriptions;
    }

    /// `POST /api/push/test`: send the caller a test notification.
    pub struct PushTest;

    impl Op for PushTest {
        const NAME: &'static str = "push.test";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/push/test";
        const ACCESS: Access = Access::Handler;
        type Path = ();
        type Req = Empty;
        type Res = PushSubscriptions;
    }

    /// `GET /api/notify` (M29): what "needs you" notifications the caller
    /// gets here. The handler answers each person for themselves.
    pub struct NotifyGet;

    impl Op for NotifyGet {
        const NAME: &'static str = "notify.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/notify";
        const ACCESS: Access = Access::Handler;
        type Path = ();
        type Req = Empty;
        type Res = NotifyPref;
    }

    /// `POST /api/notify` (M29): opt in or out of a session's agents, or all
    /// of them.
    pub struct NotifySet;

    impl Op for NotifySet {
        const NAME: &'static str = "notify.set";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/notify";
        const ACCESS: Access = Access::Handler;
        type Path = ();
        type Req = NotifyRequest;
        type Res = NotifyPref;
    }
    // #578 part a: fs, hosts, setup.

    /// `GET /api/fs/list` (M7): a directory's entries, on this host or the one a
    /// pane or machine names (`arugula fs ls`). The query string is the request.
    pub struct FsListGet;

    impl Op for FsListGet {
        const NAME: &'static str = "fs.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/fs/list";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = crate::fs::FsQuery;
        type Res = crate::fs::FsList;
    }

    /// `GET /api/fs/stat` (M7): one file or directory (`arugula fs stat`).
    pub struct FsStatGet;

    impl Op for FsStatGet {
        const NAME: &'static str = "fs.stat";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/fs/stat";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = crate::fs::FsQuery;
        type Res = crate::fs::FsEntry;
    }

    /// `GET /api/fs/recent` (M7): directories used lately on a host, newest
    /// first (`arugula fs recent`).
    pub struct FsRecentGet;

    impl Op for FsRecentGet {
        const NAME: &'static str = "fs.recent";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/fs/recent";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = crate::fs::FsQuery;
        type Res = Vec<String>;
    }

    /// `POST /api/panes/N/cd` (M7): `cd` typed into a shell waiting at its
    /// prompt (`arugula cd`). An editor's on the pane; it types, so it's
    /// `DRIVES` (#959).
    pub struct PaneCd;

    impl Op for PaneCd {
        const NAME: &'static str = "pane.cd";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/panes/{id}/cd";
        const ACCESS: Access = Access::Pane(Role::Editor);
        const DRIVES: bool = true;
        type Path = PaneId;
        type Req = crate::fs::CdRequest;
        type Res = Empty;
    }

    /// `GET /api/host`: who this daemon is. Anyone who reached it may ask
    /// its name, version and features; the owner also hears where it's
    /// reached and how it stands with control (#325).
    pub struct HostGet;

    impl Op for HostGet {
        const NAME: &'static str = "host.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/host";
        const ACCESS: Access = Access::Anyone;
        type Path = ();
        type Req = Empty;
        type Res = crate::hosts::HostAnswer;
    }

    /// `GET /api/hosts`: the daemons a client can switch between (`arugula hosts`).
    pub struct HostsList;

    impl Op for HostsList {
        const NAME: &'static str = "hosts.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/hosts";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = crate::hosts::HostList;
    }

    /// `POST /api/hosts`: add a host, replacing one with the same name
    /// (`arugula hosts add`).
    pub struct HostAdd;

    impl Op for HostAdd {
        const NAME: &'static str = "host.add";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/hosts";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = crate::hosts::AddHost;
        type Res = crate::hosts::Host;
    }

    /// `DELETE /api/hosts/NAME`: drop a host and its tunnel (`arugula hosts rm`).
    pub struct HostRemove;

    impl Op for HostRemove {
        const NAME: &'static str = "host.remove";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/hosts/{name}";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/setup`: how far along each part of Getting started is;
    /// `?part=control` or `?part=agents` for one part. A JSON object whose keys
    /// depend on the part.
    pub struct SetupGet;

    impl Op for SetupGet {
        const NAME: &'static str = "setup.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/setup";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = crate::setup::SetupQuery;
        type Res = serde_json::Value;
    }

    /// `POST /api/setup/tailscale`: `tailscale serve` in front of this daemon.
    pub struct SetupTailscale;

    impl Op for SetupTailscale {
        const NAME: &'static str = "setup.tailscale";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/setup/tailscale";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = crate::setup::Outcome;
    }

    /// `POST /api/setup/control`: ask Arugula control to add this machine; the
    /// answer is the code and where to approve it. The body may be left off.
    pub struct SetupControl;

    impl Op for SetupControl {
        const NAME: &'static str = "setup.control";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/setup/control";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = crate::setup::ControlJoinRequest;
        type Res = serde_json::Value;
    }

    /// `POST /api/setup/claude`: add Arugula's MCP server to Claude Code.
    pub struct SetupClaude;

    impl Op for SetupClaude {
        const NAME: &'static str = "setup.claude";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/setup/claude";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = crate::setup::Outcome;
    }

    /// `POST /api/setup/hooks`: Arugula's hooks added to Claude Code's
    /// settings (`arugula hooks install`) and nothing else: the hooks offer
    /// on a terminal waiting at a permission prompt.
    pub struct SetupHooks;

    impl Op for SetupHooks {
        const NAME: &'static str = "setup.hooks";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/setup/hooks";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = crate::setup::Outcome;
    }

    /// `POST /api/setup/agents/KIND` (#335): an agent's adapter installed or
    /// brought up to the pin, and for Claude Code the MCP server added
    /// (`arugula setup`).
    pub struct SetupAgent;

    impl Op for SetupAgent {
        const NAME: &'static str = "setup.agent";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/setup/agents/{kind}";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = Empty;
        type Res = crate::setup::Outcome;
    }

    // #578 part b: access and credentials. Every one is the owner's (the
    // default of `authz`'s policy, which had no arm for any of them).

    /// `GET /api/shares`: the read-only share links made here, without their
    /// tokens. A credential: a link is access.
    pub struct SharesList;

    impl Op for SharesList {
        const NAME: &'static str = "shares.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/shares";
        const ACCESS: Access = Access::Owner;
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = Empty;
        type Res = Vec<Share>;
    }

    /// `POST /api/shares`: a read-only link to one terminal pane (`arugula
    /// share`).
    pub struct ShareMint;

    impl Op for ShareMint {
        const NAME: &'static str = "share.mint";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/shares";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = ShareRequest;
        type Res = Share;
    }

    /// `DELETE /api/shares/N`: end a share link now (`arugula shares revoke`).
    pub struct ShareRevoke;

    impl Op for ShareRevoke {
        const NAME: &'static str = "share.revoke";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/shares/{id}";
        const ACCESS: Access = Access::Owner;
        type Path = u32;
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/guests` (M65): the ssh invites made here. A credential. A
    /// build without Labs answers 501 to every method. Listing and revoking
    /// work whatever Guest SSH access says (a sharing setting,
    /// `crate::sharing`, native #205; it was the `guest-ssh` flag); off,
    /// there are none, since turning it off ends them (native #270).
    pub struct GuestsList;

    impl Op for GuestsList {
        const NAME: &'static str = "guests.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/guests";
        const ACCESS: Access = Access::Owner;
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = Empty;
        type Res = Vec<GuestInvite>;
    }

    /// `POST /api/guests`: an ssh invite to one terminal pane (`arugula share
    /// --guest`). Refused where Guest SSH access is off.
    pub struct GuestMint;

    impl Op for GuestMint {
        const NAME: &'static str = "guest.mint";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/guests";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = GuestInviteRequest;
        type Res = GuestInvite;
    }

    /// `DELETE /api/guests/N`: end an ssh invite (`arugula guests revoke`).
    pub struct GuestRevoke;

    impl Op for GuestRevoke {
        const NAME: &'static str = "guest.revoke";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/guests/{id}";
        const ACCESS: Access = Access::Owner;
        type Path = u32;
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/acl`: who may do what in each session, the audit log and the
    /// devices that called (`arugula access`).
    pub struct AclGet;

    impl Op for AclGet {
        const NAME: &'static str = "acl.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/acl";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = serde_json::Value;
    }

    /// `POST /api/acl`: give someone a role on a session, or take it away.
    pub struct AclSet;

    impl Op for AclSet {
        const NAME: &'static str = "acl.set";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/acl";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = AclSetRequest;
        type Res = serde_json::Value;
    }

    /// `GET /api/access` (Arugula #681): who can reach this machine and as
    /// what, from what it holds (`arugula access`, the shell's *Access…*).
    /// The owner's, and read-only: nothing an owner can't read from
    /// `/api/acl`, `/api/shares`, `/api/guests` and the roster.
    pub struct AccessGet;

    impl Op for AccessGet {
        const NAME: &'static str = "access.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/access";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = AccessView;
    }

    /// `POST /api/links` (M19): a read-only link to one session, for a
    /// browser that holds the key.
    pub struct LinkMint;

    impl Op for LinkMint {
        const NAME: &'static str = "link.mint";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/links";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = LinkRequest;
        type Res = serde_json::Value;
    }

    /// `GET /api/links`: the read-only links to sessions that still work
    /// (`arugula links`), or one session's with `?session=N`. No keys, so
    /// not a credential: it says no more than `GET /api/acl` does.
    pub struct LinksList;

    impl Op for LinksList {
        const NAME: &'static str = "links.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/links";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = LinksQuery;
        type Res = Vec<SessionLink>;
    }

    /// `DELETE /api/links/ID`: end a read-only link now (`arugula links
    /// revoke`). Its viewers are cut off at once, and control stops letting
    /// them through once no other link is live.
    pub struct LinkRevoke;

    impl Op for LinkRevoke {
        const NAME: &'static str = "link.revoke";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/links/{id}";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = Empty;
        type Res = Empty;
    }

    /// `POST /api/invite` (#233): share a session with someone and tell them
    /// (`arugula invite`). An agent asks the user instead (the handler
    /// refuses it).
    pub struct InviteSend;

    impl Op for InviteSend {
        const NAME: &'static str = "invite.send";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/invite";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = InviteRequest;
        type Res = Invited;
    }

    /// `GET /api/team-pins` (#233): the teams pinned here.
    pub struct TeamPinsGet;

    impl Op for TeamPinsGet {
        const NAME: &'static str = "team_pins.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/team-pins";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = TeamPins;
    }

    /// `POST /api/team-pins`: the teams the owner's browser pinned, and those
    /// it left.
    pub struct TeamPinsSet;

    impl Op for TeamPinsSet {
        const NAME: &'static str = "team_pins.set";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/team-pins";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = TeamPinsRequest;
        type Res = TeamPins;
    }

    /// `GET /api/mcp/tokens` (M16): the client tokens made here, without the
    /// tokens. A credential.
    pub struct McpTokensList;

    impl Op for McpTokensList {
        const NAME: &'static str = "mcp_tokens.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/mcp/tokens";
        const ACCESS: Access = Access::Owner;
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = Empty;
        type Res = Vec<TokenInfo>;
    }

    /// `POST /api/mcp/tokens`: a token for an MCP client (`arugula mcp
    /// token`); a token of the same name is replaced.
    pub struct McpTokenMint;

    impl Op for McpTokenMint {
        const NAME: &'static str = "mcp_token.mint";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/mcp/tokens";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = McpTokenRequest;
        type Res = TokenInfo;
    }

    /// `DELETE /api/mcp/tokens/NAME`: cut a client token off.
    pub struct McpTokenRevoke;

    impl Op for McpTokenRevoke {
        const NAME: &'static str = "mcp_token.revoke";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/mcp/tokens/{name}";
        const ACCESS: Access = Access::Owner;
        type Path = String;
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/signin-link`: the link that signs a browser in here
    /// (`arugula web`). A credential, and served over the Unix socket only:
    /// `authz` never sees a socket request, so its `ACCESS` is what the
    /// socket's owner is.
    pub struct SigninLinkGet;

    impl Op for SigninLinkGet {
        const NAME: &'static str = "signin_link.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/signin-link";
        const ACCESS: Access = Access::Owner;
        const CREDENTIAL: bool = true;
        type Path = ();
        type Req = Empty;
        type Res = SigninLink;
    }

    // #578 part c: the home daemon's sandboxes, and studio.

    /// `GET /api/sandboxes`: the provider's sandboxes (`arugula sandboxes`).
    /// Labs; home daemons only.
    pub struct SandboxesList;

    impl Op for SandboxesList {
        const NAME: &'static str = "sandboxes.list";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/sandboxes";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::SANDBOX_PROVIDERS);
        type Path = ();
        type Req = Empty;
        type Res = SandboxList;
    }

    /// `GET /api/studio` (M35): which studio, and whether there's a token.
    /// Labs. A way into a studio box is the owner's.
    pub struct StudioGet;

    impl Op for StudioGet {
        const NAME: &'static str = "studio.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/studio";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::STUDIO);
        type Path = ();
        type Req = Empty;
        type Res = StudioStatus;
    }

    /// `POST /api/studio`: keep a studio token (`arugula studio login`).
    pub struct StudioLogin;

    impl Op for StudioLogin {
        const NAME: &'static str = "studio.login";
        const METHOD: Method = Method::Post;
        const PATH: &'static str = "/api/studio";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::STUDIO);
        type Path = ();
        type Req = StudioLoginRequest;
        type Res = StudioLoggedIn;
    }

    /// `DELETE /api/studio`: forget the token and every follower link.
    pub struct StudioLogout;

    impl Op for StudioLogout {
        const NAME: &'static str = "studio.logout";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/studio";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::STUDIO);
        type Path = ();
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/studio/apps`: the person's apps, with the blocks that show them.
    pub struct StudioAppsList;

    impl Op for StudioAppsList {
        const NAME: &'static str = "studio.apps";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/studio/apps";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::STUDIO);
        type Path = ();
        type Req = Empty;
        type Res = StudioApps;
    }

    /// `PUT /api/studio/followers/APP`: keep an app's hud follower link.
    pub struct StudioFollow;

    impl Op for StudioFollow {
        const NAME: &'static str = "studio.follow";
        const METHOD: Method = Method::Put;
        const PATH: &'static str = "/api/studio/followers/{app}";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::STUDIO);
        type Path = String;
        type Req = FollowerLinkRequest;
        type Res = Empty;
    }

    /// `DELETE /api/studio/followers/APP`: drop it.
    pub struct StudioUnfollow;

    impl Op for StudioUnfollow {
        const NAME: &'static str = "studio.unfollow";
        const METHOD: Method = Method::Delete;
        const PATH: &'static str = "/api/studio/followers/{app}";
        const ACCESS: Access = Access::Owner;
        const FLAG: Option<&'static str> = Some(crate::flags::STUDIO);
        type Path = String;
        type Req = Empty;
        type Res = Empty;
    }

    /// `GET /api/hosted/setup` (M183): a hosted machine's setup, and where
    /// each of its repos stands (what a rebuild would lose). `arugula cloud
    /// rebuild` asks it first.
    pub struct HostedSetupGet;

    impl Op for HostedSetupGet {
        const NAME: &'static str = "hosted_setup.get";
        const METHOD: Method = Method::Get;
        const PATH: &'static str = "/api/hosted/setup";
        const ACCESS: Access = Access::Owner;
        type Path = ();
        type Req = Empty;
        type Res = crate::api::HostedSetup;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_fill_their_pane() {
        assert_eq!(ops::ClosePane::path(&7), "/api/panes/7/close");
        assert_eq!(ops::ListPanes::path(&()), "/api/panes");
        assert_eq!(ops::FlagSet::path(&"labs".to_owned()), "/api/flags/labs");
        assert_eq!(ops::RuleForget::path(&3), "/api/rules/3");
        assert_eq!(ops::PaneWait::path(&7), "/api/panes/7/wait");
        for (path, got) in [
            ("send", ops::PaneSend::path(&7)),
            ("keys", ops::PaneKeys::path(&7)),
            ("mouse", ops::PaneMouse::path(&7)),
            ("attention", ops::PaneAttention::path(&7)),
            ("mentions", ops::PaneMentions::path(&7)),
            ("session-signal", ops::PaneSessionSignal::path(&7)),
            ("followup", ops::PaneFollowUp::path(&7)),
            ("prompt", ops::PanePrompt::path(&7)),
            ("ask", ops::PaneAsk::path(&7)),
            ("ask/withdraw", ops::PaneAskWithdraw::path(&7)),
            ("permit", ops::PanePermit::path(&7)),
            ("inbox", ops::PaneInbox::path(&7)),
            ("process", ops::PaneProcess::path(&7)),
            ("ports", ops::PanePorts::path(&7)),
            ("detection", ops::PaneDetection::path(&7)),
            ("diff", ops::PaneDiffOf::path(&7)),
            ("conversation", ops::PaneConversationOf::path(&7)),
            ("restart-agent", ops::PaneRestartAgent::path(&7)),
            ("drivers", ops::PaneDrivers::path(&7)),
            ("nvim", ops::PaneNvimOpen::path(&7)),
            ("nvim-block", ops::NvimBlockOpen::path(&7)),
        ] {
            assert_eq!(got, format!("/api/panes/7/{path}"));
        }
        assert_eq!(ops::MachineReset::path(&4), "/api/machines/4/reset");
        assert_eq!(ops::AdapterInstall::path(&"claude".to_owned()), "/api/agents/adapters/claude/install");
        assert_eq!(1u32.fill("/api/sessions/{id}/secrets"), "/api/sessions/1/secrets");
        assert!(crate::api::Empty::without_body().is_some());
    }
}
