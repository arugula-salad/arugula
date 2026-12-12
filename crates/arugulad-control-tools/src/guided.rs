//! `guided_session` (Arugula #2240): a guided session on a room's call, for the
//! chief of staff and a board's lead. A script (a Doc section's
//! checklist, or an interview guide) with its steps, a clock, each step's
//! state and a log, kept by control ([`arugula_control_wire::guided`]), so
//! a restart of this machine loses none of it.
//!
//! - **start** from a project Doc's section, on a room (its id, an issue's
//!   or a board's, or `staff`), with who runs it and where findings go.
//! - **read** the room's guided session: the current and next step with
//!   what to see and what's a snag, where each step stands, and the log's
//!   newest lines, each at its time on the clock.
//! - **move** it: next, back or go to a step; mark a step passed, snagged
//!   or skipped (or open again); log a note, a question or an answer; end.
//! - **prep** (Arugula #2245), before start: a section's Prep table, each
//!   task the runner's or the tester's, read from the Doc with nothing
//!   started. The runner does its own, then tells the tester what's left
//!   and starts the clock when they're ready.
//!
//! Each is one machine-signed route on control, under this machine's
//! `threads.read` (read) or `threads.post` (start, move) power over the
//! room. The talker's own reads and moves are its own (#2242).

use arugula_control_wire::guided::{
    EntryKind, GuidedEntry, GuidedFindings, GuidedMove, GuidedMoved, GuidedOp, GuidedPrep, GuidedRecording,
    GuidedRunner, GuidedSession, GuidedStart, PrepWho, RunnerKind, StepState, agent_room_guided,
    agent_room_guided_moves, agent_room_guided_one, parse_prep,
};
use arugula_control_wire::project_docs::{DocView, Section, agent_project_doc};
use reqwest::Method;
use rmcp::handler::server::common::schema_for_type;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    control::CloudRefused,
    mcp::tools::{Call, Kind, Out, done, parse},
};

pub(crate) const TOOL: &str = "guided_session";

pub(crate) const DESCRIPTION: &str = "Run a guided session on a room's call in Arugula cloud, as your person's agent on this machine: a script someone runs through out loud (a user-acceptance checklist, an interview guide), with its steps, a clock that starts with it, each step passed, snagged, skipped or open, and a log of notes, snags, questions and answers, each at its time. Its steps come from a Doc's section: a table with a Do column and a You should see or Snag if column, else the section's list items. A room has one running at a time. room is a room's id, an issue's or board's id (its thread), or staff. Read needs your person's threads.read grant over the room; start and move need threads.post.";

/// `guided_session`'s kinds.
pub(crate) const KINDS: &[Kind] = &[
    Kind {
        name: "start",
        description: "Start one on room's call from doc's section (its id, s2, or its heading), with who runs it (chief_of_staff, the default, or lead with its board) and where findings go (an issue and a board). Or continues: the next run of one that ended (gds_…), from its first step still open or skipped. Its clock starts now. Refused while the room has one running.",
        schema: schema_for_type::<StartArgs>,
        flag: None,
    },
    Kind {
        name: "read",
        description: "The room's guided session (the running one, else the last): the current and next step with what you should see and what's a snag, each step's state, and the log's newest lines at their time on the clock. after: only the log after that seq.",
        schema: schema_for_type::<ReadArgs>,
        flag: None,
    },
    Kind {
        name: "move",
        description: "Move the room's guided session on: next, back, go (to step), passed, snagged, skipped, reopen (a step, default the current one; with next: true, then the next step), note, question, answer (text, to a step, default the current one) or end. from (on next and back): only if that's the current step, so two of you saying next move it once. recording: the screen is being recorded on this machine (at: when it started, ms since the epoch, default now; path: its file, an absolute path here, when known): once the guided session ends, this machine cuts a clip and a still around each snag and note for its card, finding the file in Movies/Arugula or the screenshot folder when path isn't given.",
        schema: schema_for_type::<MoveArgs>,
        flag: None,
    },
    Kind {
        name: "prep",
        description: "Before start: the Prep table of doc's section (what to set up, Done when, Who), each yours or the tester's, with nothing started. Do yours, tell the tester what's left, and start when they're ready.",
        schema: schema_for_type::<PrepArgs>,
        flag: None,
    },
];

#[derive(Deserialize, JsonSchema)]
pub struct StartArgs {
    /// The room whose call it's on: a room's id, an issue's or board's id
    /// (its thread), or staff.
    pub room: String,
    /// The Doc, pdc_…. Not with continues.
    #[serde(default)]
    pub doc: Option<String>,
    /// The Doc's section: its id (s2) or its heading.
    #[serde(default)]
    pub section: Option<String>,
    /// Or the next run of a guided session that ended, gds_…: its steps
    /// and their states, from the first still open or skipped.
    #[serde(default)]
    pub continues: Option<String>,
    /// The Doc's project, prj_…. Default: the room's.
    #[serde(default)]
    pub project: Option<String>,
    /// What to call it. Default: the section's heading.
    #[serde(default)]
    pub title: Option<String>,
    /// chief_of_staff (the default: your person's) or lead.
    #[serde(default)]
    pub runner: Option<RunnerArg>,
    /// The lead's board (brd_…), with runner lead.
    #[serde(default)]
    pub board: Option<String>,
    /// The issue its summary goes on: #N or iss_….
    #[serde(default)]
    pub findings_issue: Option<String>,
    /// The board its rows go on: brd_….
    #[serde(default)]
    pub findings_board: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct PrepArgs {
    /// The Doc, pdc_….
    pub doc: String,
    /// The Doc's section: its id (s2) or its heading.
    pub section: String,
    /// The Doc's project, prj_…. Default: the current project.
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum RunnerArg {
    ChiefOfStaff,
    Lead,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadArgs {
    /// The room, as start takes it.
    pub room: String,
    /// One of its guided sessions, gds_…. Default: the running one, else
    /// the last.
    #[serde(default)]
    pub id: Option<String>,
    /// Only the log after this seq.
    #[serde(default)]
    pub after: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct MoveArgs {
    /// The room, as start takes it.
    pub room: String,
    /// next, back, go, passed, snagged, skipped, reopen, note, question,
    /// answer or end.
    pub op: MoveOp,
    /// go: the step to go to. passed, snagged, skipped, reopen, note,
    /// question, answer: the step (default the current one).
    #[serde(default)]
    pub step: Option<String>,
    /// snagged: what happened. note, question, answer: the words.
    #[serde(default)]
    pub text: Option<String>,
    /// next, back: only if this is the current step.
    #[serde(default)]
    pub from: Option<String>,
    /// passed, snagged, skipped: then go to the next step.
    #[serde(default)]
    pub next: bool,
    /// The guided session, gds_…. Default: the room's running one.
    #[serde(default)]
    pub id: Option<String>,
    /// recording: the recording's file on this machine, an absolute path.
    #[serde(default)]
    pub path: Option<String>,
    /// recording: when it started, in ms since the epoch. Default: now.
    #[serde(default)]
    pub at: Option<u64>,
}

#[derive(Deserialize, JsonSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum MoveOp {
    Next,
    Back,
    Go,
    Passed,
    Snagged,
    Skipped,
    Reopen,
    Note,
    Question,
    Answer,
    Recording,
    End,
}

pub(crate) async fn guide(c: &Call<'_>, kind: &str, args: Value) -> Out {
    c.owners_own(TOOL).await?;
    match kind {
        "start" => start(c, parse(args)?).await,
        "read" => read(c, parse(args)?).await,
        "move" => moved(c, parse(args)?).await,
        "prep" => prep(c, parse(args)?).await,
        k => Err(format!("{TOOL} kind {k} isn't wired up")),
    }
}

async fn start(c: &Call<'_>, a: StartArgs) -> Out {
    let room = crate::threads::thread_room(c, &a.room).await?;
    let runner = match (a.runner, a.board) {
        (Some(RunnerArg::Lead), Some(board)) => {
            GuidedRunner { kind: RunnerKind::Lead, board: Some(board), ..Default::default() }
        }
        (Some(RunnerArg::Lead), None) => return Err("a lead runs it for its board: give board (brd_…)".into()),
        _ => GuidedRunner::default(),
    };
    if a.continues.is_none() && (a.doc.is_none() || a.section.is_none()) {
        return Err("start needs doc and section, or continues (an ended guided session's gds_…)".into());
    }
    let body = GuidedStart {
        doc: a.doc,
        project: a.project,
        section: a.section,
        continues: a.continues,
        title: a.title,
        runner,
        findings: GuidedFindings { issue: a.findings_issue, board: a.findings_board },
        ..Default::default()
    };
    let body = serde_json::to_value(body).map_err(|e| e.to_string())?;
    let v = call(c, Method::POST, &agent_room_guided(&room), Some(body)).await?;
    let s: GuidedSession = read_answer(v)?;
    let summary = format!("Started {}.\n{}", s.id, view(&s, now(), LOG_LINES));
    done(summary, &s)
}

async fn read(c: &Call<'_>, a: ReadArgs) -> Out {
    let room = crate::threads::thread_room(c, &a.room).await?;
    let mut path = match &a.id {
        Some(id) => agent_room_guided_one(&room, id),
        None => agent_room_guided(&room),
    };
    if let Some(after) = a.after {
        path = format!("{path}?after={after}");
    }
    let s: GuidedSession = read_answer(call(c, Method::GET, &path, None).await?)?;
    done(view(&s, now(), LOG_LINES), &s)
}

async fn moved(c: &Call<'_>, a: MoveArgs) -> Out {
    let room = crate::threads::thread_room(c, &a.room).await?;
    let id = match a.id.clone() {
        Some(id) => id,
        None => {
            let s: GuidedSession = read_answer(call(c, Method::GET, &agent_room_guided(&room), None).await?)?;
            if s.ended_at.is_some() {
                return Err(format!("the room's last guided session ({}) has ended: start another", s.id));
            }
            s.id
        }
    };
    let (op, job) = match a.op {
        MoveOp::Recording => recording(c, &a, &room, &id)?,
        _ => (op_of(&a)?, None),
    };
    let body = GuidedMove { op, key: None, at: None, speaker: None };
    let body = serde_json::to_value(body).map_err(|e| e.to_string())?;
    let v = call(c, Method::POST, &agent_room_guided_moves(&room, &id), Some(body)).await?;
    let m: GuidedMoved = read_answer(v)?;
    // Marked: this machine clips it once the guided session ends.
    if let Some(job) = job {
        arugulad_base::guided_clips::watch(&c.app().control, job)?;
    }
    let did = match m.entries.as_slice() {
        [] => "Nothing changed.".to_owned(),
        e => e.iter().map(|e| entry_line(&m.session, e)).collect::<Vec<_>>().join("\n"),
    };
    done(format!("{did}\n{}", view(&m.session, now(), 0)), &m)
}

/// What `prep` answers beside its words.
#[derive(Serialize)]
struct Prepped {
    doc: String,
    section: String,
    heading: String,
    prep: Vec<GuidedPrep>,
}

async fn prep(c: &Call<'_>, a: PrepArgs) -> Out {
    let project = c.current_project(a.project.as_deref()).await?;
    let v: DocView = read_answer(call(c, Method::GET, &agent_project_doc(&project, &a.doc), None).await?)?;
    let section =
        section_of(&v.sections, &a.section).ok_or_else(|| format!("{} has no section {:?}", a.doc, a.section))?;
    let body = section.body.as_deref().ok_or("that section isn't written yet")?;
    let p = Prepped {
        doc: a.doc,
        section: section.id.clone(),
        heading: section.heading.trim().to_owned(),
        prep: parse_prep(body),
    };
    done(prep_view(&p), &p)
}

/// The section `asked` names, by its id (`s2`) or its heading in any
/// case, as start finds it.
fn section_of<'a>(sections: &'a [Section], asked: &str) -> Option<&'a Section> {
    let asked = asked.trim();
    sections
        .iter()
        .find(|s| s.id == asked)
        .or_else(|| sections.iter().find(|s| s.heading.trim().eq_ignore_ascii_case(asked)))
}

/// A section's prep for its runner: its own to do, the tester's to list,
/// and what comes after.
fn prep_view(p: &Prepped) -> String {
    let name = format!("“{}” ({}, {})", p.heading, p.doc, p.section);
    if p.prep.is_empty() {
        return format!("{name} lists no prep (a table with a Prep column): start it when the tester's ready.");
    }
    let of = |who: PrepWho| p.prep.iter().filter(move |x| x.who == who);
    let item = |x: &GuidedPrep| {
        let done_when = if x.done_when.is_empty() { String::new() } else { format!("\n  Done when: {}", x.done_when) };
        format!("- {}: {}{done_when}", x.id, x.title)
    };
    let (yours, theirs) = (of(PrepWho::Runner).count(), of(PrepWho::Tester).count());
    let mut out = vec![format!("Prep for {name}: {yours} for you, {theirs} for the tester. Nothing's started.")];
    if yours > 0 {
        out.push("Yours, before the clock: do each you can with your own tools, on the machine it names, and check its Done when (one already done needs nothing).".into());
        out.extend(of(PrepWho::Runner).map(item));
    }
    if theirs > 0 {
        out.push("The tester's (list them, don't do them):".into());
        out.extend(of(PrepWho::Tester).map(item));
    }
    out.push("Never restart or update this machine or its daemon: that ends the call. Leave anything that needs a password, a sign-in or someone at the screen, and say why.".into());
    out.push("Then post what's left (the tester's, and any of yours not done) in the call's room in one message, and start the guided session (kind start) when the tester says ready, or at once if nothing's left.".into());
    out.join("\n")
}

/// A `recording` move (Arugula #2244): the recording on this machine, and
/// the job that clips it here.
fn recording(
    c: &Call<'_>,
    a: &MoveArgs,
    room: &str,
    id: &str,
) -> Result<(GuidedOp, Option<arugulad_base::guided_clips::Job>), String> {
    let machine = c.app().control.enrolled().ok_or("this machine hasn't joined Arugula cloud")?.keys.id().to_owned();
    if !arugulad_base::guided_clips::can() {
        return Err("this machine has nothing to cut clips with: install ffmpeg first".into());
    }
    let path = match a.path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        None => None,
        Some(p) => {
            let full = match p.strip_prefix("~/") {
                Some(rest) => format!("{}/{rest}", std::env::var("HOME").unwrap_or_default()),
                None => p.to_owned(),
            };
            if !full.starts_with('/') || !std::path::Path::new(&full).is_file() {
                return Err(format!("{p} isn't a file on this machine: give its absolute path"));
            }
            Some(full)
        }
    };
    let at = a.at.unwrap_or_else(now);
    let job = arugulad_base::guided_clips::Job {
        room: room.to_owned(),
        session: id.to_owned(),
        at,
        path: path.clone(),
        made: now(),
    };
    Ok((GuidedOp::Recording { recording: GuidedRecording { machine, at, path } }, Some(job)))
}

/// The wire's op for a move's arguments.
fn op_of(a: &MoveArgs) -> Result<GuidedOp, String> {
    let mark = |state| GuidedOp::Mark { step: a.step.clone(), state, text: a.text.clone(), next: a.next };
    let log = |kind| match a.text.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) => Ok(GuidedOp::Log { step: a.step.clone(), kind, text: text.to_owned() }),
        None => Err(format!("{:?} needs text", a.op).to_lowercase()),
    };
    Ok(match a.op {
        MoveOp::Next => GuidedOp::Next { from: a.from.clone() },
        MoveOp::Back => GuidedOp::Back { from: a.from.clone() },
        MoveOp::Go => GuidedOp::Go { step: a.step.clone().ok_or("go needs step")? },
        MoveOp::Passed => mark(StepState::Passed),
        MoveOp::Snagged => mark(StepState::Snagged),
        MoveOp::Skipped => mark(StepState::Skipped),
        MoveOp::Reopen => mark(StepState::Open),
        MoveOp::Note => log(EntryKind::Note)?,
        MoveOp::Question => log(EntryKind::Question)?,
        MoveOp::Answer => log(EntryKind::Answer)?,
        MoveOp::End => GuidedOp::End {},
        MoveOp::Recording => return Err("a recording is marked with its machine: see recording".into()),
    })
}

/// How many of the log's newest lines a read shows.
const LOG_LINES: usize = 20;

/// A guided session for an agent to read: where it is, each step's state,
/// and the log's newest `lines` lines.
fn view(s: &GuidedSession, now: u64, lines: usize) -> String {
    let mut out = vec![];
    let on = clock(s.ended_at.unwrap_or(now).saturating_sub(s.started_at));
    let ended = match s.ended_at {
        Some(_) => format!(", ended at {on}"),
        None => format!(", {on} on the clock"),
    };
    out.push(format!("{} ({}, run by {}{ended})", s.title, s.id, runner_name(&s.runner)));
    match s.current_step() {
        Some(st) => {
            let n = s.steps.iter().position(|x| x.id == st.id).unwrap_or(0) + 1;
            out.push(format!("Now: step {n} of {}, {}: {}", s.steps.len(), st.id, st.title));
            if !st.see.is_empty() {
                out.push(format!("  You should see: {}", st.see));
            }
            if !st.snag_if.is_empty() {
                out.push(format!("  Snag if: {}", st.snag_if));
            }
            if let Some(b) = st.budget {
                out.push(format!("  Budget: {}", clock(b * 1000)));
            }
        }
        None if s.ended_at.is_none() => out.push("Every step is past: end it, or go back to one.".into()),
        None => {}
    }
    if let Some(next) = s.next_step() {
        out.push(format!("Next: {}: {}", next.id, next.title));
    }
    let of = |state: StepState| s.steps.iter().filter(|x| x.state == state).map(|x| x.id.as_str()).collect::<Vec<_>>();
    let mut states = vec![];
    for state in [StepState::Passed, StepState::Snagged, StepState::Skipped, StepState::Open] {
        let ids = of(state);
        if !ids.is_empty() {
            states.push(format!("{} {} ({})", ids.len(), state.word(), ids.join(", ")));
        }
    }
    out.push(format!("Steps: {}", states.join("; ")));
    // Its end's card (Arugula #2243): its person files its rows there.
    if let Some(c) = &s.card {
        let rows = if c.rows == 1 { "1 proposed row".to_owned() } else { format!("{} proposed rows", c.rows) };
        out.push(format!("Its card: {} ({rows}, {}), for its person in Needs you", c.ask, c.state));
    }
    let log = &s.log[s.log.len().saturating_sub(lines)..];
    if !log.is_empty() {
        out.push(format!("Log ({} of {}):", log.len(), s.log.len()));
        out.extend(log.iter().map(|e| entry_line(s, e)));
    }
    out.join("\n")
}

/// `03:12 a3 snagged: a modal (Jake)`.
fn entry_line(s: &GuidedSession, e: &GuidedEntry) -> String {
    let kind = serde_json::to_value(e.kind).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    let step = e.step.as_deref().map(|st| format!(" {st}")).unwrap_or_default();
    let text = if e.text.is_empty() { String::new() } else { format!(": {}", e.text) };
    let who = &e.said_by().name;
    let by = if who.is_empty() { String::new() } else { format!(" ({who})") };
    format!("{}{step} {kind}{text}{by} [seq {}]", clock(e.at.saturating_sub(s.started_at)), e.seq)
}

fn runner_name(r: &GuidedRunner) -> String {
    match (r.name.is_empty(), r.kind, &r.board) {
        (false, ..) => r.name.clone(),
        (true, RunnerKind::Lead, Some(b)) => format!("{b}'s lead"),
        (true, RunnerKind::Lead, None) => "a lead".into(),
        (true, RunnerKind::ChiefOfStaff, _) => "a chief of staff".into(),
    }
}

/// `m:ss`, or `h:mm:ss` past an hour.
fn clock(ms: u64) -> String {
    let s = ms / 1000;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", (s / 60) % 60, s % 60),
    }
}

fn now() -> u64 {
    arugula_e2e::now_ms()
}

async fn call(c: &Call<'_>, method: Method, path: &str, body: Option<Value>) -> Result<Value, String> {
    c.app().control.cloud(method, path, body.as_ref()).await.map_err(said)
}

fn read_answer<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("Arugula cloud sent an answer I can't read: {e}"))
}

fn said(e: CloudRefused) -> String {
    match e {
        CloudRefused::NotJoined => "this machine hasn't joined Arugula cloud, where guided sessions live: ask your person to join it (Getting started on the web page, or `arugulad join`)".into(),
        CloudRefused::OldControl | CloudRefused::Said { status: 405, .. } => {
            "Arugula cloud doesn't have guided sessions yet".into()
        }
        CloudRefused::Said { status: 404, .. } => "the room has no guided session (or you can't read it)".into(),
        e => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arugula_control_wire::guided::{GuidedBy, parse_steps};

    fn session() -> GuidedSession {
        let mut s = GuidedSession {
            id: "gds_1".into(),
            title: "macOS rehearsal".into(),
            steps: parse_steps(
                "| # | Do | You should see | Snag if |\n|---|---|---|---|\n| a1 | Download | The dmg | A wall |\n| a2 | Open it | One question | A hang |\n| a3 | Look | Your work | A shell |\n",
            ),
            current: Some("a2".into()),
            started_at: 1_000,
            runner: GuidedRunner { name: "Jake's chief of staff".into(), ..Default::default() },
            ..Default::default()
        };
        s.steps[0].state = StepState::Passed;
        s.steps[1].budget = Some(90);
        s.log.push(GuidedEntry {
            seq: 2,
            at: 76_000,
            step: Some("a1".into()),
            kind: EntryKind::Snagged,
            text: "a modal".into(),
            by: GuidedBy { kind: "account".into(), id: "acc".into(), name: "Jake".into() },
            speaker: None,
        });
        s
    }

    /// A read says where it is, what to see and what's a snag, what's
    /// next, how the steps stand and the log at its clock time.
    #[test]
    fn a_read_says_where_it_is() {
        let v = view(&session(), 61_000 + 1_000, 20);
        assert_eq!(
            v,
            "macOS rehearsal (gds_1, run by Jake's chief of staff, 1:01 on the clock)
Now: step 2 of 3, a2: Open it
  You should see: One question
  Snag if: A hang
  Budget: 1:30
Next: a3: Look
Steps: 1 passed (a1); 2 open (a2, a3)
Log (1 of 1):
1:15 a1 snagged: a modal (Jake) [seq 2]"
        );
    }

    /// An ended one names its card, for its person to file its rows.
    #[test]
    fn an_ended_read_names_its_card() {
        let mut s = session();
        s.ended_at = Some(121_000);
        s.card = Some(arugula_control_wire::guided_card::GuidedCardRef {
            ask: "prp_1".into(),
            rows: 3,
            state: "open".into(),
            ..Default::default()
        });
        let v = view(&s, 200_000, 0);
        assert!(v.starts_with("macOS rehearsal (gds_1, run by Jake's chief of staff, ended at 2:00)"), "{v}");
        assert!(v.ends_with("Its card: prp_1 (3 proposed rows, open), for its person in Needs you"), "{v}");
    }

    /// Prep says what's the runner's (with how to tell it's done) and
    /// what's the tester's, and what to do after; none says start.
    #[test]
    fn prep_reads_as_yours_and_the_testers() {
        let p = Prepped {
            doc: "pdc_kit".into(),
            section: "s3".into(),
            heading: "macOS (Tart)".into(),
            prep: parse_prep(
                "| # | Prep | Done when | Who |\n|---|---|---|---|\n| p1 | Copy history | It lists them | |\n| p2 | Sign in to Claude | | tester |\n",
            ),
        };
        assert_eq!(
            prep_view(&p),
            "Prep for “macOS (Tart)” (pdc_kit, s3): 1 for you, 1 for the tester. Nothing's started.
Yours, before the clock: do each you can with your own tools, on the machine it names, and check its Done when (one already done needs nothing).
- p1: Copy history
  Done when: It lists them
The tester's (list them, don't do them):
- p2: Sign in to Claude
Never restart or update this machine or its daemon: that ends the call. Leave anything that needs a password, a sign-in or someone at the screen, and say why.
Then post what's left (the tester's, and any of yours not done) in the call's room in one message, and start the guided session (kind start) when the tester says ready, or at once if nothing's left."
        );
        let none = Prepped { prep: vec![], ..p };
        let s = |id: &str, heading: &str| Section {
            id: id.into(),
            heading: heading.into(),
            intent: String::new(),
            body: None,
            rev: 0,
        };
        let sections = [s("s1", "Read this first"), s("s2", " macOS (Tart) ")];
        assert_eq!(section_of(&sections, "s2").map(|s| s.id.as_str()), Some("s2"));
        assert_eq!(section_of(&sections, "MACOS (tart)").map(|s| s.id.as_str()), Some("s2"));
        assert!(section_of(&sections, "s9").is_none());
        assert_eq!(
            prep_view(&none),
            "“macOS (Tart)” (pdc_kit, s3) lists no prep (a table with a Prep column): start it when the tester's ready."
        );
    }

    /// Each op is its wire move; a note needs words, and go a step.
    #[test]
    fn ops_are_moves() {
        let a = |v: Value| -> MoveArgs { serde_json::from_value(v).unwrap() };
        let op = |v| op_of(&a(v));
        assert_eq!(
            op(serde_json::json!({ "room": "r", "op": "snagged", "text": "a hang", "next": true })).unwrap(),
            GuidedOp::Mark { step: None, state: StepState::Snagged, text: Some("a hang".into()), next: true }
        );
        assert_eq!(
            op(serde_json::json!({ "room": "r", "op": "next", "from": "a2" })).unwrap(),
            GuidedOp::Next { from: Some("a2".into()) }
        );
        assert_eq!(
            op(serde_json::json!({ "room": "r", "op": "note", "text": " awkward " })).unwrap(),
            GuidedOp::Log { step: None, kind: EntryKind::Note, text: "awkward".into() }
        );
        assert_eq!(op(serde_json::json!({ "room": "r", "op": "note" })).unwrap_err(), "note needs text");
        assert_eq!(op(serde_json::json!({ "room": "r", "op": "go" })).unwrap_err(), "go needs step");
        assert_eq!(clock(3_725_000), "1:02:05");
    }
}
