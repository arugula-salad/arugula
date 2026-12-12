//! The web client's copy of these types, `web/src/shared/proto.gen.ts`, made
//! from the Rust (ts-rs, the `ts` feature). [`current`] fails when the
//! committed file differs from what the types say now; `just proto-ts`
//! writes it again.

use std::{any::TypeId, collections::HashSet, path::PathBuf};

use ts_rs::{Config, TS, TypeVisitor};

use crate::{
    ClientMsg, ServerMsg,
    api::{
        ActRequest, ActResponse, ContinueConversationRequest, ContinueConversationResponse, ConversationsView,
        ConversationsViewRequest, GuestInvite, GuestInviteRequest, InviteRequest, Invited, NotifyPref, NotifyRequest,
        OpenConversationRequest, OpenConversationResponse, OpenRequest, OpenResponse, RunRequest, RunResponse,
        SessionLink, Share, ShareRequest, TeamPins, TeamPinsRequest,
    },
    flags::{FlagInfo, FlagSetRequest},
    forge::ForgeState,
    hosts::{ControlState, HostFeatures, HostInfo},
};

/// Rust's aliases, which ts-rs sees through: the web client names them.
const ALIASES: &[&str] = &["PaneId", "TabId", "SessionId", "NodeId", "ClientId", "MachineId"];

/// Every type reachable from the roots, declared once, by name.
struct Collect<'a> {
    cfg: &'a Config,
    seen: HashSet<TypeId>,
    decls: Vec<(String, String)>,
}

impl TypeVisitor for Collect<'_> {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        // Only types with a declaration of their own: derived ones.
        if T::output_path().is_none() || !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        let mut decl = T::docs().unwrap_or_default();
        decl.push_str("export ");
        decl.push_str(&T::decl(self.cfg));
        self.decls.push((T::ident(self.cfg), decl));
        T::visit_dependencies(self);
    }
}

fn generate() -> String {
    // Offsets and times stay far below 2^53, so a number is exact.
    let cfg = Config::new().with_large_int("number");
    let mut c = Collect { cfg: &cfg, seen: HashSet::new(), decls: Vec::new() };
    c.visit::<ServerMsg>();
    c.visit::<ClientMsg>();
    c.visit::<ActRequest>();
    c.visit::<ActResponse>();
    c.visit::<TeamPinsRequest>();
    c.visit::<TeamPins>();
    c.visit::<HostFeatures>();
    c.visit::<FlagInfo>();
    c.visit::<crate::api::DocLinkUrl>();
    c.visit::<crate::api::DocRow>();
    c.visit::<crate::api::AgentCan>();
    c.visit::<crate::api::AccessView>();
    c.visit::<crate::api::DocOpenRequest>();
    c.visit::<crate::api::DocOpened>();
    c.visit::<crate::api::DocShareRequest>();
    c.visit::<crate::api::DocMoveRequest>();
    c.visit::<crate::api::DocMoved>();
    c.visit::<crate::api::DocTeams>();
    c.visit::<crate::api::DocPreview>();
    c.visit::<crate::api::DocContent>();
    c.visit::<crate::api::DocAsset>();
    c.visit::<crate::api::Ports>();
    c.visit::<crate::api::PaneConversation>();
    c.visit::<crate::api::NvimOpenRequest>();
    c.visit::<crate::api::NvimOpened>();
    c.visit::<crate::api::NvimPluginInstalled>();
    c.visit::<crate::api::NvimPluginCopies>();
    c.visit::<crate::api::NvimPluginRemoved>();
    c.visit::<crate::api::NvimHelpRequest>();
    c.visit::<crate::api::NvimBlockRequest>();
    c.visit::<crate::api::NvimBlockOpened>();
    c.visit::<crate::api::NvimTheme>();
    c.visit::<crate::api::NvimThemed>();
    c.visit::<FlagSetRequest>();
    c.visit::<crate::api::AcpAgent>();
    c.visit::<crate::api::AcpAgents>();
    c.visit::<crate::flags::Source>();
    c.visit::<crate::telemetry::TelemetryInfo>();
    c.visit::<crate::telemetry::TelemetrySetRequest>();
    c.visit::<crate::telemetry::TelemetryNoteRequest>();
    // Feedback (Arugula #1213): through the daemon, and to control from its
    // page when an account is signed in.
    c.visit::<crate::feedback::FeedbackSendRequest>();
    c.visit::<crate::feedback::FeedbackSent>();
    // A call's summary run again by hand (Arugula #2173).
    c.visit::<crate::calls::CallSummariseRequest>();
    c.visit::<crate::calls::CallSummarised>();
    {
        use arugula_control_wire::feedback::*;
        c.visit::<FeedbackSubmit>();
        c.visit::<FeedbackAck>();
        c.visit::<FeedbackRefused>();
    }
    c.visit::<crate::sharing::Sharing>();
    c.visit::<crate::sharing::SharingSetRequest>();
    c.visit::<crate::sharing::RemoteSessions>();
    c.visit::<crate::sharing::RemoteSession>();
    c.visit::<ControlState>();
    c.visit::<HostInfo>();
    c.visit::<InviteRequest>();
    c.visit::<Invited>();
    c.visit::<RunRequest>();
    c.visit::<RunResponse>();
    c.visit::<OpenRequest>();
    c.visit::<OpenResponse>();
    c.visit::<OpenConversationRequest>();
    c.visit::<OpenConversationResponse>();
    c.visit::<ContinueConversationRequest>();
    c.visit::<ContinueConversationResponse>();
    c.visit::<ConversationsViewRequest>();
    c.visit::<ConversationsView>();
    c.visit::<NotifyRequest>();
    c.visit::<NotifyPref>();
    c.visit::<ShareRequest>();
    c.visit::<Share>();
    c.visit::<SessionLink>();
    c.visit::<GuestInviteRequest>();
    c.visit::<GuestInvite>();
    c.visit::<ForgeState>();
    c.visit::<crate::forge::PrFiles>();
    c.visit::<crate::forge::ReviewThreads>();
    // Typed blocks (Arugula #1798): each one's config, state and calls.
    c.visit::<crate::block_wire::Broken>();
    macro_rules! wire_types {
        ($w:ty) => {
            c.visit::<<$w as crate::block_wire::KindWire>::Config>();
            c.visit::<<$w as crate::block_wire::KindWire>::State>();
            c.visit::<<$w as crate::block_wire::KindWire>::Call>();
        };
    }
    crate::every_typed_block!(wire_types);
    c.visit::<crate::workspace::Record>();
    c.visit::<crate::workspace::MemberWhy>();
    c.visit::<crate::workspace::Lease>();
    // Chat held by control (M122): what control's page says to control.
    {
        use arugula_control_wire::chat::*;
        c.visit::<ChatRooms>();
        c.visit::<ChatRoomDetail>();
        // A room's call (Arugula #1921): ChatRoomCall comes with ChatRoom.
        c.visit::<ChatCallTicket>();
        // The characters the call bar may add (Arugula #2002).
        c.visit::<CallCharacters>();
        c.visit::<CallCharacterAdd>();
        // The staff room's call with its chief of staff on (Arugula #2180).
        c.visit::<ChatStaffCall>();
        c.visit::<ChatThreadAgents>();
        // What a PR or a thread shows of agents' watches on it (Arugula #1036).
        c.visit::<arugula_control_wire::watch::WatchesOn>();
        c.visit::<ChatPostTarget>();
        c.visit::<ChatMessages>();
        c.visit::<ChatNewChannel>();
        c.visit::<ChatNewDm>();
        c.visit::<ChatChannel>();
        c.visit::<ChatChannels>();
        c.visit::<ChatAddMembers>();
        c.visit::<ChatOpenTarget>();
        c.visit::<ChatRoomChange>();
        c.visit::<ChatPost>();
        c.visit::<ChatPosted>();
        c.visit::<ChatEdit>();
        c.visit::<ChatReact>();
        c.visit::<ChatPins>();
        c.visit::<ChatTopicSet>();
        c.visit::<ChatRead>();
        c.visit::<ChatThreadRead>();
        c.visit::<ChatFollow>();
        c.visit::<ChatThreads>();
        c.visit::<ChatThreadItem>();
        c.visit::<ChatMute>();
        c.visit::<ChatLevel>();
        c.visit::<NotifyPrefs>();
        c.visit::<NotifySet>();
        c.visit::<ChatFound>();
        c.visit::<ChatOpen>();
        c.visit::<ChatLive>();
        c.visit::<ChatKeywords>();
        c.visit::<ChatTeamSettings>();
        c.visit::<ChatBeat>();
        c.visit::<ChatPresence>();
        c.visit::<ChatSaved>();
        c.visit::<ChatUnread>();
        c.visit::<ChatSave>();
        c.visit::<ChatSavedDone>();
        c.visit::<ChatTyping>();
    }
    // A guided session on a room's call (Arugula #2240).
    {
        use arugula_control_wire::guided::*;
        c.visit::<GuidedSession>();
        c.visit::<GuidedQuery>();
        c.visit::<GuidedStart>();
        c.visit::<GuidedMove>();
        c.visit::<GuidedMoved>();
        // Its recording's machine, and its clips (Arugula #2244).
        c.visit::<GuidedRecorders>();
        c.visit::<GuidedRecordStart>();
    }
    // A project's member characters (Arugula #1908).
    c.visit::<arugula_control_wire::sessions::ProjectCharacters>();
    c.visit::<arugula_control_wire::sessions::CharacterVoice>();
    // The platform page's projects (M150).
    c.visit::<arugula_control_wire::projects::Projects>();
    {
        use arugula_control_wire::chat_sidebar::*;
        c.visit::<ChatSidebar>();
        c.visit::<ChatSection>();
        c.visit::<ChatSort>();
    }
    // The sessions a person pinned (Arugula iss_c0fd27ac196647fa7c857dc3659a0098).
    c.visit::<arugula_control_wire::session_pins::SessionPins>();
    // The event log as a person reads it, and where their Overview last looked (Arugula #1277).
    c.visit::<arugula_control_wire::events::EventsPage>();
    c.visit::<arugula_control_wire::overview_seen::OverviewSeen>();
    c.visit::<arugula_control_wire::overview_seen::OverviewSeenPut>();
    // A person's layout of a place, and its changes (Arugula #1496).
    c.visit::<arugula_control_wire::layout::PlaceLayout>();
    c.visit::<arugula_control_wire::layout::LayoutChange>();
    c.visit::<arugula_control_wire::layout::LayoutChanged>();
    // Their layout prefs (Arugula #1531).
    c.visit::<arugula_control_wire::layout::LayoutPrefs>();
    // The platform page's projects (M150).
    c.visit::<arugula_control_wire::projects::Projects>();
    // Making a project, and renaming, archiving and moving one (Arugula #892).
    c.visit::<arugula_control_wire::projects::ProjectCreate>();
    c.visit::<arugula_control_wire::projects::ProjectPatch>();
    // A project's linked repos (M163).
    c.visit::<arugula_control_wire::projects::LinkedRepos>();
    c.visit::<arugula_control_wire::projects::LinkRepo>();
    // A project's connected Plane projects (Arugula #356).
    c.visit::<arugula_control_wire::projects::TrackerConnections>();
    c.visit::<arugula_control_wire::projects::ConnectTracker>();
    c.visit::<arugula_control_wire::projects::TrackerSettings>();
    c.visit::<arugula_control_wire::projects::TrackerWrite>();
    c.visit::<arugula_control_wire::projects::TrackerWriteDone>();
    c.visit::<arugula_control_wire::projects::TrackerPendingWrites>();
    c.visit::<arugula_control_wire::projects::TrackerHistory>();
    c.visit::<arugula_control_wire::projects::TrackerEvent>();
    c.visit::<arugula_control_wire::projects::TrackerPendingWrite>();
    // CI alerts as native issues (native #774).
    c.visit::<arugula_control_wire::projects::CiAlerts>();
    c.visit::<arugula_control_wire::projects::CiAlertsSettings>();
    c.visit::<arugula_control_wire::projects::CiAlertsKey>();
    // Content mirroring, and bodies on read (M166).
    c.visit::<arugula_control_wire::projects::RepoSettings>();
    c.visit::<arugula_control_wire::projects::ForgeContent>();
    // Drafts on linked repos (M170).
    c.visit::<arugula_control_wire::projects::ForgeDrafts>();
    // The inbox (M171).
    c.visit::<arugula_control_wire::projects::Inbox>();
    c.visit::<arugula_control_wire::projects::InboxMark>();
    c.visit::<arugula_control_wire::projects::InboxMarked>();
    // Sending one as the person (M168).
    c.visit::<arugula_control_wire::projects::SendDraft>();
    c.visit::<arugula_control_wire::projects::DraftSent>();
    // A project's runs on the platform page (M215).
    {
        use arugula_control_wire::runs::*;
        c.visit::<RunList>();
        c.visit::<RunView>();
        c.visit::<RunLogPage>();
    }
    // An agent session's card (M257).
    {
        use arugula_control_wire::sessions::*;
        c.visit::<SessionView>();
        c.visit::<SessionAct>();
        c.visit::<SessionPr>();
        c.visit::<SessionPrEdit>();
        c.visit::<SessionPrSend>();
        c.visit::<SessionPrSent>();
        // Try 3 (M264).
        c.visit::<SessionTryAsk>();
        c.visit::<SessionPick>();
        // Its project's numbers, and Agent on this (M265).
        c.visit::<SessionStats>();
        c.visit::<IssueAgent>();
        // Move to…, and asks as forms (Arugula #214).
        c.visit::<SessionMove>();
        c.visit::<ChatAsk>();
        c.visit::<ChatAskAnswer>();
        c.visit::<ChatAsks>();
        // Which model its agents use (Arugula #215).
        c.visit::<SessionSettings>();
        // A wave of them (Fleet 5).
        c.visit::<SessionWave>();
        c.visit::<SessionWaveQuery>();
    }
    // Native issues (M195).
    {
        use arugula_control_wire::issues::*;
        c.visit::<IssueList>();
        c.visit::<IssueQuery>();
        c.visit::<NewIssue>();
        c.visit::<IssuePatch>();
        c.visit::<IssuePatched>();
        c.visit::<IssueEvents>();
        c.visit::<IssueHome>();
        c.visit::<IssueHomeChange>();
        c.visit::<IssueExportQuery>();
        c.visit::<IssueExport>();
    }
    // A project's boards (boards).
    {
        use arugula_control_wire::boards::*;
        c.visit::<BoardList>();
        c.visit::<NewBoard>();
        c.visit::<BoardView>();
        c.visit::<BoardRunAsked>();
        c.visit::<PutEntry>();
        c.visit::<MoveEntry>();
        c.visit::<StaleOrder>();
        c.visit::<SetLane>();
        c.visit::<WorkQuery>();
        c.visit::<WorkItems>();
        c.visit::<AddMany>();
        c.visit::<AddedMany>();
        c.visit::<BoardSettings>();
        c.visit::<DocBoards>();
    }
    // A project's Docs (aru-118).
    {
        use arugula_control_wire::project_docs::*;
        c.visit::<DocList>();
        c.visit::<TrashList>();
        c.visit::<DocView>();
        c.visit::<NewDoc>();
        c.visit::<DocWrite>();
        c.visit::<DocMove>();
    }
    c.decls.sort();
    let mut out = String::from(
        "// Generated from crates/proto by `just proto-ts`: don't edit. Change the\n\
         // Rust types and run it again; CI checks this file is current.\n\n",
    );
    for a in ALIASES {
        out.push_str(&format!("export type {a} = number;\n"));
    }
    for (_, decl) in &c.decls {
        out.push('\n');
        out.push_str(decl);
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&ops_table());
    out.push_str(&flags_table());
    out.push_str(&kinds_table());
    out.push_str(&characters_table());
    out.push_str(&wire_table(&cfg));
    out
}

/// Each operation's method and path, by name, as a constant the web client
/// builds its requests from (`opPath` in `web/src/api.ts`).
fn ops_table() -> String {
    use crate::op::Op;
    let mut rows: Vec<(&str, &str, &str)> = Vec::new();
    macro_rules! row {
        ($o:ty) => {
            rows.push((<$o as Op>::NAME, <$o as Op>::METHOD.as_str(), <$o as Op>::PATH));
        };
    }
    crate::every_op!(row);
    rows.sort();
    let mut out =
        String::from("/** Each operation's method and path (`arugula_proto::op`), by name. */\nexport const OPS = {\n");
    for (name, method, path) in rows {
        out.push_str(&format!("  \"{name}\": {{ method: \"{method}\", path: \"{path}\" }},\n"));
    }
    out.push_str("} as const;\n\nexport type OpName = keyof typeof OPS;\n");
    out
}

/// The Labs flags (`arugula_proto::flags::FLAGS`), for control's page,
/// which sets them for an account or a team without a daemon to ask
/// (#347).
fn flags_table() -> String {
    let mut out =
        String::from("\n/** The Labs flags (`arugula_proto::flags::FLAGS`), in order. */\nexport const FLAGS = [\n");
    for f in crate::flags::FLAGS {
        let s = |v: &str| serde_json::to_string(v).expect("a string serializes");
        out.push_str(&format!(
            "  {{ name: {}, title: {}, about: {}, default: {}, local_only: {} }},\n",
            s(f.name),
            s(f.title),
            s(f.about),
            f.default,
            f.local_only
        ));
    }
    out.push_str("] as const;\n");
    out.push_str(
        "\n/** Renamed Labs flags (`arugula_proto::flags::ALIASES`, aru-117): the old\n * name, then the new. A daemon from before the rename reports the old. */\nexport const FLAG_ALIASES = [\n",
    );
    for (old, new) in crate::flags::ALIASES {
        out.push_str(&format!("  [{old:?}, {new:?}],\n"));
    }
    out.push_str("] as const;\n");
    out
}

/// What each block type is (`arugula_proto::block_kind::KINDS`, #1794),
/// by its wire name: the pane header's word and glyph, the fleet's work
/// kind, Reset's views, the Labs blocks and a place's panes read it.
/// `satisfies` makes a type without a row fail the web's typecheck; a
/// `place` that isn't a `PaneKind` fails here.
fn kinds_table() -> String {
    let s = |v: &str| serde_json::to_string(v).expect("a string serializes");
    let mut out = String::from(
        "\n/** What each block type is (`arugula_proto::block_kind::KINDS`): its word, its glyph,\n * how the fleet groups it, its Labs flag, and the pane a place shows it in. */\nexport const KINDS = {\n",
    );
    for k in crate::block_kind::KINDS {
        out.push_str(&format!(
            "  {}: {{ word: {}, glyph: {}, work: {}, view: {}, closes_with_agent: {}, only_shown: {}, flag: {}, place: {} }},\n",
            wire(&k.kind),
            s(k.word),
            s(k.glyph),
            wire(&k.work),
            k.view,
            k.closes_with_agent,
            k.only_shown,
            k.flag.map_or("null".into(), s),
            k.place.map_or("null".into(), |p| {
                let kind: arugula_control_wire::layout::PaneKind =
                    serde_json::from_value(serde_json::json!(p)).expect("a pane kind reads");
                assert_ne!(kind, arugula_control_wire::layout::PaneKind::Other, "{:?}'s place {p} isn't a PaneKind", k.kind);
                s(p)
            }),
        ));
    }
    out.push_str(
        "} as const satisfies Record<BlockType, { word: string; glyph: string; work: WorkKind; view: boolean; closes_with_agent: boolean; only_shown: boolean; flag: string | null; place: LayoutPaneKind | null }>;\n",
    );
    out
}

/// What each character template is (`arugula_proto::characters`, #1902),
/// by its word: its title, its handle and what it does, who may own one,
/// whether it speaks for its owner, the daemon features it needs and its
/// voice; then the voices an owner picks from (#2008). Its recipe stays the
/// daemon's.
fn characters_table() -> String {
    let s = |v: &str| serde_json::to_string(v).expect("a string serializes");
    let list = |v: &[String]| format!("[{}]", v.iter().map(|f| s(f)).collect::<Vec<_>>().join(", "));
    let mut out = String::from(
        "\n/** What each character template is (`arugula_proto::characters`): its title, its\n * `@handle`, what it does, who may own one, what a machine needs to run it, its voice, and the grants it needs (Arugula #2189). */\nexport const CHARACTERS = {\n",
    );
    for t in crate::characters::templates() {
        let owner: Vec<String> = t.owner.iter().map(|o| wire(o).trim_matches('"').to_owned()).collect();
        out.push_str(&format!(
            "  {}: {{ title: {}, handle: {}, about: {}, owner: {}, speaks_for_owner: {}, features: {}, voice: {}, grants: {{ project: {}, dms: {} }} }},\n",
            s(&t.word),
            s(&t.title),
            s(&t.handle),
            s(&t.about),
            list(&owner),
            t.speaks_for_owner,
            list(&t.features),
            s(&t.voice),
            list(&t.grants.project),
            list(&t.grants.dms),
        ));
    }
    out.push_str(
        "} as const satisfies Record<string, { title: string; handle: string; about: string; owner: readonly (\"person\" | \"team\")[]; speaks_for_owner: boolean; features: readonly string[]; voice: string; grants: { project: readonly string[]; dms: readonly string[] } }>;\n",
    );
    out.push_str("\n/** The voices an owner picks a character's from (`arugula_proto::characters::KOKORO_VOICES`, Arugula #2008): each id, and how it reads. */\nexport const VOICES = [\n");
    for (v, _) in crate::characters::KOKORO_VOICES {
        let id = format!("{}:{v}", crate::characters::KOKORO);
        out.push_str(&format!("  {{ id: {}, label: {} }},\n", s(&id), s(&crate::characters::voice_label(&id))));
    }
    out.push_str("] as const satisfies readonly { id: string; label: string }[];\n");
    out
}

/// Each typed block type's config, state and calls
/// (`arugula_proto::block_wire`, #1798), by its wire name: `registerView`
/// gives a view's `Body` its type's state and calls from it.
fn wire_table(cfg: &Config) -> String {
    use crate::block_wire::KindWire;
    let mut rows = Vec::new();
    macro_rules! row {
        ($w:ty) => {
            rows.push(format!(
                "  {}: {{ config: {}; state: {}; call: {} }};\n",
                wire(&<$w as KindWire>::KIND),
                <<$w as KindWire>::Config as TS>::ident(cfg),
                <<$w as KindWire>::State as TS>::ident(cfg),
                <<$w as KindWire>::Call as TS>::ident(cfg),
            ));
        };
    }
    crate::every_typed_block!(row);
    let mut out = String::from(
        "\n/** Each typed block type's config, state and calls (`arugula_proto::block_wire`), by\n * its wire name. */\nexport type BlockWire = {\n",
    );
    for r in rows {
        out.push_str(&r);
    }
    out.push_str("};\n");
    out
}

/// A value's name on the wire, quoted.
fn wire(v: &impl serde::Serialize) -> String {
    serde_json::to_string(v).expect("a wire name serializes")
}

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/src/shared/proto.gen.ts")
}

#[test]
fn current() {
    let want = generate();
    if std::env::var_os("ARUGULA_WRITE_TS").is_some() {
        std::fs::write(path(), &want).unwrap();
        return;
    }
    let have = std::fs::read_to_string(path()).unwrap_or_default();
    assert!(have == want, "web/src/shared/proto.gen.ts is stale: run `just proto-ts`");
}
