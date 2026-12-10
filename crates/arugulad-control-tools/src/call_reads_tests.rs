//! A call's talker's reads on demand (Arugula #2005): each read, as the
//! talker, inside its zone, one at a time, in time and in budget.

use std::sync::Arc;

use arugula_control_wire::chat::agent_messages;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::*;
use crate::call_pack::tests::{
    ELSEWHERE, Fake, HOME, MIN, NOW, ROOM, ask, control, digest as digest_page, doc, event, issue, messages, notes_doc,
    post, room, section,
};

const JOINED: u64 = NOW - 10 * MIN;

fn talker() -> Talker {
    Talker::new(ask(), JOINED)
}

fn read(tool: &str, args: Value) -> ReadAsk {
    ReadAsk { id: "r1".into(), tool: tool.into(), args }
}

async fn text(f: &Fake, tool: &str, args: Value) -> String {
    let done = talker().answer_with(f, read(tool, args), NOW).await;
    assert!(done.ok, "{done:?}");
    assert_eq!((done.kind.as_str(), done.id.as_str()), (READ_DONE, "r1"));
    let t = done.text.unwrap();
    assert_eq!(done.tokens, Some(tokens(&t)));
    assert!(tokens(&t) <= READ_MAX_TOKENS, "{t}");
    t
}

async fn refused(f: &Fake, tool: &str, args: Value) -> String {
    let done = talker().answer_with(f, read(tool, args), NOW).await;
    assert!(!done.ok && done.text.is_none(), "{done:?}");
    done.error.unwrap()
}

fn board(project: &str, rows: usize) -> Value {
    let rows: Vec<Value> = (0..rows)
        .map(|i| {
            json!({ "id": format!("row_{i}"), "rev": 1, "pointer": { "kind": "none" }, "note": format!("note {i} {}", "word ".repeat(20)),
                    "status": "none", "lane": if i == 0 { "doing" } else { "next" }, "attachments": [],
                    "live": { "state": "open", "kind": "native", "number": 2100 + i, "title": format!("Row {i}") },
                    "created_at": 1, "updated_at": 1 })
        })
        .collect();
    json!({
        "board": { "id": "brd_voice", "project": project, "title": "Voice calls with agents", "created_by": "a1",
                   "created_at": 1, "updated_at": 1, "goal": "People call from any thread",
                   "progress": { "done": 0, "total": rows.len(), "proven": 0 } },
        "groups": [],
        "zones": [{ "id": "lane_next", "rev": 0, "title": "Next", "kind": "lane", "rows": rows }],
    })
}

fn boards(project: &str) -> Value {
    json!({ "project": project, "boards": [
        { "id": "brd_other", "project": project, "title": "Launch", "created_by": "a1", "created_at": 1, "updated_at": 1 },
        { "id": "brd_voice", "project": project, "title": "Voice calls with agents", "created_by": "a1", "created_at": 1, "updated_at": 1 },
    ]})
}

fn forge(kind: &str) -> Value {
    json!({
        "id": "fi_3376", "repo": "arugula-salad/arugula", "number": 3376, "kind": kind, "state": "open",
        "title": "doc read: a Doc's markdown", "labels": ["voice"], "author": "alecraso", "assignees": [],
        "reviewers": [], "draft": false, "merge_state": null, "head_ref": "ladder/issue-2005", "head_sha": "abc",
        "base_ref": "main", "created_at": 1, "updated_at": 2, "queued": true, "queued_since": 1, "left_queue": null,
    })
}

fn check(name: &str, status: &str, conclusion: Option<&str>) -> Value {
    json!({ "kind": "check_run", "name": name, "status": status, "conclusion": conclusion, "url": null, "updated_at": 1 })
}

#[test]
fn the_worker_is_told_each_read_as_a_tool() {
    let t = tools();
    let names: Vec<&str> = t.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["digest_since_join", "notes", "board_read", "forge_read", "read_thread", "doc_read"]);
    for tool in t.as_array().unwrap() {
        let schema = &tool["input_schema"];
        assert_eq!(schema["type"], "object", "{tool}");
        for r in schema["required"].as_array().unwrap() {
            assert!(schema["properties"].get(r.as_str().unwrap()).is_some(), "{tool}");
        }
        assert!(tool["description"].as_str().unwrap().len() <= 120, "short, for a quick prompt: {tool}");
    }
}

#[test]
fn the_pipes_messages_read() {
    let ask: ReadAsk = serde_json::from_str(
        r#"{"type": "talker.read", "id": "r7", "tool": "board_read", "args": {"board": "brd_1"}}"#,
    )
    .unwrap();
    assert_eq!(ask, ReadAsk { id: "r7".into(), tool: "board_read".into(), args: json!({ "board": "brd_1" }) });
    let none: ReadAsk = serde_json::from_str(r#"{"type": "talker.read", "id": "r8", "tool": "notes"}"#).unwrap();
    assert_eq!(none.args, Value::Null);
    let done = serde_json::to_value(ReadDone::ok("r7", "Hi".into())).unwrap();
    assert_eq!(done, json!({ "type": "talker.read.done", "id": "r7", "ok": true, "text": "Hi", "tokens": 1 }));
    let failed = serde_json::to_value(ReadDone::failed("r8", "no".into())).unwrap();
    assert_eq!(failed, json!({ "type": "talker.read.done", "id": "r8", "ok": false, "error": "no" }));
}

#[tokio::test]
async fn the_digest_since_the_talker_joined() {
    let f = Fake::new().on(
        AGENT_DIGEST,
        crate::call_pack::tests::digest(vec![event(12, NOW - 5 * MIN, HOME, "#2105", "Found a bug")], "d1.12.0", false),
    );
    let t = text(&f, "digest_since_join", json!({})).await;
    assert!(t.starts_with("## In your zone, since you joined (Arugula, Site)"), "{t}");
    assert!(t.contains("5 min ago · [Arugula] issue.opened #2105 \"Found a bug\" by jake"), "{t}");
    let asked = f.asked();
    let q = asked.iter().find(|p| p.starts_with(AGENT_DIGEST)).unwrap();
    assert!(
        q.contains(&format!("since={JOINED}")) && q.contains("scope=zone") && q.contains("project=prj_home"),
        "{q}"
    );
}

#[tokio::test]
async fn the_notes_as_they_are_now_never_a_place() {
    let t = text(&control(), "notes", json!({})).await;
    assert!(t.contains("### Open items\n- Ask the Site lead about the pricing page copy"), "{t}");
    assert!(t.contains("### Decisions\n- 2026-12-04: ship pricing Thursday"), "{t}");
    assert!(!t.contains("SECRET-PLACE") && !t.contains("WATCH-LINE"), "{t}");
}

#[tokio::test]
async fn a_board_by_its_title_or_id() {
    let f = control().on(&agent_project_boards(HOME), boards(HOME)).on(&agent_board("brd_voice"), board(HOME, 3));
    let t = text(&f, "board_read", json!({ "board": "voice calls" })).await;
    assert!(t.starts_with("## Board: Voice calls with agents\nGoal: People call from any thread"), "{t}");
    assert!(t.contains("- [Doing] #2100 Row 0 · note 0"), "{t}");
    let t = text(&f, "board_read", json!({ "board": "brd_voice" })).await;
    assert!(t.contains("- [Next] #2102 Row 2"), "{t}");

    let e = refused(&f, "board_read", json!({ "board": "Nope" })).await;
    assert_eq!(e, "no board called Nope in this project");
    let e = refused(&f, "board_read", json!({})).await;
    assert_eq!(e, "board_read needs board");
}

#[tokio::test]
async fn a_big_board_is_cut_to_the_reads_budget() {
    let f = control().on(&agent_board("brd_voice"), board(HOME, 200));
    let t = text(&f, "board_read", json!({ "board": "brd_voice" })).await;
    assert!(t.contains("more left out."), "{t}");
}

#[tokio::test]
async fn a_board_outside_the_zone_is_refused() {
    let f = control().on(&agent_board("brd_voice"), board(ELSEWHERE, 2));
    let e = refused(&f, "board_read", json!({ "board": "brd_voice" })).await;
    assert_eq!(e, "board brd_voice isn't in this character's zone");
}

#[tokio::test]
async fn an_issue_by_its_number_or_id() {
    let f = control().on(&agent_project_issue(HOME, 2104), issue());
    let t = text(&f, "forge_read", json!({ "item": "#2104" })).await;
    assert!(t.starts_with("## Issue #2104: Pricing page (open)\nLabels: web\nShip the new pricing page."), "{t}");
    assert_eq!(text(&f, "forge_read", json!({ "item": "iss_call" })).await, t);

    let mut far = issue();
    far["project"] = json!(ELSEWHERE);
    let f = control().on(&agent_project_issue(HOME, 9), far);
    let e = refused(&f, "forge_read", json!({ "item": "9" })).await;
    assert_eq!(e, "issue #2104 isn't in this character's zone");
}

#[tokio::test]
async fn a_pr_with_its_checks_by_repo_and_number() {
    let checks = json!({ "item": "fi_3376", "head_sha": "abc", "checks": [
        check("quick", "completed", Some("success")),
        check("pr-test", "completed", Some("failure")),
        check("pr-e2e", "in_progress", None),
    ]});
    let items = json!({ "project": HOME, "items": [forge("pr")], "withheld": [] });
    let f = Fake::new()
        .on(AGENT_DIGEST, crate::call_pack::tests::digest(vec![], "d", false))
        .on(&format!("/api/projects/{HOME}/items"), items)
        .on("/api/forge/items/fi_3376", forge("pr"))
        .on("/api/forge/items/fi_3376/checks", checks);
    let t = text(&f, "forge_read", json!({ "item": "arugula-salad/arugula#3376" })).await;
    assert_eq!(
        t,
        "## PR arugula-salad/arugula#3376: doc read: a Doc's markdown (open, in the merge queue)\nBy alecraso\nLabels: voice\n\
         Checks: 1 passed, 1 failed, 1 running (failed: pr-test)\n"
    );
    let q = f.asked().into_iter().find(|p| p.contains("/items?")).unwrap();
    assert!(q.contains("repo=arugula-salad%2Farugula"), "{q}");
    assert_eq!(text(&f, "forge_read", json!({ "item": "fi_3376" })).await, t);

    let e = refused(&f, "forge_read", json!({ "item": "arugula-salad/arugula#1" })).await;
    assert_eq!(e, "arugula-salad/arugula#1 isn't among arugula-salad/arugula's latest in this project");
}

#[tokio::test]
async fn an_issue_from_the_forge_has_no_checks() {
    let f = Fake::new().on("/api/forge/items/fi_3376", forge("issue"));
    let t = text(&f, "forge_read", json!({ "item": "fi_3376" })).await;
    assert!(t.starts_with("## Issue arugula-salad/arugula#3376"), "{t}");
    assert!(!f.asked().iter().any(|p| p.ends_with("/checks")), "{:?}", f.asked());
}

#[tokio::test]
async fn the_calls_thread_or_another_in_the_zone() {
    let t = text(&control(), "read_thread", json!({})).await;
    assert!(t.starts_with("## This call's thread (issue #2104)\nTopic: Pricing page launch"), "{t}");
    assert!(t.contains("- 2 min ago · Aaron: Starting the call now"), "{t}");

    let other = messages(room("ob_site", Some(HOME), None), vec![post(4, NOW - MIN, "Jake", "Copy's in")], vec![]);
    let f = control().on(&agent_messages("ob_site"), other);
    let t = text(&f, "read_thread", json!({ "room": "ob_site", "thread": 3 })).await;
    assert!(t.starts_with("## Thread (issue #2104)") && t.contains("Jake: Copy's in"), "{t}");
    assert!(f.asked().contains(&format!("{}?limit=100&thread=3", agent_messages("ob_site"))), "{:?}", f.asked());

    let far = messages(room("ob_far", Some(ELSEWHERE), None), vec![post(1, NOW, "Eve", "secret")], vec![]);
    let f = control().on(&agent_messages("ob_far"), far);
    let e = refused(&f, "read_thread", json!({ "room": "ob_far" })).await;
    assert_eq!(e, "room ob_far isn't in this character's zone");
}

/// A room of `kind`'s, in the zone: `with` a person for a DM.
fn private_room(id: &str, kind: &str, extra: Value) -> Value {
    let mut r = room(id, Some(HOME), None);
    r["kind"] = json!(kind);
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    r
}

async fn refused_as(f: &Fake, room: &str) -> Option<Private> {
    let done = talker().answer_with(f, read("read_thread", json!({ "room": room })), NOW).await;
    assert!(!done.ok && done.text.is_none(), "{done:?}");
    assert!(!done.error.as_deref().unwrap_or_default().contains(room), "never the room: {done:?}");
    done.private
}

#[tokio::test]
async fn a_dm_a_staff_room_or_a_private_channel_is_never_read_on_a_call() {
    let person = json!({ "account": "acct_sam", "name": "Sam" });
    for (id, room, kind) in [
        (
            "dm_team",
            private_room("dm_team", "dm", json!({ "project": null, "team": "t", "with": person })),
            Private::Dm,
        ),
        (
            "dm_group",
            private_room("dm_group", "dm", json!({ "project": null, "team": "t", "others": [person, person] })),
            Private::Dm,
        ),
        ("ob_staff", private_room("ob_staff", "object", json!({ "staff": true })), Private::Staff),
        ("ch_inner", private_room("ch_inner", "channel", json!({ "private": true })), Private::Private),
    ] {
        let posts = vec![post(1, NOW, "Aaron", "the offer is 180k")];
        let f = control().on(&agent_messages(id), messages(room, posts, vec![]));
        assert_eq!(refused_as(&f, id).await, Some(kind), "{id}");
    }

    let open = private_room("ch_open", "channel", json!({}));
    let f = control().on(&agent_messages("ch_open"), messages(open, vec![post(1, NOW, "Jake", "Copy's in")], vec![]));
    assert!(text(&f, "read_thread", json!({ "room": "ch_open" })).await.contains("Jake: Copy's in"));
}

#[tokio::test]
async fn the_calls_own_dm_is_read() {
    // A call in a DM: its room is the call's, by its id or its object's.
    let dm = private_room(
        ROOM,
        "dm",
        json!({ "project": null, "team": "t", "with": { "account": "acct_jake", "name": "Jake" } }),
    );
    let f = Fake::new().on(&agent_messages(ROOM), messages(dm, vec![post(1, NOW, "Jake", "Ship it?")], vec![]));
    assert!(text(&f, "read_thread", json!({})).await.contains("Jake: Ship it?"));

    let staff = private_room("ob_mine", "object", json!({ "staff": true, "target": ROOM }));
    let f = control().on(&agent_messages("ob_mine"), messages(staff, vec![post(1, NOW, "Aaron", "Call me")], vec![]));
    assert!(text(&f, "read_thread", json!({ "room": "ob_mine" })).await.contains("Aaron: Call me"));
}

#[test]
fn a_private_refusal_names_its_kind_down_the_pipe() {
    let v = serde_json::to_value(ReadDone::private("r1", Private::Staff)).unwrap();
    assert_eq!(v["private"], "staff");
    assert_eq!(v["ok"], false);
    assert!(serde_json::to_value(ReadDone::failed("r1", "x".into())).unwrap().get("private").is_none());
}

#[tokio::test]
async fn a_doc_in_the_zone_without_its_place_sections() {
    let f = control();
    let t = text(&f, "doc_read", json!({ "doc": "pdc_notes1" })).await;
    assert!(t.starts_with("## Doc: Chief of staff notes · Aaron Biller\n### Open items\n- Ask the Site lead"), "{t}");
    assert!(t.contains("### Watches & schedules\n- wch_1"), "{t}");
    assert!(!t.contains("SECRET-PLACE") && !t.contains("### Place"), "{t}");

    let pending = doc(vec![
        section("s1", "Plan", "Do it."),
        json!({ "id": "s2", "heading": "Later", "intent": "x", "body": null, "rev": 1 }),
    ]);
    let f = control().on(&agent_project_doc(HOME, "pdc_plan"), pending);
    let t = text(&f, "doc_read", json!({ "doc": "pdc_plan" })).await;
    assert!(t.ends_with("### Plan\nDo it.\n### Later\n(not written yet)\n"), "{t}");
}

#[tokio::test]
async fn a_doc_outside_the_zone_is_never_read() {
    let f = control().on(&agent_project_doc(ELSEWHERE, "pdc_x"), notes_doc());
    let e = refused(&f, "doc_read", json!({ "doc": "pdc_x", "project": ELSEWHERE })).await;
    assert_eq!(e, "project prj_elsewhere isn't in this character's zone");
    assert!(!f.asked().iter().any(|p| p.contains("pdc_x")), "{:?}", f.asked());
    let e = refused(&f, "doc_read", json!({ "doc": "0123456789abcdef" })).await;
    assert_eq!(e, "0123456789abcdef isn't a project's Doc (pdc_…)");
}

#[tokio::test]
async fn only_the_reads_it_offers() {
    let e = refused(&control(), "board_write", json!({ "board": "brd_1" })).await;
    assert_eq!(
        e,
        "no read board_write: the talker reads only digest_since_join, notes, board_read, forge_read, read_thread, doc_read"
    );
}

#[tokio::test]
async fn the_zone_is_learned_once() {
    let f = control().on(&agent_project_doc(HOME, "pdc_a"), notes_doc());
    let t = talker();
    for _ in 0..3 {
        assert!(t.answer_with(&f, read("doc_read", json!({ "doc": "pdc_a" })), NOW).await.ok);
    }
    assert_eq!(f.asked().iter().filter(|p| p.starts_with(AGENT_DIGEST)).count(), 1, "{:?}", f.asked());
}

#[tokio::test]
async fn a_digest_from_another_zone_is_refused() {
    let mut d = crate::call_pack::tests::digest(vec![], "d", false);
    d["zone"] = json!("account:someone");
    let e = refused(&Fake::new().on(AGENT_DIGEST, d), "notes", json!({})).await;
    assert_eq!(e, "the digest read zone account:someone, not this character's (team:t)");
}

/// Control that waits to answer until it's let go.
struct Slow(Arc<Notify>);

impl Reads for Slow {
    fn get<'a>(&'a self, _path: &'a str) -> BoxFuture<'a, Result<Value, String>> {
        Box::pin(async move {
            self.0.notified().await;
            Err("let go".into())
        })
    }
}

#[tokio::test]
async fn one_read_at_a_time_and_none_past_its_time() {
    let go = Arc::new(Notify::new());
    let slow = Slow(go.clone());
    let t = Talker { timeout: Duration::from_millis(50), ..talker() };
    let first = t.answer_with(&slow, read("notes", json!({})), NOW);
    let second = async {
        tokio::task::yield_now().await;
        t.answer_with(&slow, read("notes", json!({})), NOW).await
    };
    let (first, second) = tokio::join!(first, second);
    assert_eq!(second.error.as_deref(), Some("another read is under way: one at a time"));
    // Control never answered: the first gave up at the time limit.
    assert_eq!(first.error.as_deref(), Some("it took more than 50 ms"));
    // ...and the next is let through.
    go.notify_waiters();
    let fast = t.answer_with(&control(), read("notes", json!({})), NOW).await;
    assert!(fast.ok, "{fast:?}");
}

#[test]
fn an_answer_is_never_past_the_budget() {
    let long = "word ".repeat(10_000);
    let t = cut(long);
    assert!(tokens(&t) <= READ_MAX_TOKENS);
    assert!(t.ends_with('…'));
    assert_eq!(cut("short".into()), "short");
}

#[test]
fn place_sections_are_known_by_their_heading() {
    assert!(is_place("Place") && is_place("Place · Chief of staff · prj_site") && is_place(" place "));
    assert!(!is_place("Places to visit") && !is_place("Open items"));
}

/// A transcript batch in the call's room, as the transcriber posts one.
fn transcript(seq: i64, at: u64) -> Value {
    let mut p = post(seq, at, "Call", "**Aaron:** let's start with number one");
    p["via"] = json!("transcript");
    p
}

#[tokio::test]
async fn the_calls_thread_past_its_transcript() {
    // #2124: the chief of staff posted six decisions in the call's room,
    // then a long call posted its transcript there; `read_thread {}` read
    // the newest 20, all transcript, and found nothing to answer from.
    let decisions = (1..=6)
        .map(|n| format!("{n}. Decision {n}: {} pick A or B?", "some words about it ".repeat(4)))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(decisions.chars().count() > LINE_MAX, "longer than a pack's line");
    let older: Vec<Value> = std::iter::once(post(1, NOW - 80 * MIN, "Chief of staff", &decisions))
        .chain((2..=50).map(|s| transcript(s, NOW - 80 * MIN + s as u64 * 30_000)))
        .collect();
    let newest: Vec<Value> = (51..=150).map(|s| transcript(s, NOW - 80 * MIN + s as u64 * 30_000)).collect();
    let mut first = messages(room("ob_call", Some(HOME), Some(ROOM)), newest, vec![]);
    first["more"] = json!(true);
    let second = messages(room("ob_call", Some(HOME), Some(ROOM)), older, vec![]);
    let f = Fake::new()
        .on(&agent_messages(ROOM), first)
        .on(&agent_messages(ROOM), second)
        .on(AGENT_DIGEST, digest_page(vec![], "d1.0.0", false));

    let t = text(&f, "read_thread", json!({})).await;
    assert!(t.starts_with("## This call's thread"), "{t}");
    assert!(t.contains("Chief of staff: 1. Decision 1") && t.contains("6. Decision 6"), "the whole post: {t}");
    assert!(!t.contains("let's start with number one"), "never the transcript: {t}");
    let pages: Vec<String> = f.asked().into_iter().filter(|p| p.starts_with(&agent_messages(ROOM))).collect();
    assert_eq!(
        pages,
        [format!("{}?limit=100", agent_messages(ROOM)), format!("{}?limit=100&before=51", agent_messages(ROOM))]
    );
}
