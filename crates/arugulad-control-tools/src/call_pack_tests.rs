//! The talker's context pack (Arugula #2004): what's in it, its budget and
//! its cuts, that it never holds a `Place` section, and that nothing
//! outside the character's zone gets in.

use std::{collections::BTreeMap, sync::Mutex};

use serde_json::{Value, json};

use super::*;

pub(crate) const NOW: u64 = 1_800_000_000_000;
pub(crate) const MIN: u64 = 60_000;
pub(crate) const ZONE: &str = "team:t";
pub(crate) const HOME: &str = "prj_home";
pub(crate) const SITE: &str = "prj_site";
pub(crate) const ELSEWHERE: &str = "prj_elsewhere";
pub(crate) const ROOM: &str = "iss_call";
pub(crate) const SESSION: &str = "Chief of staff · prj_home";

/// Control, as the talker reads it: answers by path (before its `?`), and
/// what was asked.
pub(crate) struct Fake {
    answers: BTreeMap<String, Vec<Value>>,
    asked: Mutex<Vec<String>>,
    /// How long each read takes.
    delay: std::time::Duration,
}

impl Fake {
    pub(crate) fn new() -> Self {
        Self { answers: BTreeMap::new(), asked: Mutex::new(vec![]), delay: std::time::Duration::ZERO }
    }

    /// Answer `path` with `v` (again and again; several are given in turn).
    pub(crate) fn on(mut self, path: &str, v: Value) -> Self {
        self.answers.entry(path.to_owned()).or_default().push(v);
        self
    }

    /// Each read taking `delay`.
    pub(crate) fn slow(self, delay: std::time::Duration) -> Self {
        Self { delay, ..self }
    }

    pub(crate) fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Reads for Fake {
    fn get<'a>(&'a self, path: &'a str) -> BoxFuture<'a, Result<Value, String>> {
        Box::pin(async move {
            let n = {
                let mut asked = self.asked.lock().unwrap();
                asked.push(path.to_owned());
                let base = path.split('?').next().unwrap();
                asked.iter().filter(|p| p.split('?').next() == Some(base)).count()
            };
            if !self.delay.is_zero() {
                tokio::time::sleep(self.delay).await;
            }
            let base = path.split('?').next().unwrap();
            let got = self.answers.get(base).ok_or_else(|| format!("control says: no route {base}"))?;
            Ok(got[(n - 1).min(got.len() - 1)].clone())
        })
    }
}

pub(crate) fn ask() -> PackAsk {
    PackAsk {
        character: "chr_cos".into(),
        zone: ZONE.into(),
        template: arugula_proto::characters::cos(),
        session: SESSION.into(),
        project: HOME.into(),
        room: ROOM.into(),
        owner: "acct_aaron".into(),
        people: vec![
            CallPerson { kind: "account".into(), id: "acct_aaron".into(), name: "Aaron".into() },
            CallPerson { kind: "account".into(), id: "acct_jake".into(), name: "Jake".into() },
            CallPerson { kind: "character".into(), id: "chr_cos".into(), name: "Chief of staff".into() },
            CallPerson { kind: "transcriber".into(), id: "m1".into(), name: "Transcript · dust".into() },
        ],
        name: None,
        board: None,
    }
}

pub(crate) fn room(id: &str, project: Option<&str>, target: Option<&str>) -> Value {
    json!({
        "id": id, "kind": "object", "team": null, "name": "issue #2104", "target": target, "project": project,
        "with": null, "last": 30, "last_mention": null, "powers": ["threads.read", "threads.post"], "writable": true,
        "topic": "Pricing page launch",
    })
}

pub(crate) fn post(seq: i64, at: u64, name: &str, text: &str) -> Value {
    json!({
        "seq": seq, "at": at, "author": "acct", "name": name, "text": text, "quote": null, "pane": null,
        "mentions": [], "edited": null, "deleted": null, "imported": null, "via": null, "mention_status": [],
        "system": null, "parent": null, "thread": null, "tags": [], "reached": null,
    })
}

pub(crate) fn messages(room: Value, posts: Vec<Value>, pins: Vec<Value>) -> Value {
    let pins: Vec<Value> =
        pins.into_iter().map(|m| json!({"message": m, "by": "a", "by_name": "A", "at": 1})).collect();
    json!({ "room": room, "messages": posts, "more": false, "pins": pins })
}

pub(crate) fn event(seq: u64, at: u64, project: &str, about: &str, title: &str) -> Value {
    json!({ "seq": seq, "type": "issue.opened", "about": about, "title": title, "by": "jake", "at_ms": at, "project": project })
}

pub(crate) fn digest(events: Vec<Value>, next: &str, more: bool) -> Value {
    json!({
        "events": events, "next": next, "more": more, "zone": ZONE,
        "projects": [{"id": HOME, "name": "Arugula"}, {"id": SITE, "name": "Site"}],
    })
}

pub(crate) fn section(id: &str, heading: &str, body: &str) -> Value {
    json!({ "id": id, "heading": heading, "intent": "", "body": body, "rev": 1 })
}

pub(crate) fn doc(sections: Vec<Value>) -> Value {
    json!({
        "doc": { "id": "pdc_notes1", "project": HOME, "title": "Chief of staff notes · Aaron Biller", "author": "a",
                 "agent": null, "sections": sections.len(), "written": sections.len(), "rev": 3,
                 "created_at": 1, "updated_at": 2 },
        "sections": sections, "writer": true,
    })
}

pub(crate) const PLACE: &str = "```json\n{\"project\": \"prj_home\", \"me\": {\"machine\": \"dust\", \"session\": \"SECRET-PLACE\"}, \"cursor\": \"d1.9.9\"}\n```";

pub(crate) fn notes_doc() -> Value {
    doc(vec![
        section(
            "s1",
            "Open items",
            "- Ask the Site lead about the pricing page copy (brd_site, seq 41)\n- Card waiting: start an agent on #2104",
        ),
        section("s2", "Hazards", "- Cloud pin held for #3368 (call_workers)"),
        section("s3", "Decisions", "- 2026-12-04: ship pricing Thursday, not Monday (staff seq 88)"),
        section("s4", "Watches & schedules", "- wch_1 · WATCH-LINE"),
        section("s5", "Place", PLACE),
        section("s6", "Place · Chief of staff · prj_site", PLACE),
    ])
}

pub(crate) fn issue() -> Value {
    json!({
        "id": "iss_call", "project": HOME, "number": 2104, "title": "Pricing page", "body": "Ship the new pricing page.\n\nIt needs copy from Site.",
        "state": "open", "close_reason": null, "author": "a", "agent": null, "labels": ["web"], "assignees": [],
        "github": null, "created_at": 1, "updated_at": 2, "closed_at": null,
    })
}

/// Control for a call on issue #2104 in Arugula, with the CoS's notes.
pub(crate) fn control() -> Fake {
    let staff = json!({
        "id": "ob_staff", "kind": "object", "team": null, "name": "staff", "target": null, "project": HOME,
        "with": null, "last": 90, "last_mention": null, "powers": [], "writable": true, "staff": true,
        "lead": { "machine": "m1", "machine_name": "dust", "session": SESSION },
    });
    let pin = post(
        5,
        1,
        "Aaron",
        "Your chief of staff's notes: Chief of staff notes · Aaron Biller (pdc_notes1). What I track is there.",
    );
    Fake::new()
        .on(
            &agent_messages(ROOM),
            messages(
                room("ob_call", Some(HOME), Some("iss_call")),
                vec![
                    post(28, NOW - 30 * MIN, "Jake", "Can we start at 2?"),
                    post(29, NOW - 2 * MIN, "Aaron", "Starting the call now"),
                ],
                vec![post(3, 1, "Aaron", "Agenda: pricing copy, then the deploy")],
            ),
        )
        .on(
            AGENT_DIGEST,
            digest(
                vec![
                    event(10, NOW - 3 * 60 * MIN, HOME, "#2100", "Old thing"),
                    event(11, NOW - 20 * MIN, SITE, "#7", "Copy for pricing"),
                ],
                "d1.11.0",
                false,
            ),
        )
        .on(AGENT_ROOMS, json!({ "rooms": [staff], "reach": [] }))
        .on(
            &agent_messages("ob_staff"),
            messages(
                json!({
                    "id": "ob_staff", "kind": "object", "team": null, "name": "staff", "target": null, "project": HOME,
                    "with": null, "last": 90, "last_mention": null, "powers": [], "writable": true, "staff": true,
                }),
                vec![],
                vec![pin],
            ),
        )
        .on(&agent_project_doc(HOME, "pdc_notes1"), notes_doc())
        .on(&agent_issue("iss_call"), issue())
}

pub(crate) async fn pack(f: &Fake) -> TalkerPack {
    gather(f, &ask(), NOW).await.unwrap()
}

#[tokio::test]
async fn the_pack_holds_persona_people_notes_digest_thread_and_issue() {
    let f = control();
    let p = pack(&f).await;
    let s = &p.prefix;
    // Persona, and its owner.
    assert!(s.starts_with("# You are Chief of staff, on a voice call"), "{s}");
    assert!(s.contains("You act for Aaron, your owner."), "{s}");
    assert!(s.contains("A spoken yes approves nothing"), "{s}");
    assert!(s.contains("goes to your act tool, whoever asks"), "{s}");
    // Who's on the call.
    assert!(
        s.contains("- Aaron (your owner)\n- Jake\n- Chief of staff (you)\n- Transcript · dust (the call's transcript)"),
        "{s}"
    );
    // The notes: an Open item can be named with no tool call.
    assert!(s.contains("### Open items\n- Ask the Site lead about the pricing page copy"), "{s}");
    assert!(s.contains("### Hazards\n- Cloud pin held for #3368"), "{s}");
    assert!(s.contains("### Decisions\n- 2026-12-04: ship pricing Thursday"), "{s}");
    // The zone's digest, by project, oldest first.
    let old = s.find("3 h ago · [Arugula] issue.opened #2100 \"Old thing\"").expect(s);
    let new = s.find("20 min ago · [Site] issue.opened #7 \"Copy for pricing\" by jake").expect(s);
    assert!(old < new);
    // The thread, and the issue it's on.
    assert!(s.contains("Topic: Pricing page launch"), "{s}");
    assert!(s.contains("Pinned: Agenda: pricing copy"), "{s}");
    assert!(s.contains("- 2 min ago · Aaron: Starting the call now"), "{s}");
    assert!(s.contains("## Issue #2104: Pricing page (open)\nLabels: web\nShip the new pricing page."), "{s}");
    let names: Vec<&str> = p.parts.iter().map(|p| p.name).collect();
    assert_eq!(names, ["persona", "people", "notes", "digest", "thread", "target"]);
    assert!(p.tokens <= PACK_MAX_TOKENS);
    assert_eq!(p.tokens, tokens(s));
}

#[tokio::test]
async fn it_never_holds_a_place_section_or_the_watches() {
    let p = pack(&control()).await;
    for gone in ["SECRET-PLACE", "d1.9.9", "WATCH-LINE", "### Place", "### Watches"] {
        assert!(!p.prefix.contains(gone), "{gone} got in:\n{}", p.prefix);
    }
}

#[tokio::test]
async fn it_reads_as_the_talker_with_the_calls_read_only_credential() {
    let a = ask().acting();
    assert_eq!(a.session, "Chief of staff · call");
    assert_eq!(a.call.as_deref(), Some(ROOM));
    assert_eq!((a.character.as_str(), a.zone.as_str()), ("chr_cos", ZONE));
}

#[tokio::test]
async fn it_reads_the_zones_last_four_hours_in_one_page() {
    let f = control();
    let p = pack(&f).await;
    let digests: Vec<String> = f.asked().into_iter().filter(|p| p.starts_with(AGENT_DIGEST)).collect();
    let since = NOW - 4 * 60 * MIN;
    assert_eq!(digests, [format!("{AGENT_DIGEST}?project={HOME}&scope=zone&limit=200&since={since}")]);
    assert!(p.prefix.contains("## In your zone, the last 4 hours (Arugula, Site)"), "{}", p.prefix);
}

/// More than a page in four hours: the last hour is read instead, since
/// only the newest lines are kept (Arugula #2089).
#[tokio::test]
async fn a_busy_zone_has_its_last_hour_read() {
    let f = control().on(AGENT_DIGEST, digest(vec![event(12, NOW - MIN, HOME, "#2101", "Last hour")], "d1.12.0", true));
    let mut f = f;
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["more"] = json!(true);
    let p = pack(&f).await;
    let digests: Vec<String> = f.asked().into_iter().filter(|p| p.starts_with(AGENT_DIGEST)).collect();
    let (four, one) = (NOW - 4 * 60 * MIN, NOW - 60 * MIN);
    assert_eq!(
        digests,
        [
            format!("{AGENT_DIGEST}?project={HOME}&scope=zone&limit=200&since={four}"),
            format!("{AGENT_DIGEST}?project={HOME}&scope=zone&limit=200&since={one}"),
        ]
    );
    assert!(p.prefix.contains("## In your zone, the last hour (Arugula, Site)"), "{}", p.prefix);
    assert!(p.prefix.contains("\"Last hour\""), "{}", p.prefix);
    assert!(!p.prefix.contains("Old thing"), "{}", p.prefix);
}

/// Arugula #2089: with every read taking as long, a pack takes three
/// reads' time, not eight: the thread, the digest and the notes' home at
/// once, then the notes Doc and the issue at once.
#[tokio::test(start_paused = true)]
async fn a_pack_takes_three_reads_time() {
    let read = std::time::Duration::from_millis(400);
    let f = Fake { delay: read, ..control() };
    let start = tokio::time::Instant::now();
    pack(&f).await;
    assert_eq!(start.elapsed(), 3 * read, "{:?}", f.asked());

    // A busy zone's second digest page runs while the notes' home is read.
    let mut f = Fake { delay: read, ..control() };
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["more"] = json!(true);
    let f = f.on(AGENT_DIGEST, digest(vec![], "d1.12.0", false));
    let start = tokio::time::Instant::now();
    pack(&f).await;
    assert_eq!(start.elapsed(), 3 * read, "{:?}", f.asked());
}

#[tokio::test]
async fn nothing_outside_the_zone_gets_in() {
    let f = control().on(
        AGENT_DIGEST,
        digest(
            vec![event(10, NOW - MIN, ELSEWHERE, "#9", "OUTSIDE-THE-ZONE"), event(11, NOW - MIN, SITE, "#7", "inside")],
            "d1.11.0",
            false,
        ),
    );
    let mut f = f;
    f.answers.get_mut(AGENT_DIGEST).unwrap().remove(0);
    let p = pack(&f).await;
    assert!(!p.prefix.contains("OUTSIDE-THE-ZONE"), "{}", p.prefix);
    assert!(p.prefix.contains("\"inside\""));
}

#[tokio::test]
async fn a_call_outside_the_zone_gets_no_pack() {
    let mut f = control();
    f.answers.insert(
        agent_messages(ROOM),
        vec![messages(room("ob_call", Some(ELSEWHERE), Some("iss_call")), vec![], vec![])],
    );
    let e = gather(&f, &ask(), NOW).await.unwrap_err();
    assert!(e.contains("isn't in this character's zone"), "{e}");
    assert!(
        !f.asked().iter().any(|p| p.contains("pdc_") || p.contains("/issues/")),
        "nothing more read: {:?}",
        f.asked()
    );

    // A DM is in no zone.
    let mut f = control();
    f.answers.insert(agent_messages(ROOM), vec![messages(room("dm_1", None, None), vec![], vec![])]);
    assert!(gather(&f, &ask(), NOW).await.is_err());

    // Nor is a digest of another zone, or of none.
    let mut f = control();
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["zone"] = json!("team:other");
    assert!(gather(&f, &ask(), NOW).await.unwrap_err().contains("not this character's"));
    let mut f = control();
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["zone"] = Value::Null;
    assert!(gather(&f, &ask(), NOW).await.unwrap_err().contains("no zone"));
}

/// A person's personal home staff room, as control lists it (Arugula
/// #1909): its project reads `personal`, never a `prj_…`.
fn personal_home(staff: bool) -> Value {
    json!({
        "id": "dm_home", "kind": "dm", "team": null, "name": "Chief of staff · Personal", "target": null,
        "project": PERSONAL_HOME, "with": null, "last": 43, "last_mention": null, "powers": ["threads.read"],
        "writable": true, "staff": staff,
    })
}

/// Control for a call in an account zone's personal home (Arugula #2083).
fn personal_call(staff: bool) -> (Fake, PackAsk) {
    let mut f = control();
    f.answers.insert(agent_messages("dm_home"), vec![messages(personal_home(staff), vec![], vec![])]);
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["zone"] = json!("account:acct_aaron");
    let ask = PackAsk { zone: "account:acct_aaron".into(), room: "dm_home".into(), ..ask() };
    (f, ask)
}

#[tokio::test]
async fn a_call_in_the_personal_home_gets_a_pack() {
    let (f, ask) = personal_call(true);
    let p = gather(&f, &ask, NOW).await.unwrap();
    assert!(p.prefix.contains("Copy for pricing"), "{}", p.prefix);

    // Only its staff room, only in its owner's own zone: never another
    // account's, nor a team's.
    let (f, ask) = personal_call(false);
    assert!(gather(&f, &ask, NOW).await.unwrap_err().contains("isn't in this character's zone"));
    let (mut f, ask) = personal_call(true);
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["zone"] = json!(ZONE);
    assert!(gather(&f, &PackAsk { zone: ZONE.into(), ..ask }, NOW).await.is_err());
    let (mut f, ask) = personal_call(true);
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["zone"] = json!("account:acct_jake");
    let theirs = PackAsk { zone: "account:acct_jake".into(), ..ask };
    assert!(gather(&f, &theirs, NOW).await.unwrap_err().contains("isn't in this character's zone"));
}

/// [`personal_call`], with the personal home as the chief of staff's staff
/// room, its notes Doc pinned there (Arugula #2087).
fn personal_notes(staff: bool) -> (Fake, PackAsk) {
    let (mut f, ask) = personal_call(staff);
    let mut home = personal_home(staff);
    home["lead"] = json!({ "machine": "m1", "machine_name": "dust", "session": SESSION });
    f.answers.insert(AGENT_ROOMS.into(), vec![json!({ "rooms": [home], "reach": [] })]);
    let pins = f.answers[&agent_messages("ob_staff")][0]["pins"].clone();
    f.answers.get_mut(&agent_messages("dm_home")).unwrap()[0]["pins"] = pins;
    (f, ask)
}

#[tokio::test]
async fn a_personal_chief_of_staffs_notes_are_read_from_its_home() {
    let (f, ask) = personal_notes(true);
    let p = gather(&f, &ask, NOW).await.unwrap();
    assert!(p.prefix.contains("### Open items\n- Ask the Site lead"), "{}", p.prefix);
    let docs: Vec<String> = f.asked().into_iter().filter(|p| p.contains("pdc_")).collect();
    assert_eq!(docs, [agent_project_doc(HOME, "pdc_notes1")]);

    // Made from another of its owner's personal projects: read there.
    let (mut f, ask) = personal_notes(true);
    let notes = f.answers.remove(&agent_project_doc(HOME, "pdc_notes1")).unwrap();
    f.answers.insert(agent_project_doc(SITE, "pdc_notes1"), notes);
    let p = gather(&f, &ask, NOW).await.unwrap();
    assert!(p.prefix.contains("### Open items\n- Ask the Site lead"), "{}", p.prefix);

    // In no project of the zone: none read, and nothing outside it asked.
    let (mut f, ask) = personal_notes(true);
    f.answers.remove(&agent_project_doc(HOME, "pdc_notes1"));
    let p = gather(&f, &ask, NOW).await.unwrap();
    assert!(p.prefix.contains("## Your notes\n\nNone read ("), "{}", p.prefix);
    assert!(f.asked().iter().filter(|p| p.contains("pdc_")).all(|p| p.contains(HOME) || p.contains(SITE)));
}

#[tokio::test]
async fn a_personal_home_gives_notes_only_in_its_owners_zone() {
    // Not a staff room: not this character's.
    let (mut f, ask) = personal_notes(false);
    let staff = &mut f.answers.get_mut(&agent_messages("dm_home")).unwrap()[0]["room"]["staff"];
    *staff = json!(true);
    let p = gather(&f, &ask, NOW).await.unwrap();
    assert!(p.prefix.contains("## Your notes\n\nNone read (no staff room of this character's)."), "{}", p.prefix);

    // A team chief of staff never takes a personal home's notes.
    let (mut f, ask) = personal_notes(true);
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["zone"] = json!(ZONE);
    let p = gather(&f, &PackAsk { zone: ZONE.into(), room: ROOM.into(), ..ask }, NOW).await.unwrap();
    assert!(p.prefix.contains("## Your notes\n\nNone read (no staff room of this character's)."), "{}", p.prefix);
    assert!(!f.asked().iter().any(|p| p.contains("pdc_")));
}

#[tokio::test]
async fn notes_from_a_home_outside_the_zone_are_left_out() {
    let mut f = control();
    let home = &mut f.answers.get_mut(&agent_messages("ob_staff")).unwrap()[0];
    home["room"]["project"] = json!(ELSEWHERE);
    let p = pack(&f).await;
    assert!(p.prefix.contains("## Your notes\n\nNone read (its home isn't in this character's zone)."), "{}", p.prefix);
    assert!(!f.asked().iter().any(|p| p.contains("pdc_")));
}

#[tokio::test]
async fn the_notes_come_from_the_home_when_the_staff_room_has_one() {
    let mut f = control();
    let rooms = &mut f.answers.get_mut(AGENT_ROOMS).unwrap()[0];
    rooms["rooms"][0]["home"] = json!({"id": "ob_home", "name": "staff"});
    let home = f.answers[&agent_messages("ob_staff")][0].clone();
    let f = f.on(&agent_messages("ob_home"), home);
    let p = pack(&f).await;
    assert!(f.asked().iter().any(|p| p.starts_with(&agent_messages("ob_home"))), "{:?}", f.asked());
    assert!(p.prefix.contains("### Open items\n- Ask the Site lead"));
}

#[tokio::test]
async fn missing_notes_or_issue_still_make_a_pack() {
    let mut f = control();
    f.answers.remove(&agent_project_doc(HOME, "pdc_notes1"));
    f.answers.remove(&agent_issue("iss_call"));
    let p = pack(&f).await;
    assert!(p.prefix.contains("## Your notes\n\nNone read ("), "{}", p.prefix);
    assert!(p.prefix.contains("## What this thread is on\n\nNot read (couldn't read iss_call:"), "{}", p.prefix);
}

#[tokio::test]
async fn transcript_batches_deleted_and_system_posts_are_left_out() {
    let mut transcript = post(30, NOW - MIN, "Aaron", "TRANSCRIPT-LINES");
    transcript["via"] = json!("transcript");
    let mut deleted = post(31, NOW - MIN, "Jake", "DELETED-POST");
    deleted["deleted"] = json!(NOW);
    let mut f = control();
    f.answers.insert(
        agent_messages(ROOM),
        vec![messages(
            room("ob_call", Some(HOME), None),
            vec![transcript, deleted, post(32, NOW, "Jake", "kept")],
            vec![],
        )],
    );
    let p = pack(&f).await;
    assert!(!p.prefix.contains("TRANSCRIPT-LINES") && !p.prefix.contains("DELETED-POST"), "{}", p.prefix);
    assert!(p.prefix.contains("- just now · Jake: kept"));
    assert!(!p.prefix.contains("## Issue"), "no target, no part");
}

/// A zone with a lot going on: every part is cut to its budget, the
/// newest lines of the digest and thread kept, the first of the notes, and
/// the whole stays under 6k.
#[tokio::test]
async fn a_busy_zone_is_cut_to_budget() {
    let long = "word ".repeat(80);
    let items: String = (0..400).map(|i| format!("- open item {i}: {long}\n")).collect();
    let events: Vec<Value> = (0..200).map(|i| event(i, NOW - (200 - i) * MIN, HOME, &format!("#{i}"), &long)).collect();
    let posts: Vec<Value> =
        (0..20).map(|i| post(i, NOW - (20 - i) as u64 * MIN, "Jake", &format!("post {i} {long}"))).collect();
    let mut issue = issue();
    issue["body"] = json!(format!("{long}\n").repeat(200));
    let mut f = control();
    f.answers.insert(AGENT_DIGEST.into(), vec![digest(events, "d1.200.0", false)]);
    f.answers
        .insert(agent_messages(ROOM), vec![messages(room("ob_call", Some(HOME), Some("iss_call")), posts, vec![])]);
    f.answers.insert(
        agent_project_doc(HOME, "pdc_notes1"),
        vec![doc(vec![
            section("s1", "Open items", &items),
            section("s2", "Hazards", &items),
            section("s3", "Decisions", &items),
        ])],
    );
    f.answers.insert(agent_issue("iss_call"), vec![issue]);
    let p = pack(&f).await;

    assert!(p.tokens <= PACK_MAX_TOKENS, "{} tokens", p.tokens);
    let budget = |name| match name {
        "persona" => BUDGETS.persona,
        "people" => BUDGETS.people,
        "notes" => BUDGETS.notes.iter().sum::<u32>() + 20,
        "digest" => BUDGETS.digest,
        "thread" => BUDGETS.thread,
        _ => BUDGETS.target,
    };
    for part in &p.parts {
        assert!(part.tokens <= budget(part.name), "{part:?}");
        if ["notes", "digest", "thread", "target"].contains(&part.name) {
            assert!(part.cut > 0, "{part:?} was cut");
        }
    }
    let s = &p.prefix;
    assert!(s.contains("- open item 0: "), "the first notes kept");
    assert!(!s.contains("- open item 399: "));
    assert!(s.contains("more left out."));
    assert!(s.contains("[Arugula] issue.opened #199 "), "the newest event kept");
    assert!(!s.contains("[Arugula] issue.opened #0 "));
    assert!(s.contains("earlier left out."));
    assert!(s.contains("post 19 ") && !s.contains("post 0 "));
}

#[test]
fn the_budgets_are_under_the_most() {
    let b = BUDGETS;
    let sum = b.persona + b.people + b.notes.iter().sum::<u32>() + b.digest + b.thread + b.target;
    assert!(sum <= PACK_MAX_TOKENS, "{sum}");
    let t = arugula_proto::characters::cos();
    assert!(tokens(&persona(t, "Aaron Biller")) <= b.persona, "{}", tokens(&persona(t, "Aaron Biller")));
}

#[test]
fn a_leads_budgets_are_under_the_most() {
    let b = LEAD_BUDGETS;
    let sum = b.persona + b.people + b.notes.iter().sum::<u32>() + b.digest + b.thread + b.target;
    assert!(sum <= PACK_MAX_TOKENS, "{sum}");
    assert!(b.target > BUDGETS.target && b.notes == [0, 0, 0]);
    let p = lead_persona(&lead_ask(), "Aaron Biller", Some("Voice calls with agents and their boards"));
    assert!(tokens(&p) <= b.persona, "{}", tokens(&p));
}

#[test]
fn tokens_err_high() {
    assert_eq!(tokens(""), 0);
    assert_eq!(tokens("abcdefg"), 2);
    // Four characters a token is English's usual: never under that.
    let s = "The quick brown fox jumps over the lazy dog. ".repeat(10);
    assert!(tokens(&s) >= u32::try_from(s.len() / 4).unwrap());
}

#[test]
fn the_owner_is_named_from_the_notes_when_not_on_the_call() {
    let t = arugula_proto::characters::cos();
    assert_eq!(owner_of_notes(t, "Chief of staff notes · Aaron Biller").as_deref(), Some("Aaron Biller"));
    assert_eq!(owner_of_notes(t, "Something else"), None);
}

#[test]
fn a_notes_doc_is_found_in_its_pin() {
    assert_eq!(doc_id("Your notes: X (pdc_ab12). Edit any").as_deref(), Some("pdc_ab12"));
    assert_eq!(doc_id("no doc here, pdc_"), None);
}

/// `calls.talk`'s quick check (Arugula #2088): two small reads, the room's
/// thread and one digest page with no events, and the same zone refusal
/// as the pack's, with nothing more read.
#[tokio::test]
async fn the_quick_check_refuses_a_call_outside_the_zone() {
    let f = control();
    check_with(&f, &ask()).await.unwrap();
    let asked = f.asked();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked.contains(&format!("{}?limit=1", agent_messages(ROOM))), "{asked:?}");
    assert!(asked.iter().any(|p| p.starts_with(&format!("{AGENT_DIGEST}?")) && p.contains("&limit=1&")), "{asked:?}");

    let mut f = control();
    f.answers.insert(
        agent_messages(ROOM),
        vec![messages(room("ob_call", Some(ELSEWHERE), Some("iss_call")), vec![], vec![])],
    );
    let e = check_with(&f, &ask()).await.unwrap_err();
    assert!(e.contains("isn't in this character's zone"), "{e}");
    let mut f = control();
    f.answers.get_mut(AGENT_DIGEST).unwrap()[0]["zone"] = json!("team:other");
    assert!(check_with(&f, &ask()).await.unwrap_err().contains("not this character's"));
}

pub(crate) const LEAD_ROOM: &str = "ob_vc";
pub(crate) const BOARD: &str = "brd_vc";

/// A board's lead (Arugula #2141): Aaron's `lead`, named for Voice calls,
/// on a call in its board's channel.
pub(crate) fn lead_ask() -> PackAsk {
    let mut a = ask();
    a.character = "chr_lead".into();
    a.template = arugula_proto::characters::lead();
    a.session = "Voice calls · lead".into();
    a.room = LEAD_ROOM.into();
    a.name = Some("Voice calls lead".into());
    a.board = Some(BOARD.into());
    a.people[2] = CallPerson { kind: "character".into(), id: "chr_lead".into(), name: "Voice calls lead".into() };
    a
}

/// Voice calls, in Arugula: a row in review with an open ask, one done, one
/// next, and the spike's Doc on its strip.
pub(crate) fn lead_board(project: &str) -> Value {
    let row = |id: &str, lane: &str, number: u64, title: &str, note: &str| {
        json!({ "id": id, "rev": 1, "pointer": { "kind": "none" }, "note": note, "status": "none", "lane": lane,
                "attachments": [], "live": { "state": "open", "kind": "native", "number": number, "title": title },
                "created_at": 1, "updated_at": 1 })
    };
    let mut review = row("row_1", "review", 2141, "A lead's call pack", "PR up, CI running");
    review["ask"] = json!({
        "id": "ask_1", "who": "acct_aaron", "who_name": "Aaron", "question": "Swap Chief out when the lead joins?",
        "options": ["Swap", "Refuse"], "recommend": "Swap", "asked_by": "Aaron's agent on dust", "created_at": 1,
    });
    json!({
        "board": { "id": BOARD, "project": project, "title": "Voice calls", "created_by": "a1", "created_at": 1,
                   "updated_at": 1, "goal": "Board leads on calls", "progress": { "done": 1, "total": 3, "proven": 0 } },
        "groups": [],
        "docs": [{ "id": "bdc_1", "pointer": { "kind": "doc", "id": "pdc_spike" }, "title": "Spike #2138",
                   "added_by": "a1", "created_at": 1 }],
        "zones": [{ "id": "lane_next", "rev": 0, "title": "Next", "kind": "lane", "rows": [
            review,
            row("row_2", "done", 2140, "Lead template", "merged"),
            row("row_3", "next", 2145, "Offer the lead", ""),
        ]}],
    })
}

/// Control for the lead's call: its channel, the zone's digest, its board.
/// No staff room, rooms list or notes Doc: a lead keeps none.
pub(crate) fn lead_control() -> Fake {
    Fake::new()
        .on(
            &agent_messages(LEAD_ROOM),
            messages(
                room(LEAD_ROOM, Some(HOME), Some(BOARD)),
                vec![post(28, NOW - 3 * MIN, "Aaron", "Is T3 up?")],
                vec![],
            ),
        )
        .on(
            AGENT_DIGEST,
            digest(
                vec![
                    event(10, NOW - 60 * MIN, HOME, "#2140", "Lead template"),
                    event(11, NOW - 20 * MIN, SITE, "#7", "Copy for pricing"),
                ],
                "d1.11.0",
                false,
            ),
        )
        .on(&agent_board(BOARD), lead_board(HOME))
}

#[tokio::test]
async fn a_leads_pack_is_its_board_with_its_open_asks_not_notes() {
    let f = lead_control();
    let p = gather(&f, &lead_ask(), NOW).await.unwrap();
    let s = &p.prefix;
    assert_eq!(p.title, "Voice calls lead");
    assert!(s.starts_with("# You are Voice calls lead, on a voice call"), "{s}");
    assert!(s.contains("the voice of Aaron's lead of the board Voice calls"), "{s}");
    assert!(s.contains(CALL_RULES), "{s}");
    // The board, its open asks first, its rows, and its Docs by id (#2147).
    assert!(s.contains("## Board: Voice calls\nGoal: Board leads on calls"), "{s}");
    assert!(s.contains("Docs (what one says is a doc_read away): Spike #2138 (pdc_spike)"), "{s}");
    assert!(
        s.contains(
            "Open asks (answered on their card, never by voice):\n- #2141 A lead's call pack: Swap Chief out when the lead joins? (for Aaron; Swap or Refuse; recommends Swap)\nRows:\n- [Review] #2141"
        ),
        "{s}"
    );
    assert!(s.contains("- [Done] #2140 Lead template · merged"), "{s}");
    // Its channel, and its project's digest alone.
    assert!(s.contains("- 3 min ago · Aaron: Is T3 up?"), "{s}");
    assert!(s.contains("## In your zone, the last 4 hours (Arugula)\n- 1 h ago · issue.opened #2140"), "{s}");
    assert!(!s.contains("Copy for pricing") && !s.contains("Site"), "{s}");
    // No notes: none read, none said.
    assert!(!s.contains("## Your notes"), "{s}");
    let names: Vec<&str> = p.parts.iter().map(|p| p.name).collect();
    assert_eq!(names, ["persona", "people", "target", "thread", "digest"]);
    let asked: Vec<String> = f.asked().iter().map(|p| p.split('?').next().unwrap().to_owned()).collect();
    assert_eq!(asked.len(), 3, "{asked:?}");
    for path in [agent_messages(LEAD_ROOM), AGENT_DIGEST.to_owned(), agent_board(BOARD)] {
        assert!(asked.contains(&path), "{path}: {asked:?}");
    }
    assert!(p.tokens <= PACK_MAX_TOKENS);
}

#[tokio::test]
async fn a_board_with_no_open_asks_says_so() {
    let mut b = lead_board(HOME);
    b["zones"][0]["rows"][0]["ask"] = Value::Null;
    let mut f = lead_control();
    f.answers.insert(agent_board(BOARD), vec![b]);
    let p = gather(&f, &lead_ask(), NOW).await.unwrap();
    assert!(p.prefix.contains("Open asks: none.\nRows:\n- [Review] #2141"), "{}", p.prefix);
}

/// A lead knows its board, so its pack is one read's time: the thread, the
/// digest and the board at once. Chief's is three.
#[tokio::test(start_paused = true)]
async fn a_leads_pack_takes_one_reads_time() {
    let read = std::time::Duration::from_millis(400);
    let f = Fake { delay: read, ..lead_control() };
    let start = tokio::time::Instant::now();
    gather(&f, &lead_ask(), NOW).await.unwrap();
    assert_eq!(start.elapsed(), read, "{:?}", f.asked());
}

#[tokio::test]
async fn a_leads_board_outside_the_zone_is_left_out() {
    let mut f = lead_control();
    f.answers.insert(agent_board(BOARD), vec![lead_board(ELSEWHERE)]);
    let p = gather(&f, &lead_ask(), NOW).await.unwrap();
    assert!(p.prefix.contains("Not read (board brd_vc isn't in this character's zone)"), "{}", p.prefix);
    assert!(!p.prefix.contains("Swap Chief out"), "{}", p.prefix);
}

#[tokio::test]
async fn a_lead_on_another_thread_reads_that_threads_target() {
    let mut f = lead_control();
    f.answers.insert(
        agent_messages(LEAD_ROOM),
        vec![messages(room(LEAD_ROOM, Some(HOME), Some("iss_call")), vec![], vec![])],
    );
    let f = f.on(&agent_issue("iss_call"), issue());
    let p = gather(&f, &lead_ask(), NOW).await.unwrap();
    assert!(p.prefix.contains("## Issue #2104: Pricing page (open)"), "{}", p.prefix);
    assert!(!p.prefix.contains("## Board: Voice calls"), "{}", p.prefix);
}

#[tokio::test]
async fn a_lead_on_a_call_outside_the_zone_gets_no_pack() {
    let mut f = lead_control();
    f.answers.insert(
        agent_messages(LEAD_ROOM),
        vec![messages(room(LEAD_ROOM, Some(ELSEWHERE), Some(BOARD)), vec![], vec![])],
    );
    let e = gather(&f, &lead_ask(), NOW).await.unwrap_err();
    assert_eq!(e, "the call's room ob_vc isn't in this character's zone");
}

/// Chief's pack is as it was (Arugula #2141): on a board's channel it
/// still reads its notes, and shows the rows with no asks.
#[tokio::test]
async fn a_chief_of_staffs_board_pack_is_unchanged() {
    let mut f = control();
    f.answers.insert(agent_messages(ROOM), vec![messages(room(LEAD_ROOM, Some(HOME), Some(BOARD)), vec![], vec![])]);
    let f = f.on(&agent_board(BOARD), lead_board(HOME));
    let p = pack(&f).await;
    let s = &p.prefix;
    assert!(s.starts_with("# You are Chief of staff, on a voice call"), "{s}");
    assert!(s.contains("### Open items\n- Ask the Site lead"), "{s}");
    assert!(s.contains("(Arugula, Site)\n- 3 h ago · [Arugula]"), "{s}");
    assert!(
        s.ends_with("Spike #2138 (pdc_spike)\n- [Review] #2141 A lead's call pack · PR up, CI running\n- [Next] #2145 Offer the lead\n- [Done] #2140 Lead template · merged"),
        "{s}"
    );
    assert!(!s.contains("Open asks") && !s.contains("Swap Chief out"), "{s}");
    let names: Vec<&str> = p.parts.iter().map(|p| p.name).collect();
    assert_eq!(names, ["persona", "people", "notes", "digest", "thread", "target"]);
    assert_eq!(f.asked().len(), 6, "{:?}", f.asked());
}

#[tokio::test]
async fn the_vocab_is_the_calls_own_names_most_wanted_first() {
    // Arugula #2149: the room's project, its issue, the digest freshest
    // first, then the zone's other project.
    let p = pack(&control()).await;
    assert_eq!(p.vocab, ["Arugula", "Pricing page", "Copy for pricing", "Old thing", "Site"]);
}

/// Aaron's polish call of 2026-12-11 (Feedback #127): in the Freight
/// gantries board's channel, Whisper heard "Franky Entries".
#[test]
fn a_boards_vocab_has_its_names_repos_and_rows_once() {
    let row = |lane: &str, repo: Option<&str>, number: u64, title: &str| {
        json!({ "id": format!("row_{number}"), "rev": 1, "pointer": { "kind": "none" }, "note": "", "status": "none",
                "lane": lane, "attachments": [], "created_at": 1, "updated_at": 1,
                "live": { "state": "open", "kind": if repo.is_some() { "issue" } else { "native" }, "repo": repo,
                          "number": number, "title": title } })
    };
    let board = json!({
        "board": { "id": "brd_fg", "project": "prj_fm", "title": "Freight gantries", "created_by": "a1", "created_at": 1,
                   "updated_at": 1, "goal": "", "progress": { "done": 1, "total": 3, "proven": 0 } },
        "groups": [],
        "docs": [{ "id": "bdc_1", "pointer": { "kind": "doc", "id": "pdc_k" }, "title": "Freight gantries · kitbash shortlist",
                   "added_by": "a1", "created_at": 1 }],
        "zones": [{ "id": "lane_next", "rev": 0, "title": "Next", "kind": "lane", "rows": [
            row("done", Some("alecraso/freight-gantries"), 20, "Freight gantries: gantry drill"),
            row("next", None, 28, "Freight gantries: loader tiers (express/turbo belts)"),
            row("next", None, 24, "Freight gantries: `find_stop_rail` picks a rail with no stop past a joint"),
        ]}],
    });
    let digest = json!({
        "events": [
            event(10, NOW - 60 * MIN, "prj_fm", "alecraso/bradbury#248", "bradbury: three zones"),
            event(11, NOW - 5 * MIN, "prj_fm", "alecraso/bradbury#253", "Bradbury: scorch and glacier pockets"),
        ],
        "next": "d1", "more": false, "zone": ZONE,
        "projects": [{"id": "prj_fm", "name": "Factorio mods"}, {"id": HOME, "name": "Arugula"}],
    });
    let read = Read {
        room: Some(
            serde_json::from_value(messages(room("ob_fg", Some("prj_fm"), Some("brd_fg")), vec![], vec![])).unwrap(),
        ),
        digest: Some(serde_json::from_value(digest).unwrap()),
        notes: Err("none".into()),
        target: Target::Board(Box::new(serde_json::from_value(board).unwrap())),
    };
    assert_eq!(
        vocab(&read, &["prj_fm", HOME]),
        [
            "Factorio mods",
            "Freight gantries",
            "Bradbury",
            "loader tiers",
            "express/turbo belts",
            "find_stop_rail picks a rail with",
            "scorch and glacier pockets",
            "three zones",
            "kitbash shortlist",
            "gantry drill",
            "Arugula",
        ],
        "the repo `freight-gantries` is the board's name; `bradbury` is written as its issue's title has it"
    );
}

#[test]
fn a_vocab_is_at_most_its_most() {
    let titles: Vec<Value> =
        (0..100).map(|n| event(n, NOW - n * MIN, HOME, &format!("#{n}"), &format!("Thing number {n}"))).collect();
    let read = Read {
        room: None,
        digest: Some(serde_json::from_value(digest(titles, "d1", false)).unwrap()),
        notes: Err("none".into()),
        target: Target::None,
    };
    let v = vocab(&read, &[HOME, SITE]);
    assert_eq!(v.len(), VOCAB_MAX);
    assert_eq!(v[..2], ["Thing number 0", "Thing number 1"], "freshest first");
}
