//! The contract's JSON Schema (#219): every type here, as
//! `contract/schema/<file>.json`, checked in so that a change to a wire type
//! is a schema diff in its pull request. One file per module (`lib.json` for
//! the crate's root), each type and what it carries (`arugula-e2e`'s
//! certificates, rosters and grants) under `$defs`, by name. The internal
//! port between the hub and the platform isn't here: its messages and
//! schema are `arugula-control-common`'s (`port`).
//!
//! The schemas are what a reader accepts (schemars' deserialize contract):
//! a field read with `#[serde(default)]` isn't required, and none of them
//! refuses an unknown field. `just contract-schema` writes them; without
//! `write` it checks they're current, as CI does (`.github/actions/lint`).
//!
//! A new type with a serde derive gets
//! `#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]` beside it
//! and a place in [`files`]: `every_wire_type_is_in_the_schema` fails
//! without either.

use std::{collections::BTreeMap, path::PathBuf};

use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value, json};

use crate::*;

/// Where the schema is checked in.
fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contract/schema")
}

/// One schema file: its name, and its types' names and schemas, in the
/// order they're listed.
type Roots = Vec<(String, Value)>;

fn root<T: JsonSchema>(g: &mut SchemaGenerator, out: &mut Roots) {
    out.push((T::schema_name().into_owned(), g.subschema_for::<T>().to_value()));
}

macro_rules! files {
    ($($file:literal => [$($t:ty),* $(,)?],)*) => {
        vec![$(($file, &[$(stringify!($t)),*] as &[&str], (|g: &mut SchemaGenerator, out: &mut Roots| {
            $(root::<$t>(g, out);)*
        }) as fn(&mut SchemaGenerator, &mut Roots)),)*]
    };
}

/// Every schema file, and the types it's made from: each module's public
/// types with a serde derive. A generic one (`forge_ops::Answer<T>`) isn't
/// listed: it has no schema of its own until it's given a type.
#[allow(clippy::type_complexity)]
fn files() -> Vec<(&'static str, &'static [&'static str], fn(&mut SchemaGenerator, &mut Roots))> {
    files! {
        "activity" => [
            activity::Activity, activity::MachineActivity,
        ],
        "boards" => [
            boards::Pointer, boards::Status, boards::EntryKind, boards::ZoneKind, boards::Board, boards::BoardSource, boards::BoardLead, boards::LeadReach, boards::BoardRooms, boards::BoardRunAsked, boards::BoardGrant, boards::GrantMachine, boards::SessionHold, boards::ReleaseSessionHold, boards::ReleaseSessionHolds, boards::SessionHoldsReleased, boards::LeadBoard, boards::LeadCharacter, boards::BoardProgress, boards::EditBoard, boards::CloseBoard, boards::BoardList, boards::BoardReach, boards::BoardReachProject, boards::NewBoard, boards::LiveState, boards::Category, boards::Checks, boards::Live, boards::PlaneHint, boards::BlockWord, boards::Diffstat, boards::BlockState, boards::DiffstatReport, boards::BlockStateReport, boards::NeedsKind, boards::PutBlockState, boards::MachineSessionsReport, boards::MachineSession, boards::MachineSessionPane, boards::PaneAsksReport, boards::PaneAsk, boards::PaneAskKind, boards::SessionCardSet, boards::Lane, boards::AttachRole, boards::Attachment, boards::BoardDoc, boards::AddDoc, boards::MoveDoc, boards::DocOnBoard, boards::DocBoards, boards::ProofBy, boards::Proof, boards::LiveSource, boards::LivePin, boards::LiveEnvironment, boards::LiveIn, boards::LiveView, boards::AttachRow, boards::Mark, boards::Group, boards::Ask, boards::AnsweredAsk, boards::NewAsk, boards::HoldRow, boards::AnswerAsk, boards::WithdrawAsk, boards::PersonAsks, boards::PersonAsk, boards::PersonCard, boards::LaneSet, boards::SetLane, boards::Row, boards::LaneView, boards::BoardView, boards::PutEntry, boards::MoveEntry, boards::StaleOrder, boards::WorkQuery, boards::RowCandidate, boards::WorkItems, boards::WorkLabel, boards::AddMany, boards::UntriagedQuery, boards::AddedMany, boards::AttachBlock, boards::BoardSettings, boards::CheckClaim, boards::ClaimChecked, boards::BlockOn, boards::BlockAttached, boards::ResolveItems, boards::Resolution, boards::Resolved, boards::RelationKind, boards::RelationSource, boards::NewRelation, boards::LinkEnds, boards::LinkBatch, boards::LinkOutcome, boards::LinkResult, boards::LinksDone, boards::Relation, boards::RelationDirection, boards::RowRelation, boards::RowSession,
        ],
        "chat" => [
            chat::ChatPostTarget, chat::ChatThreadAgents, chat::ChatAgentsLiveQuery, chat::ChatThreadAgent, chat::ChatThreadAgentState, chat::ChatKind, chat::ChatTargetKind, chat::ChatPerson, chat::ChatRoom, chat::ChatRoomCall, chat::ChatCallTicket, chat::ChatStaffCall, chat::CallCharacters, chat::CallCharacter, chat::CallCharacterAdd, chat::CallTranscriberAsk, chat::CallCharacterOff, chat::CallCharacterJoining, chat::JoinStage, chat::CallJoining, chat::CallTranscript, chat::CallSpeaker, chat::TranscriptItem, chat::TranscriptLine, chat::CallPause, chat::CallSummaryTicket, chat::CallMadeKind, chat::CallMade, chat::CallSummary, chat::CallSummariesAsk, chat::CallSummaries, chat::CallSummaryDue, chat::ChatCallSummary, chat::ChatCall, chat::CallProject, chat::SummaryPoint, chat::CallProposalKind, chat::CallProposal, chat::CallProposalDone, chat::CallItemLink, chat::CallProposalAct, chat::ChatRoomLead, chat::ChatRoomHome, chat::ChatRooms, chat::ThreadsUnread, chat::ChatRoomDetail, chat::ChatRoomAgent, chat::ChatAgent, chat::ChatPaneRef, chat::ChatPane, chat::ChatMessage, chat::ChatFile, chat::ChatFileKind, chat::ChatUploadQuery, chat::ChatUploadAsk, chat::ChatUploadTicket, chat::ChatSystem, chat::ChatTopicSet, chat::ChatPin, chat::ChatPins, chat::ChatThread, chat::ChatReaction, chat::ChatReactor, chat::ChatMentionState, chat::ChatMentionStatus, chat::ChatReact, chat::ChatHeldAct, chat::ChatHeld, chat::ChatMessagesQuery, chat::ChatMessages, chat::ChatNewChannel, chat::ChatNewDm, chat::ChatChannel, chat::ChatChannels, chat::ChatAddMembers, chat::ChatOpenTarget, chat::ChatRoomChange, chat::ChatPost, chat::ChatPushWhy, chat::ChatPushed, chat::ChatUnreachedWhy, chat::ChatStaffReach, chat::ChatPosted, chat::ChatTag, chat::ChatReached, chat::ChatToGithub, chat::ChatEdit, chat::ChatRead, chat::ChatGrantNever, chat::ChatUnread, chat::ChatSave, chat::ChatSavedDone, chat::ChatSavedItem, chat::ChatSaved, chat::ChatThreadRead, chat::ChatFollow, chat::ChatThreadItem, chat::ChatThreads, chat::ChatMute, chat::ChatKeywords, chat::ChatTeamSettings, chat::NotifyLevel, chat::ChatLevel, chat::QuietHours, chat::NotifyPrefs, chat::NotifySet, chat::ChatSearchQuery, chat::ChatHit, chat::ChatFound, chat::ChatOpen, chat::ChatOpenAgent, chat::PresenceState, chat::PresenceMode, chat::ChatBeat, chat::ChatPresent, chat::ChatPresence, chat::ChatLive, chat::ChatTyping, chat::ChatReaders, chat::ChatTargetsHeld, chat::ChatReaderList, chat::ChatReader, chat::ChatReadersStored, chat::MentionTurn, chat::DropWhy, chat::PutMentionState, chat::AgentRooms, chat::AgentRoom, chat::LeadRoom, chat::AgentReach, chat::GrantScope, chat::AgentMessagesQuery, chat::MachineAgentsQuery, chat::MachineAgents, chat::AgentMessages, chat::AgentReplies, chat::AgentReplyThread,
        ],
        "chat_sidebar" => [
            chat_sidebar::ChatSort, chat_sidebar::ChatSection, chat_sidebar::ChatSidebar,
        ],
        "deploys" => [
            deploys::DeploySource, deploys::DeployPlan,
        ],
        "events" => [
            events::Event, events::EventScope, events::Actor, events::ActorKind, events::EventsQuery, events::ProjectEventsQuery, events::EventsPage, events::DigestQuery, events::Digest, events::DigestTold, events::DigestEvent, events::ZoneProject,
        ],
        "feedback" => [
            feedback::FeedbackSubmit, feedback::FeedbackKind, feedback::FeedbackSource, feedback::FeedbackSurface, feedback::FeedbackAgent, feedback::FeedbackContext, feedback::FailedCall, feedback::FeedbackWho, feedback::FeedbackStamp, feedback::FeedbackAck, feedback::FeedbackRefused,
        ],
        "forge" => [
            forge::MachineAgentState, forge::ForgeWatch, forge::Standing, forge::ForgeWatching, forge::Poke, forge::ForgePoke, forge::GithubTokenRequest, forge::GithubToken, forge::Ops, forge::OpAsk, forge::OpDone, forge::DaemonOp, forge::ForgeSend, forge::AgentMention, forge::AgentGrantAsk, forge::MentionsHeldAsk, forge::MentionKey, forge::RepoMoved, forge::DocsListAsk, forge::SessionCardAsk, forge::SessionProjectAsk, forge::AskApproved, forge::CheckoutsAsk, forge::CallTranscribeAsk, forge::CallTalkAsk, forge::CallStopAsk, forge::CallVoiceAsk, forge::GuidedRecordAsk, forge::MachineDocRow, forge::MachineAgentsAsk, forge::MachineAgent, forge::Routed, forge::RoutedStep, forge::OpAnswer,
        ],
        "forge_ops" => [
            forge_ops::Call, forge_ops::Op, forge_ops::ItemRef, forge_ops::ItemQuery, forge_ops::TrackerRef, forge_ops::TrackerFieldsQuery, forge_ops::DraftQuery, forge_ops::InboxQuery, forge_ops::InboxMarkOn, forge_ops::DraftRef, forge_ops::CommentOn, forge_ops::ReviewOf, forge_ops::NewIssue, forge_ops::ItemView, forge_ops::TrackerComment, forge_ops::Sent,
        ],
        "guided" => [
            guided::GuidedSession, guided::GuidedScript, guided::GuidedStep, guided::StepState, guided::GuidedRunner, guided::RunnerKind, guided::GuidedFindings, guided::GuidedRecording, guided::GuidedBy, guided::GuidedEntry, guided::EntryKind, guided::GuidedQuery, guided::GuidedStart, guided::GuidedMove, guided::GuidedOp, guided::GuidedMoved, guided::GuidedPrep, guided::PrepWho, guided::GuidedRecorders, guided::GuidedRecorder, guided::GuidedRecordStart, guided::GuidedClipQuery, guided::GuidedClipsWanted, guided::GuidedClipAt, guided::GuidedClipsNote,
        ],
        "guided_card" => [
            guided_card::GuidedCardRef, guided_card::GuidedCard, guided_card::GuidedPlace, guided_card::GuidedSummary, guided_card::GuidedStepTime, guided_card::GuidedRow, guided_card::GuidedMark, guided_card::GuidedClip, guided_card::GuidedFiled, guided_card::GuidedFile, guided_card::GuidedRowEdit,
        ],
        "hosted" => [
            hosted::PublicPorts, hosted::PublicPort, hosted::EnrollAsk, hosted::EnrollGiven, hosted::Enrolled, hosted::EnrollRequest, hosted::Enrollment, hosted::DelegationPost, hosted::RevokePost, hosted::WakeAnswer, hosted::WakeCode, hosted::SetupPlan, hosted::SetupRepo, hosted::SetupStatus, hosted::SetupReport,
        ],
        "issues" => [
            issues::AgentIssueHomeQuery, issues::IssueGithub, issues::Issue, issues::IssueQuery, issues::IssueList, issues::NewIssue, issues::IssueListEdit, issues::IssuePatch, issues::IssueEvent, issues::IssuePatched, issues::IssueEvents, issues::IssueHome, issues::IssueHomeRule, issues::IssueHomeChange, issues::IssueExportQuery, issues::IssueComment, issues::ExportedIssue, issues::ExportedPerson, issues::IssueExport,
        ],
        "join" => [
            join::JoinRequest, join::CliJoinRequest, join::JoinProof, join::JoinStarted, join::JoinPoll, join::PollQuery, join::JoinTeam, join::JoinTokenRequest, join::JoinTokenMade, join::TokenJoinRequest, join::Joined, join::JoinedTeam,
        ],
        "ladder" => [
            ladder::Rung, ladder::StartTicketAsk, ladder::StartTicket, ladder::StartClaims, ladder::StartedBy, ladder::LadderStart, ladder::LadderStarted, ladder::LadderStop, ladder::LadderStopped, ladder::StoppedWorktree, ladder::StoppedFate,
        ],
        "layout" => [
            layout::PaneKind, layout::Intent, layout::By, layout::Pane, layout::Tab, layout::Changed, layout::PlaceLayout, layout::NewPane, layout::LayoutChange, layout::LayoutChanged, layout::LayoutPrefs, layout::tree::Dir, layout::tree::Edge, layout::tree::Node, layout::tree::Child,
        ],
        "lib" => [
            ControlInfo, ControlAuth, ControlCliJoin, ControlJoinSecret, ControlWhere, ControlDocs, ControlJump, ControlNative, GuestJump, Ack, RemovedAnswer, RemovedAt, DialQuery,
        ],
        "project_docs" => [
            project_docs::Doc, project_docs::Section, project_docs::DocView, project_docs::DocList, project_docs::Trashed, project_docs::TrashList, project_docs::NewSection, project_docs::NewDoc, project_docs::DocWrite, project_docs::Asset, project_docs::AssetData, project_docs::MovedFrom, project_docs::DocMove, project_docs::Shared, project_docs::PublicLink, project_docs::PublicMake, project_docs::PublicServed,
        ],
        "machine" => [
            machine::MachineRename,
        ],
        "machine_token" => [
            machine_token::TokenRole, machine_token::MachineClaims, machine_token::SignInKind, machine_token::MachineTokenResponse, machine_token::TokenHello, machine_token::TokensEnded, machine_token::BlockGrantRequest, machine_token::BlockClaims, machine_token::BlockGrantResponse, machine_token::BlockTokenHello, machine_token::Jwk, machine_token::Jwks,
        ],
        "overview_seen" => [
            overview_seen::OverviewSeen, overview_seen::OverviewSeenPut,
        ],
        "projects" => [
            projects::Projects, projects::Me, projects::Project, projects::ProjectOwner, projects::ProjectOwnerRef, projects::ProjectCreate, projects::ProjectPatch, projects::ProjectTeam, projects::ProjectMember, projects::LinkedRepos, projects::LinkedRepo, projects::RepoSettings, projects::LinkRepo, projects::TrackerConnections, projects::TrackerConnection, projects::CiAlerts, projects::CiAlertOpen, projects::CiAlertsSettings, projects::CiAlertsKey, projects::ConnectTracker, projects::TrackerSettings, projects::TrackerWritePolicy, projects::TrackerClose, projects::TrackerWrite, projects::TrackerWriteDone, projects::TrackerFields, projects::TrackerFieldState, projects::TrackerFieldName, projects::TrackerPendingWrite, projects::TrackerPendingWrites, projects::TrackerHistory, projects::TrackerEvent, projects::TrackerReach, projects::TrackerReachProject, projects::TrackerReachConnection, projects::ForgeItems, projects::WithheldRepo, projects::ForgeItem, projects::ForgeChecks, projects::ForgeCheck, projects::ForgeEvents, projects::ForgeEvent, projects::ForgeContent, projects::ForgeText, projects::ForgeRepo, projects::NewDraft, projects::DraftCreated, projects::DraftDiscarded, projects::ForgeDrafts, projects::ForgeDraft, projects::Inbox, projects::InboxEntry, projects::InboxItem, projects::InboxFrom, projects::InboxSubject, projects::InboxAnswer, projects::InboxMark, projects::InboxMarked, projects::SendDraft, projects::DraftSent, projects::MachineSending,
        ],
        "push" => [
            push::PushSubs, push::PushRequest, push::PushAnswer,
        ],
        "run_logs" => [
            run_logs::Upload, run_logs::UploadGiven, run_logs::Uploaded, run_logs::ArtifactLink, run_logs::RunArtifacts,
        ],
        "runs" => [
            runs::RunStart, runs::RunRevoke, runs::RunListQuery, runs::RunQuery, runs::RunLogQuery, runs::AgentRunStart, runs::RunView, runs::RunDeployView, runs::RunEventView, runs::RunArtifactView, runs::RunList, runs::RunLogPage, runs::RunReach, runs::RunReachProject,
        ],
        "session_pins" => [
            session_pins::SessionPin, session_pins::SessionPins,
        ],
        "sessions" => [
            sessions::SessionCard, sessions::SessionPlace, sessions::SessionIssueLink, sessions::SessionMove, sessions::ChatAsk, sessions::ChatAskAnswer, sessions::Proposal, sessions::DismissAsk, sessions::ChatProposal, sessions::ProposalIssue, sessions::ProposalRun, sessions::RunCheckout, sessions::ProposalSession, sessions::ProposalTodo, sessions::ProposalAsk, sessions::TodoConversation, sessions::MachinePropose, sessions::MachineProposed, sessions::MachineCancel, sessions::ProposalCancelled, sessions::ChatAsks, sessions::SessionTry, sessions::SessionTryAsk, sessions::SessionPick, sessions::SessionTurn, sessions::SessionFinish, sessions::SessionOpen, sessions::WithLead, sessions::SessionAnswered, sessions::SessionPort, sessions::SessionLine, sessions::SessionView, sessions::SessionAct, sessions::SessionPr, sessions::SessionPrEdit, sessions::SessionPrSend, sessions::SessionPrSent, sessions::SessionSettings, sessions::SessionStats, sessions::IssueAgent, sessions::AgentSessionStart, sessions::AgentSessionStarted, sessions::AgentSessionReply, sessions::AgentSessionReplied, sessions::AgentSessionStop, sessions::AgentCharacterOpen, sessions::AgentCharacter, sessions::CharacterCredentialAsk, sessions::CharacterCredential, sessions::CharacterCredentialRevoke, sessions::CharacterClaimAsk, sessions::CharacterClaim, sessions::SessionWaveQuery, sessions::SessionIssue, sessions::SessionRow, sessions::SessionWave, sessions::AgentSessionRead, sessions::SessionAnswer, sessions::AgentSessionWait, sessions::AgentSessionsWaited, sessions::ProjectCharacters, sessions::ProjectCharacter, sessions::CharacterVoice,
        ],
        "team" => [
            team::TrustAnswer, team::Flags, team::TeamAnswer, team::TeamNone, team::SharedTeamAnswer, team::PeerCerts, team::AccessList, team::Features, team::TeamQuery, team::TeamsQuery, team::PeersQuery,
        ],
        "telemetry" => [
            telemetry::PageConsent, telemetry::SetPageConsent, telemetry::PageReport, telemetry::Report, telemetry::Os, telemetry::Arch, telemetry::Channel, telemetry::ControlKind, telemetry::Event, telemetry::Surface, telemetry::Counts, telemetry::AgentRuntime, telemetry::BlockKind, telemetry::View, telemetry::LabsFlag, telemetry::Crash, telemetry::Process,
        ],
        "transcripts" => [
            transcripts::TranscriptPost, transcripts::ArchiveOpen, transcripts::ArchiveBlocks, transcripts::TranscriptArchived,
        ],
        "watch" => [
            watch::WatchTarget, watch::PrUntil, watch::WatchCreate, watch::WatchState, watch::WatchMade, watch::WatchListQuery, watch::WatchList, watch::WatchPeak, watch::WatchRow, watch::WatchCancel, watch::WatchCancelled, watch::WatchTag, watch::WatchesOn, watch::WatchShown,
        ],
        "work" => [
            work::Work, work::ReadyRun, work::DeployWork, work::DeployPlanWork, work::PasskeyAssertion, work::SecretsAsk, work::PlanStep, work::SecretsGiven, work::ArtifactGiven, work::Secret, work::AgentSessionWork, work::FinishStep, work::FinishResult, work::SessionAction, work::SessionPrompt, work::SessionReport, work::SessionDetail, work::PushAsk, work::PushGiven, work::SessionIssuesAsk, work::SessionIssuesOp, work::SessionIssuesGiven, work::SessionWatchAsk, work::SessionWatchOp, work::SessionWatchGiven, work::Report, work::Reported,
        ],
    }
}

/// A file's JSON: its `$defs`, sorted by name, each listed type among them.
fn render(file: &str, add: fn(&mut SchemaGenerator, &mut Roots)) -> String {
    let mut g = SchemaSettings::draft2020_12().into_generator();
    let mut roots = Roots::new();
    add(&mut g, &mut roots);
    let mut defs: BTreeMap<String, Value> = g.take_definitions(true).into_iter().collect();
    for (name, schema) in roots {
        // A type schemars inlines (no `$ref`) is still one of the file's.
        if schema.get("$ref").is_none() {
            defs.entry(name).or_insert(schema);
        }
    }
    let module =
        if file == "lib" { "arugula_control_wire".to_owned() } else { format!("arugula_control_wire::{file}") };
    let doc = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": module,
        "$defs": defs.into_iter().collect::<Map<String, Value>>(),
    });
    serde_json::to_string_pretty(&doc).expect("a schema serializes") + "\n"
}

#[test]
fn the_checked_in_schema_is_current() {
    let write = std::env::var_os("ARUGULA_WRITE_SCHEMA").is_some();
    let dir = dir();
    let mut want = BTreeMap::new();
    for (file, _, add) in files() {
        want.insert(format!("{file}.json"), render(file, add));
    }
    let have: BTreeMap<String, String> = std::fs::read_dir(&dir)
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap()))
                .collect()
        })
        .unwrap_or_default();
    if write {
        std::fs::create_dir_all(&dir).unwrap();
        for name in have.keys().filter(|n| !want.contains_key(*n)) {
            std::fs::remove_file(dir.join(name)).unwrap();
        }
        for (name, text) in &want {
            if have.get(name) != Some(text) {
                std::fs::write(dir.join(name), text).unwrap();
            }
        }
        return;
    }
    let stale: Vec<_> = want
        .iter()
        .filter(|(n, t)| have.get(*n) != Some(t))
        .map(|(n, _)| n.as_str())
        .chain(have.keys().filter(|n| !want.contains_key(*n)).map(String::as_str))
        .collect();
    assert!(stale.is_empty(), "contract/schema/ is stale ({}): run `just contract-schema`", stale.join(", "));
}

/// Every public type with a serde derive outside the tests: its schema
/// derive beside it, and its name in its file's list.
#[test]
fn every_wire_type_is_in_the_schema() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let listed: BTreeMap<&str, Vec<&str>> = files()
        .into_iter()
        .map(|(file, types, _)| (file, types.iter().map(|t| t.rsplit("::").next().unwrap().trim()).collect()))
        .collect();
    let mut missing = vec![];
    let mut paths = vec![];
    for e in std::fs::read_dir(&src).unwrap().flatten() {
        if e.path().is_dir() {
            paths.extend(std::fs::read_dir(e.path()).unwrap().flatten().map(|e| e.path()));
        } else {
            paths.push(e.path());
        }
    }
    for path in paths {
        let rel = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        if !rel.ends_with(".rs") || rel == "tests.rs" || rel == "schema.rs" {
            continue;
        }
        let file = match rel.as_str() {
            "lib.rs" => "lib".to_owned(),
            r => r.trim_end_matches(".rs").to_owned(),
        };
        let text = std::fs::read_to_string(&path).unwrap();
        let text = text.split("#[cfg(test)]\nmod tests").next().unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            let l = lines[i].trim_start();
            if !l.starts_with("#[derive(") {
                i += 1;
                continue;
            }
            let mut derive = l.to_owned();
            while !lines[i].contains(")]") {
                i += 1;
                derive.push_str(lines[i]);
            }
            i += 1;
            if !derive.contains("Serialize") && !derive.contains("Deserialize") {
                continue;
            }
            let mut schema = false;
            while i < lines.len() {
                let l = lines[i].trim_start();
                if l.starts_with("#[") || l.starts_with("//") {
                    schema |= l.contains("derive(schemars::JsonSchema)");
                    i += 1;
                } else {
                    break;
                }
            }
            let Some(decl) = lines.get(i) else { break };
            let words: Vec<&str> = decl.split_whitespace().collect();
            let (vis, name) = match words.as_slice() {
                ["struct" | "enum", name, ..] => ("", *name),
                [vis, _, name, ..] => (*vis, *name),
                _ => continue,
            };
            let generic = name.contains('<') && !name.contains('=') && !decl.contains(" = ");
            let name = name.split(['<', '(', '{', ';']).next().unwrap();
            if !schema {
                missing.push(format!("{rel}: {name} has no schema derive"));
            }
            if vis == "pub" && !generic && !listed.get(file.as_str()).is_some_and(|t| t.contains(&name)) {
                missing.push(format!("{rel}: {name} isn't in schema.rs's files(), \"{file}\""));
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}
