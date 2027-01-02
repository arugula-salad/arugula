//! A call's talker's reads on demand (Arugula #2005): each read, as the
//! talker, inside its zone, one at a time, in time and in budget.

use std::sync::Arc;

use arugula_control_wire::chat::agent_messages;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::*;
use crate::call_pack::tests::{
    BOARD, ELSEWHERE, Fake, HOME, MIN, NOW, ROOM, SITE, ask, control, digest as digest_page, doc, event, issue,
    lead_ask, lead_control, messages, notes_doc, post, room, section,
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

/// A board's lead (Arugula #2141) keeps no notes, and its `board_read`
/// needs no board.
#[test]
fn a_lead_is_told_its_reads_with_its_board_the_default() {
    let t = tools(true);
    let names: Vec<&str> = t.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["digest_since_join", "board_read", "forge_read", "read_thread", "doc_read"]);
    let board = &t[1]["input_schema"];
    assert_eq!(board["required"], json!([]));
    assert!(board["properties"]["board"]["description"].as_str().unwrap().contains("Default: the board you lead"));
}

#[tokio::test]
async fn a_leads_board_read_reads_its_own_board_when_none_is_named() {
    let f = lead_control();
    let t = Talker::new(lead_ask(), JOINED);
    let done = t.answer_with(&f, read("board_read", json!({})), NOW).await;
    assert!(done.ok, "{done:?}");
    assert!(done.text.unwrap().starts_with("## Board: Voice calls"));
    assert!(f.asked().iter().any(|p| p == &agent_board(BOARD)), "{:?}", f.asked());
    // Another board by name is still read.
    let f = lead_control().on(&agent_board("brd_voice"), board(HOME, 2));
    let done = t.answer_with(&f, read("board_read", json!({ "board": "brd_voice" })), NOW).await;
    assert!(done.text.unwrap().starts_with("## Board: Voice calls with agents"));
    // Chief still names one.
    let done = talker().answer_with(&f, read("board_read", json!({})), NOW).await;
    assert_eq!(done.error.as_deref(), Some("board_read needs board"));
}

#[test]
fn the_worker_is_told_each_read_as_a_tool() {
    let t = tools(false);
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
    let done = serde_json::to_value(ReadDone::ok("r7", "Hi".into(), None)).unwrap();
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
    assert!(t.contains("- 2 min ago · Aaron (seq 29): Starting the call now"), "{t}");

    let other = messages(room("ob_site", Some(HOME), None), vec![post(4, NOW - MIN, "Jake", "Copy's in")], vec![]);
    let f = control().on(&agent_messages("ob_site"), other);
    let t = text(&f, "read_thread", json!({ "room": "ob_site", "thread": 3 })).await;
    assert!(t.starts_with("## Thread (issue #2104)") && t.contains("Jake: Copy's in"), "{t}");
    assert!(
        f.asked().contains(&format!("{}?limit=20&without_transcript=true&thread=3", agent_messages("ob_site"))),
        "{:?}",
        f.asked()
    );

    // A room in words is this call's (#2319: on Aaron's call of Dec 16 the
    // LLM sent "this call's", and control refused the path).
    for (room, thread) in [("this call's", json!("")), ("the call", json!(null)), ("this call", json!("29"))] {
        let f = control();
        let t = text(&f, "read_thread", json!({ "room": room, "thread": thread })).await;
        assert!(t.contains("(issue #2104)"), "{room}: {t}");
        assert!(f.asked().iter().all(|p| !p.contains(' ') && !p.contains("call'")), "{room}: {:?}", f.asked());
        assert!(f.asked().iter().any(|p| p.starts_with(&agent_messages(ROOM))), "{room}: {:?}", f.asked());
    }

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
    assert!(text(&f, "read_thread", json!({ "room": "ch_open" })).await.contains("Jake (seq 1): Copy's in"));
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
    assert!(text(&f, "read_thread", json!({})).await.contains("Jake (seq 1): Ship it?"));

    let staff = private_room("ob_mine", "object", json!({ "staff": true, "target": ROOM }));
    let f = control().on(&agent_messages("ob_mine"), messages(staff, vec![post(1, NOW, "Aaron", "Call me")], vec![]));
    assert!(text(&f, "read_thread", json!({ "room": "ob_mine" })).await.contains("Aaron (seq 1): Call me"));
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
    // Not an id: a title, and the call's thread (an issue's) has no board.
    let e = refused(&f, "doc_read", json!({ "doc": "0123456789abcdef" })).await;
    assert_eq!(e, "no Doc called 0123456789abcdef on this call's board");
}

/// #2147's Doc: "Freight gantries · state for the polish call", on the
/// board's Docs strip and named only in a reply in the call's room.
const POLISH: &str = "pdc_65cf9116111ed2ba89d094c620de8f01";

/// Aaron's call of 2026-12-11 (Feedback #127): in a board's channel, whose
/// board is in Site (in the zone) and links the lead's Doc, a row's Doc and
/// a machine's Doc.
fn board_call() -> (Fake, Talker) {
    let strip = |id: &str, pointer: Value, title: &str| json!({ "id": id, "pointer": pointer, "title": title, "added_by": "a1", "created_at": 1 });
    let mut b = board(SITE, 2);
    b["board"]["id"] = json!("brd_fg");
    b["board"]["title"] = json!("Freight gantries");
    b["docs"] = json!([
        strip("bdc_1", json!({ "kind": "doc", "id": POLISH }), "Freight gantries · state for the polish call"),
        strip(
            "bdc_2",
            json!({ "kind": "machine_doc", "machine": "m1", "doc": "0123456789abcdef", "title": "Scratch" }),
            "Scratch"
        ),
        strip("bdc_3", json!({ "kind": "doc", "id": "pdc_gone" }), "Old plan"),
    ]);
    b["docs"][2]["missing"] = json!(true);
    b["zones"][0]["rows"][1]["docs"] =
        json!([strip("bdc_4", json!({ "kind": "doc", "id": "pdc_kitbash" }), "Freight gantries · kitbash shortlist")]);
    let polish = doc(vec![
        section("s1", "Questions for the call", "1. The art route\n2. What feels wrong in play"),
        section("s2", "Place", "SECRET-PLACE"),
    ]);
    let f = control()
        .on(&agent_messages("ob_fg"), messages(room("ob_fg", Some(SITE), Some("brd_fg")), vec![], vec![]))
        .on(&agent_board("brd_fg"), b)
        .on(&agent_project_doc(SITE, POLISH), polish.clone())
        .on(&agent_project_doc(SITE, "pdc_kitbash"), polish);
    let mut ask = ask();
    ask.room = "ob_fg".into();
    (f, Talker::new(ask, JOINED))
}

#[tokio::test]
async fn a_doc_id_that_is_only_its_prefix_is_never_read() {
    // The talker's call (#2147): `doc_read {"doc": "pdc_"}`, which control
    // answered "no such Doc". Now it's refused here, saying what to give.
    let (f, t) = board_call();
    for empty in ["pdc_", " pdc_ ", "pdc_…"] {
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": empty })), NOW).await;
        assert!(!done.ok, "{done:?}");
        assert!(done.error.unwrap().contains("is no Doc's id: give its id (pdc_ and 32 hex digits) or its title"));
    }
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "" })), NOW).await;
    assert_eq!(done.error.as_deref(), Some("doc_read needs doc"));
    assert!(f.asked().is_empty(), "nothing read: {:?}", f.asked());
}

#[tokio::test]
async fn a_doc_the_calls_board_links_by_its_id_or_title() {
    let (f, t) = board_call();
    // By its id alone: read in the board's project, not the character's.
    let by_id = t.answer_with(&f, read("doc_read", json!({ "doc": POLISH })), NOW).await;
    let text = by_id.text.unwrap();
    assert!(text.starts_with("## Doc: Chief of staff notes"), "{text}");
    assert!(text.contains("### Questions for the call\n1. The art route"), "{text}");
    assert!(!text.contains("SECRET-PLACE"), "{text}");
    assert!(f.asked().contains(&agent_project_doc(SITE, POLISH)), "{:?}", f.asked());
    // By its title, whole or a part of it, as Aaron says it.
    for name in ["Freight gantries · state for the polish call", "state for the polish call", "POLISH CALL"] {
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": name })), NOW).await;
        assert!(done.ok, "{name}: {done:?}");
    }
    assert_eq!(f.asked().iter().filter(|p| **p == agent_project_doc(SITE, POLISH)).count(), 4);
    // A row's Doc too.
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "kitbash shortlist" })), NOW).await;
    assert!(done.ok, "{done:?}");
    // Never a machine's, or a deleted one.
    for name in ["Scratch", "Old plan", "the art plan"] {
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": name })), NOW).await;
        assert_eq!(done.error.unwrap(), format!("no Doc called {name} on this call's board"));
    }
}

#[tokio::test]
async fn a_doc_on_a_board_outside_the_zone_is_never_read() {
    let (_, t) = board_call();
    let mut b = board(ELSEWHERE, 1);
    b["docs"] = json!([{ "id": "bdc_1", "pointer": { "kind": "doc", "id": POLISH }, "title": "Polish",
                         "added_by": "a1", "created_at": 1 }]);
    let f = control()
        .on(&agent_messages("ob_fg"), messages(room("ob_fg", Some(ELSEWHERE), Some("brd_fg")), vec![], vec![]))
        .on(&agent_board("brd_fg"), b)
        .on(&agent_project_doc(ELSEWHERE, POLISH), notes_doc());
    for doc in ["Polish", POLISH] {
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": doc })), NOW).await;
        assert_eq!(done.error.unwrap(), "project prj_elsewhere isn't in this character's zone");
    }
    assert!(!f.asked().iter().any(|p| p.contains(POLISH)), "{:?}", f.asked());
}

#[tokio::test]
async fn a_title_is_looked_for_only_in_the_calls_own_project() {
    // #2063: a Doc of the same title in another project (in the zone or
    // not) is never read by its title, even when it's on a board.
    let same = "Freight gantries · state for the polish call";
    let (f, t) = board_call();
    let f = f
        .on(&agent_project_doc(HOME, "pdc_samehome"), notes_doc())
        .on(&agent_project_doc(ELSEWHERE, "pdc_sameelse"), notes_doc());
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": same })), NOW).await;
    assert!(done.ok, "{done:?}");
    let asked = f.asked();
    assert!(asked.contains(&agent_project_doc(SITE, POLISH)), "{asked:?}");
    assert!(!asked.iter().any(|p| p.contains("pdc_same")), "{asked:?}");

    // The call's board in another project than its room's: its Docs aren't
    // searched, whatever their titles.
    for project in [HOME, ELSEWHERE] {
        let mut b = board(project, 1);
        b["docs"] = json!([{ "id": "bdc_1", "pointer": { "kind": "doc", "id": "pdc_same" }, "title": same,
                             "added_by": "a1", "created_at": 1 }]);
        let f = control()
            .on(&agent_messages("ob_fg"), messages(room("ob_fg", Some(SITE), Some("brd_fg")), vec![], vec![]))
            .on(&agent_board("brd_fg"), b)
            .on(&agent_project_doc(project, "pdc_same"), notes_doc());
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": same })), NOW).await;
        assert_eq!(done.error.unwrap(), format!("no Doc called {same} on this call's board"));
        assert!(!f.asked().iter().any(|p| p.contains("pdc_same")), "{:?}", f.asked());
    }
}

#[test]
fn the_pack_names_the_boards_docs_with_their_ids() {
    let mut b = board(SITE, 2);
    b["docs"] = json!([{ "id": "bdc_1", "pointer": { "kind": "doc", "id": POLISH },
                         "title": "Freight gantries · state for the polish call", "added_by": "a1", "created_at": 1 }]);
    let b: BoardView = serde_json::from_value(b).unwrap();
    let (s, _) = target(&Target::Board(Box::new(b)), crate::call_pack::BUDGETS.target);
    assert!(
        s.contains(&format!(
            "Goal: People call from any thread\nDocs (what one says is a doc_read away): \
             Freight gantries · state for the polish call ({POLISH})\n"
        )),
        "{s}"
    );
    let none: BoardView = serde_json::from_value(board(SITE, 1)).unwrap();
    assert!(!target(&Target::Board(Box::new(none)), 1000).0.contains("Docs"));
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
    for max in [READ_MAX_TOKENS, DOC_WHOLE_MAX_TOKENS] {
        let t = cut(long.clone(), max);
        assert!(tokens(&t) <= max);
        assert!(t.ends_with('…'));
    }
    assert_eq!(cut("short".into(), READ_MAX_TOKENS), "short");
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

/// Six decisions the chief of staff posted in the call's room, as one post
/// longer than a pack's line.
fn decisions() -> String {
    let d = (1..=6)
        .map(|n| format!("{n}. Decision {n}: {} pick A or B?", "some words about it ".repeat(4)))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(d.chars().count() > LINE_MAX, "longer than a pack's line");
    d
}

/// The call's room's messages from `from` to `to`: the decisions at 1,
/// transcript batches after it.
fn call_posts(from: i64, to: i64) -> Vec<Value> {
    (from..=to)
        .map(|s| {
            let at = NOW - 80 * MIN + s as u64 * 30_000;
            if s == 1 { post(1, at, "Chief of staff", &decisions()) } else { transcript(s, at) }
        })
        .collect()
}

/// A page of the call's room, `more` older.
fn call_page(posts: Vec<Value>, more: bool, without_transcript: bool) -> Value {
    let mut m = messages(room("ob_call", Some(HOME), Some(ROOM)), posts, vec![]);
    m["more"] = json!(more);
    m["without_transcript"] = json!(without_transcript);
    m
}

#[tokio::test]
async fn the_calls_thread_past_its_transcript() {
    // #2124: the chief of staff posted six decisions in the call's room,
    // then a long call posted its transcript there; `read_thread {}` read
    // the newest 20, all transcript, and found nothing to answer from. An
    // older control (#2128) still gives the transcript: this pages past it.
    let f = Fake::new()
        .on(&agent_messages(ROOM), call_page(call_posts(131, 150), true, false))
        .on(&agent_messages(ROOM), call_page(call_posts(31, 130), true, false))
        .on(&agent_messages(ROOM), call_page(call_posts(1, 30), false, false))
        .on(AGENT_DIGEST, digest_page(vec![], "d1.0.0", false));

    let t = text(&f, "read_thread", json!({})).await;
    assert!(t.starts_with("## This call's thread"), "{t}");
    assert!(t.contains("Chief of staff (seq 1): 1. Decision 1") && t.contains("6. Decision 6"), "the whole post: {t}");
    assert!(!t.contains("let's start with number one"), "never the transcript: {t}");
    let pages: Vec<String> = f.asked().into_iter().filter(|p| p.starts_with(&agent_messages(ROOM))).collect();
    let base = agent_messages(ROOM);
    assert_eq!(
        pages,
        [
            format!("{base}?limit=20&without_transcript=true"),
            format!("{base}?limit=100&without_transcript=true&before=131"),
            format!("{base}?limit=100&without_transcript=true&before=31"),
        ]
    );
}

#[tokio::test]
async fn control_leaves_the_transcript_out() {
    // #2128: a control that knows to leaves the transcript out, so the
    // decisions come in the first page, and nothing more is asked.
    let f = Fake::new()
        .on(&agent_messages(ROOM), call_page(call_posts(1, 1), false, true))
        .on(AGENT_DIGEST, digest_page(vec![], "d1.0.0", false));

    let t = text(&f, "read_thread", json!({})).await;
    assert!(t.contains("Chief of staff (seq 1): 1. Decision 1") && t.contains("6. Decision 6"), "{t}");
    let pages: Vec<String> = f.asked().into_iter().filter(|p| p.starts_with(&agent_messages(ROOM))).collect();
    assert_eq!(pages, [format!("{}?limit=20&without_transcript=true", agent_messages(ROOM))]);
}

/// Jake's call of 2026-12-11 (#2154): the Clean-machine rehearsal kit, about
/// 110 KB, with what's asked deep inside it. Its sections are `s1` to `s40`,
/// each ~2.7 KB of steps; `s37`, "Rollback", says how to undo the install.
const KIT: &str = "pdc_fa8737ac6899745fda3b56a3cdd6c3a6";

fn filler(n: usize) -> String {
    (0..30)
        .map(|i| format!("Step {n}.{i}: check the fixture output, compare the logs, and tick the box in the sheet."))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn kit() -> Value {
    let sections: Vec<Value> = (1..=40)
        .map(|n| match n {
            37 => section(
                "s37",
                "Rollback",
                &format!(
                    "{}\n\nTo undo the install: run `arugula uninstall --keep-state`, then delete ~/Applications/Arugula.app.",
                    filler(n)
                ),
            ),
            _ => section(&format!("s{n}"), &format!("Rehearsal part {n}"), &filler(n)),
        })
        .collect();
    let mut d = doc(sections);
    d["doc"]["title"] = json!("Clean-machine rehearsal kit");
    d
}

fn kit_call() -> (Fake, Talker) {
    let (_, t) = board_call();
    let mut b = board(SITE, 2);
    b["board"]["id"] = json!("brd_fg");
    b["docs"] = json!([{ "id": "bdc_1", "pointer": { "kind": "doc", "id": KIT }, "title": "Clean-machine rehearsal kit",
                         "added_by": "a1", "created_at": 1 },
                       { "id": "bdc_2", "pointer": { "kind": "doc", "id": POLISH }, "title": "Polish",
                         "added_by": "a1", "created_at": 1 }]);
    let polish = doc(vec![section("s1", "Questions", "1. The art route"), section("s2", "Place", "SECRET-PLACE")]);
    let f = control()
        .on(&agent_messages("ob_fg"), messages(room("ob_fg", Some(SITE), Some("brd_fg")), vec![], vec![]))
        .on(&agent_board("brd_fg"), b)
        .on(&agent_project_doc(SITE, POLISH), polish)
        .on(&agent_project_doc(SITE, KIT), kit());
    (f, t)
}

#[tokio::test]
async fn a_big_doc_is_answered_from_the_section_that_answers_the_question() {
    assert!(serde_json::to_string(&kit()).unwrap().len() > 105_000, "about 110 KB");
    let (f, t) = kit_call();
    let ask = json!({ "doc": KIT, "question": "How do I undo the install on the clean machine?" });
    let done = t.answer_with(&f, read("doc_read", ask), NOW).await;
    assert!(done.ok, "{done:?}");
    let text = done.text.unwrap();
    // Within the read's budget: a few KB, never the Doc.
    assert!(done.tokens.unwrap() <= READ_MAX_TOKENS && text.len() < 4_000, "{} bytes: {text}", text.len());
    assert!(text.starts_with("## Doc: Clean-machine rehearsal kit\nSections: s1 Rehearsal part 1; s2 "), "{text}");
    assert!(text.contains("### Rollback (s37)\n"), "{text}");
    assert!(text.contains("run `arugula uninstall --keep-state`"), "the passage that answers: {text}");
    assert!(text.ends_with("Only part of it: read a section by its id for the rest.\n"), "{text}");
    // Not the Doc's opening, as #3487 read it.
    assert!(!text.contains("Step 1.0"), "{text}");
    // Within #2147's limits: read in the board's project, once.
    assert_eq!(f.asked().iter().filter(|p| **p == agent_project_doc(SITE, KIT)).count(), 1);
}

#[tokio::test]
async fn a_big_doc_gives_its_outline_then_a_section_by_id_or_heading() {
    let (f, t) = kit_call();
    // Nothing asked, or nothing in it matches: its outline and its opening
    // (#2237), never the outline alone, since the talker can't read again
    // on the same turn.
    for ask in [json!({ "doc": "rehearsal kit" }), json!({ "doc": KIT, "question": "Who brings the pizza?" })] {
        let outline = t.answer_with(&f, read("doc_read", ask), NOW).await;
        assert_eq!(outline.shape, Some(Shape::Outline));
        let text = outline.text.unwrap();
        assert!(outline.tokens.unwrap() <= READ_MAX_TOKENS, "{text}");
        assert!(text.starts_with("## Doc: Clean-machine rehearsal kit\nSections: s1 Rehearsal part 1; s2 "), "{text}");
        assert!(text.contains("\n### Rehearsal part 1 (s1)\nStep 1.0: check the fixture output"), "{text}");
        assert!(text.contains("Step 1.1:") && !text.contains("Step 2.0:"), "from its start, no gap: {text}");
        assert!(
            text.ends_with(
                "\nNothing in it matched the question: this is its opening. Read a section by its id for the rest.\n"
            ),
            "{text}"
        );
    }
    // Then the section it names, by its id or its heading.
    for section in ["s37", "S37", "Rollback", "rollback"] {
        let ask = json!({ "doc": KIT, "section": section, "question": "undo the install" });
        let done = t.answer_with(&f, read("doc_read", ask), NOW).await;
        let text = done.text.unwrap();
        assert!(done.tokens.unwrap() <= READ_MAX_TOKENS, "{text}");
        assert!(text.starts_with("## Doc: Clean-machine rehearsal kit\n### Rollback (s37)\n"), "{section}: {text}");
        assert!(text.contains("arugula uninstall --keep-state"), "{section}: {text}");
        assert!(!text.contains("Sections:") && !text.contains("Step 36."), "{section}: {text}");
    }
    // A section by id alone, from its start.
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": KIT, "section": "s2" })), NOW).await;
    let text = done.text.unwrap();
    assert!(text.starts_with("## Doc: Clean-machine rehearsal kit\n### Rehearsal part 2 (s2)\nStep 2.0:"), "{text}");
    // One it hasn't: refused, naming those it has.
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": KIT, "section": "s99" })), NOW).await;
    let e = done.error.unwrap();
    assert!(
        e.starts_with("no section s99 in Clean-machine rehearsal kit: its sections are s1 Rehearsal part 1, "),
        "{e}"
    );
}

#[tokio::test]
async fn one_huge_section_is_answered_from_its_own_heading() {
    // A Doc of one section (a pasted runbook) is split at its own headings.
    let mut body = String::new();
    for n in 1..=30 {
        let _ = write!(body, "## Part {n}\n\n{}\n\n", filler(n));
    }
    body += "## Wi-Fi\n\nThe rehearsal network is `arugula-guest`; its password is on the whiteboard.\n";
    let mut d = doc(vec![section("s1", "Runbook", &body)]);
    d["doc"]["title"] = json!("Clean-machine rehearsal kit");
    let (f, t) = board_call();
    let f = f.on(&agent_project_doc(SITE, KIT), d);
    let ask = json!({ "doc": KIT, "question": "What's the wifi network for the rehearsal?" });
    let done = t.answer_with(&f, read("doc_read", ask), NOW).await;
    let text = done.text.unwrap();
    assert!(done.tokens.unwrap() <= READ_MAX_TOKENS, "{text}");
    assert!(text.contains("## Wi-Fi\nThe rehearsal network is `arugula-guest`"), "{text}");
}

#[tokio::test]
async fn a_big_docs_read_keeps_the_calls_limits() {
    // #2147's limits hold with a question or a section: never a Doc of
    // another project, never one by a title the call's board doesn't link,
    // never a `Place`.
    let (_, t) = kit_call();
    let mut b = board(ELSEWHERE, 1);
    b["docs"] = json!([{ "id": "bdc_1", "pointer": { "kind": "doc", "id": KIT }, "title": "Rehearsal kit",
                         "added_by": "a1", "created_at": 1 }]);
    let f = control()
        .on(&agent_messages("ob_fg"), messages(room("ob_fg", Some(ELSEWHERE), Some("brd_fg")), vec![], vec![]))
        .on(&agent_board("brd_fg"), b)
        .on(&agent_project_doc(ELSEWHERE, KIT), kit());
    for args in [
        json!({ "doc": KIT, "question": "undo the install" }),
        json!({ "doc": "Rehearsal kit", "section": "s37" }),
        json!({ "doc": KIT, "project": ELSEWHERE, "section": "Rollback" }),
    ] {
        let done = t.answer_with(&f, read("doc_read", args.clone()), NOW).await;
        assert_eq!(done.error.unwrap(), "project prj_elsewhere isn't in this character's zone", "{args}");
    }
    assert!(!f.asked().iter().any(|p| p.contains(KIT)), "{:?}", f.asked());

    let (f, t) = kit_call();
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "Packing list", "question": "x" })), NOW).await;
    assert_eq!(done.error.unwrap(), "no Doc called Packing list on this call's board");
    // A `Place` section is never read, by its heading either.
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": POLISH, "section": "Place" })), NOW).await;
    assert!(done.error.unwrap().starts_with("no section place in"), "never a Place");
    let done =
        t.answer_with(&f, read("doc_read", json!({ "doc": POLISH, "question": "where is the session" })), NOW).await;
    assert!(!done.text.unwrap().contains("SECRET-PLACE"));
}

/// The call's room on Aaron's call of 2026-12-11, as control answers it:
/// a post from an earlier call's hand-off, the post the Chief's questions
/// are under, the transcript and this call's own hand-off; then the
/// threads' replies, in the order they're read.
fn staff_room() -> Fake {
    let threaded = |mut p: Value, replies: u32| {
        p["thread"] = json!({ "replies": replies, "last": NOW - 12 * MIN, "repliers": [], "following": false,
                              "read": 0, "unread": 0, "mentions": 0 });
        p
    };
    let asked = post(350, NOW - 20 * MIN, "Aaron", "Chief, anything you need from me on the AI standard?");
    let mut handed = post(
        386,
        NOW - 2 * MIN,
        "Aaron",
        "@dust/chief **From the call, not handled live**\n\n> those questions from before\n\nAsked: those questions",
    );
    handed["via"] = json!(talker_via("chr_cos"));
    let mut earlier = post(340, NOW - 30 * MIN, "Aaron", "Asked: from an earlier call");
    earlier["via"] = json!(talker_via("chr_cos"));
    let room_page = call_page(
        vec![threaded(earlier, 1), threaded(asked, 2), transcript(360, NOW - 5 * MIN), threaded(handed, 1)],
        false,
        true,
    );
    let mut question = post(
        366,
        NOW - 12 * MIN,
        "Chief of staff",
        "There are three questions. Do those sprites count as kitbash, or are they placeholders? I think kitbash.",
    );
    question["parent"] = json!(350);
    let thread_page =
        call_page(vec![post(355, NOW - 15 * MIN, "Chief of staff", "Looking into it."), question], false, true);
    Fake::new()
        .on(&agent_messages(ROOM), room_page)
        .on(&agent_messages(ROOM), thread_page)
        .on(
            &agent_messages(ROOM),
            call_page(vec![post(341, NOW - 29 * MIN, "Chief of staff", "Old answer.")], false, true),
        )
        .on(AGENT_DIGEST, digest_page(vec![], "d1.0.0", false))
}

/// Aaron's call of 2026-12-11 (Feedback #129, #2235): "let's go back to
/// those questions you had for me in the thread". `read_thread {}` read the
/// call's room, but the Chief had asked them in a reply under a post from
/// before the call, and a room's read showed no replies, nor a seq to read
/// them by. Now the newest threads' replies are under their posts, and this
/// call's own hand-offs are left out: their answers were said on the call.
#[tokio::test]
async fn the_calls_room_shows_the_replies_in_its_threads() {
    let f = staff_room();
    let t = text(&f, "read_thread", json!({})).await;
    assert!(
        t.contains(
            "- 20 min ago · Aaron (seq 350): Chief, anything you need from me on the AI standard? [2 in its thread]\n  \
             - reply 15 min ago · Chief of staff: Looking into it.\n  \
             - reply 12 min ago · Chief of staff: There are three questions. Do those sprites count as kitbash, or \
             are they placeholders? I think kitbash."
        ),
        "{t}"
    );
    assert!(t.contains("(seq 340): Asked: from an earlier call [1 in its thread]"), "{t}");
    assert!(!t.contains("seq 386") && !t.contains("those questions from before"), "not this call's own: {t}");
    let base = agent_messages(ROOM);
    let pages: Vec<String> = f.asked().into_iter().filter(|p| p.starts_with(&base)).collect();
    assert_eq!(
        pages,
        [
            format!("{base}?limit=20&without_transcript=true"),
            format!("{base}?limit=2&without_transcript=true&thread=350"),
            format!("{base}?limit=2&without_transcript=true&thread=340"),
        ]
    );
}

/// A slow control (#2112): the threads' round of reads is given up after
/// `THREADS_WAIT`, and the room is read without them.
#[tokio::test(start_paused = true)]
async fn slow_threads_are_left_shut() {
    let f = staff_room().slow(THREADS_WAIT + Duration::from_millis(300));
    let mut t = talker();
    t.timeout = Duration::from_secs(10);
    let done = t.answer_with(&f, read("read_thread", json!({})), NOW).await;
    let text = done.text.unwrap();
    assert!(
        text.contains("(seq 350): Chief, anything you need from me on the AI standard? [2 in its thread]"),
        "{text}"
    );
    assert!(!text.contains("reply"), "{text}");
}

/// #2237's Doc: Aaron's stand-up of Dec 12, about 4.4 KB (some 1,270
/// [`tokens`]), in Site, a project of the zone that isn't the staff room's.
const STANDUP: &str = "pdc_564658f83d3e1c5383ebec29a61f2a0e";

fn standup() -> Value {
    let line =
        |n: usize, what: &str| format!("- {what} {n}: the build/park list, the clean-Mac proof and Monday's go.");
    let mut d = doc(vec![
        section("s1", "Today", "> [!NOTE]\n> The onboarding fixes are all out. What's left is proof."),
        section(
            "s2",
            "Needs you",
            &format!(
                "1. **The Feedback board's list.** Reply \"go\" for the lot.\n{}",
                (0..20).map(|n| line(n, "Build or park")).collect::<Vec<_>>().join("\n")
            ),
        ),
        section(
            "s3",
            "Shipped since yesterday's stand-up",
            &(0..24).map(|n| line(n, "Shipped")).collect::<Vec<_>>().join("\n"),
        ),
        section("s4", "In flight", &(0..16).map(|n| line(n, "In flight")).collect::<Vec<_>>().join("\n")),
        section("s5", "Risks", "- Disk on dust hit 3.9 GB at about 5 AM: LAST-LINE"),
    ]);
    d["doc"]["id"] = json!(STANDUP);
    d["doc"]["project"] = json!(SITE);
    d["doc"]["title"] = json!("Stand-up · Sat 12-12");
    d
}

fn doc_list(project: &str, docs: &[(&str, &str)]) -> Value {
    let docs: Vec<Value> = docs
        .iter()
        .map(|(id, title)| {
            json!({ "id": id, "project": project, "title": title, "author": "a", "agent": null, "sections": 1,
                    "written": 1, "rev": 1, "created_at": 1, "updated_at": 2 })
        })
        .collect();
    json!({ "project": project, "docs": docs, "writer": true })
}

/// Aaron's staff room call (#2237): the staff room is in Arugula (HOME) and
/// has no board; the stand-up is in Site, and a Doc of the same title is in
/// a project outside the zone.
fn staff_call() -> (Fake, Talker) {
    staff_call_with(standup())
}

/// [`staff_call`], its stand-up `standup`.
fn staff_call_with(standup: Value) -> (Fake, Talker) {
    let f = control()
        .on(&agent_project_docs(HOME), doc_list(HOME, &[("pdc_notes1", "Chief of staff notes · Aaron Biller")]))
        .on(&agent_project_docs(SITE), doc_list(SITE, &[(STANDUP, "Stand-up · Sat 12-12")]))
        .on(&agent_project_docs(ELSEWHERE), doc_list(ELSEWHERE, &[("pdc_else", "Elsewhere plan")]))
        .on(&agent_project_doc(SITE, STANDUP), standup)
        .on(&agent_project_doc(ELSEWHERE, "pdc_else"), notes_doc());
    let mut ask = ask();
    ask.room = "ob_staff".into();
    (f, Talker::new(ask, JOINED))
}

#[tokio::test]
async fn a_staff_room_reads_a_short_zone_doc_whole_by_its_id_or_title() {
    let size =
        standup()["sections"].as_array().unwrap().iter().map(|s| s["body"].as_str().unwrap().len()).sum::<usize>();
    assert!((4_000..5_000).contains(&size), "about 4 KB: {size}");
    let (f, t) = staff_call();
    // The call's ask: the Doc's words share nothing with it, which #2154
    // answered with the outline alone, 54 tokens.
    let question = "What's the decision waiting on me?";
    for doc in [STANDUP, "Stand-up · Sat 12-12", "stand-up"] {
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": doc, "question": question })), NOW).await;
        assert!(done.ok, "{doc}: {done:?}");
        assert_eq!(done.shape, Some(Shape::Whole), "{doc}");
        let text = done.text.unwrap();
        assert!(done.tokens.unwrap() > READ_MAX_TOKENS && done.tokens.unwrap() <= DOC_WHOLE_MAX_TOKENS, "{text}");
        assert!(text.starts_with("## Doc: Stand-up · Sat 12-12\n### Today\n"), "{doc}: {text}");
        assert!(text.contains("### Needs you\n1. **The Feedback board's list.**"), "{doc}: {text}");
        assert!(text.ends_with("LAST-LINE\n"), "whole, to its last line: {text}");
    }
    let asked = f.asked();
    assert_eq!(asked.iter().filter(|p| **p == agent_project_doc(SITE, STANDUP)).count(), 3, "{asked:?}");
    // Only the zone's projects' Docs are listed, never another's.
    assert!(!asked.contains(&agent_project_docs(ELSEWHERE)), "{asked:?}");
    assert_eq!(serde_json::to_value(ReadDone::ok("r1", "x".into(), Some(Shape::Whole))).unwrap()["shape"], "whole");
}

#[tokio::test]
async fn a_doc_outside_a_staff_rooms_zone_is_a_failed_read() {
    let (f, t) = staff_call();
    // By its title: never looked for outside the zone.
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "Elsewhere plan" })), NOW).await;
    assert!(!done.ok && done.text.is_none() && done.shape.is_none(), "{done:?}");
    assert_eq!(done.error.unwrap(), "no Doc called Elsewhere plan in this character's zone");
    // By its id, with its project or without: refused, or not found.
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "pdc_else", "project": ELSEWHERE })), NOW).await;
    assert_eq!(done.error.unwrap(), "project prj_elsewhere isn't in this character's zone");
    // Not among the zone's Docs: looked for in the staff room's own project
    // alone, where control has none.
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "pdc_else" })), NOW).await;
    assert!(!done.ok && done.text.is_none(), "{done:?}");
    assert!(f.asked().contains(&agent_project_doc(HOME, "pdc_else")), "{:?}", f.asked());
    assert!(!f.asked().contains(&agent_project_doc(ELSEWHERE, "pdc_else")), "{:?}", f.asked());

    // A staff room outside the zone reads none of its Docs.
    let other = json!({ "id": "ob_staff", "kind": "object", "team": null, "name": "staff", "target": null,
                        "project": ELSEWHERE, "with": null, "last": 1, "last_mention": null, "powers": [],
                        "writable": true, "staff": true });
    let f = Fake::new()
        .on(AGENT_DIGEST, digest_page(vec![], "d", false))
        .on(&agent_messages("ob_staff"), messages(other, vec![], vec![]))
        .on(&agent_project_doc(SITE, STANDUP), standup());
    for doc in [STANDUP, "Stand-up"] {
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": doc })), NOW).await;
        assert_eq!(done.error.unwrap(), "room ob_staff isn't in this character's zone", "{doc}");
    }
    assert!(!f.asked().iter().any(|p| p.contains("/docs")), "{:?}", f.asked());
}

#[tokio::test]
async fn a_personal_home_staff_room_reads_its_owners_zone_docs() {
    // Aaron's personal home names no prj_: in his own zone alone.
    let home = json!({ "id": "ob_home", "kind": "object", "team": null, "name": "staff", "target": null,
                       "project": PERSONAL_HOME, "with": null, "last": 1, "last_mention": null, "powers": [],
                       "writable": true, "staff": true });
    let mut d = digest_page(vec![], "d", false);
    d["zone"] = json!("account:acct_aaron");
    let f = Fake::new()
        .on(AGENT_DIGEST, d)
        .on(&agent_messages("ob_home"), messages(home, vec![], vec![]))
        .on(&agent_project_docs(HOME), doc_list(HOME, &[]))
        .on(&agent_project_docs(SITE), doc_list(SITE, &[(STANDUP, "Stand-up · Sat 12-12")]))
        .on(&agent_project_doc(SITE, STANDUP), standup());
    let mine = PackAsk { room: "ob_home".into(), zone: "account:acct_aaron".into(), ..ask() };
    let t = Talker::new(mine.clone(), JOINED);
    for doc in [STANDUP, "stand-up"] {
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": doc })), NOW).await;
        assert_eq!(done.shape, Some(Shape::Whole), "{doc}: {done:?}");
    }
    // Someone else's zone: their personal home isn't this owner's.
    let jakes = PackAsk { owner: "acct_jake".into(), ..mine };
    let done = Talker::new(jakes, JOINED).answer_with(&f, read("doc_read", json!({ "doc": "stand-up" })), NOW).await;
    assert_eq!(done.error.unwrap(), "room ob_home isn't in this character's zone");
}

/// #2484's Doc: made in the team project by the chief of staff during the call.
const LAUNCH: &str = "pdc_0c6e5b7d1f2a4e3b9d8c7a6b5e4f3d2c";

#[tokio::test]
async fn a_staff_room_reads_a_team_doc_made_seconds_earlier_by_its_title_or_a_paraphrase() {
    // Feedback #162: the chief of staff made a Doc in the team project and
    // showed it on the Overview; the talker asked for it by a paraphrase,
    // then by its exact title, and both were "no Doc called".
    let title = "Launch plan: what ships Jan 5";
    let mut made = doc(vec![section("s1", "Ships", "- The Overview's new Docs strip\n- LAUNCH-LINE")]);
    made["doc"]["id"] = json!(LAUNCH);
    made["doc"]["title"] = json!(title);
    let notes = ("pdc_notes1", "Chief of staff notes · Aaron Biller");
    let f = control()
        // Listed again at each read: without it, then with it, the latest first.
        .on(&agent_project_docs(HOME), doc_list(HOME, &[notes]))
        .on(&agent_project_docs(HOME), doc_list(HOME, &[(LAUNCH, title), notes]))
        .on(&agent_project_docs(SITE), doc_list(SITE, &[(STANDUP, "Stand-up · Sat 12-12")]))
        .on(&agent_project_doc(HOME, LAUNCH), made);
    let t = Talker::new(PackAsk { room: "ob_staff".into(), ..ask() }, JOINED);
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": title })), NOW).await;
    assert_eq!(done.error.unwrap(), format!("no Doc called {title} in this character's zone"), "not made yet");
    // Seconds later: its exact title, the same with other case and
    // punctuation, and two paraphrases.
    for doc in [title, "launch plan - what ships jan 5", "the launch plan", "the plan for what we ship in January"] {
        let done = t.answer_with(&f, read("doc_read", json!({ "doc": doc })), NOW).await;
        assert_eq!(done.shape, Some(Shape::Whole), "{doc}: {done:?}");
        let text = done.text.unwrap();
        assert!(text.starts_with(&format!("## Doc: {title}\n")) && text.contains("LAUNCH-LINE"), "{doc}: {text}");
    }
    assert_eq!(f.asked().iter().filter(|p| **p == agent_project_doc(HOME, LAUNCH)).count(), 4, "{:?}", f.asked());
    // A title that shares too little with any is still not found.
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "pricing page copy review" })), NOW).await;
    assert_eq!(done.error.unwrap(), "no Doc called pricing page copy review in this character's zone");
}

#[tokio::test]
async fn a_staff_room_whose_docs_cant_be_listed_says_so() {
    // Control before #2484 had no GET for an agent's list: each answered
    // 405, and every title was "no Doc called".
    let f = control();
    let t = Talker::new(PackAsk { room: "ob_staff".into(), ..ask() }, JOINED);
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "Stand-up" })), NOW).await;
    let why = done.error.unwrap();
    assert!(why.starts_with("this character's zone's Docs couldn't be listed: "), "{why}");
}

#[test]
fn a_title_is_matched_by_its_words() {
    let d = |id: &str, title: &str| CallDoc { title: title.into(), id: id.into(), project: HOME.into() };
    let docs = [d("a", "Stand-up · Sat 12-12"), d("b", "Stand-up · Fri 12-11"), d("c", "Launch plan: what ships")];
    let found = |want: &str| titled(&docs, want).map(|d| d.id.as_str());
    assert_eq!(found("  STAND-UP   ·  fri 12-11 "), Some("b"));
    assert_eq!(found("stand-up"), Some("a"), "the first, as listed");
    assert_eq!(found("Friday's stand-up 12-11"), Some("b"), "the most words shared");
    assert_eq!(found("shipping plan"), Some("c"));
    assert_eq!(found("the plan for pricing, copy and billing"), None, "one word of four");
    assert_eq!(found(" · "), None);
}

#[tokio::test]
async fn a_board_calls_doc_reads_list_no_projects_docs() {
    // #2147's board-channel calls are as they were: the board's Docs alone.
    let (f, t) = board_call();
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "polish call" })), NOW).await;
    assert_eq!(done.shape, Some(Shape::Whole), "{done:?}");
    let done = t.answer_with(&f, read("doc_read", json!({ "doc": "Stand-up" })), NOW).await;
    assert_eq!(done.error.unwrap(), "no Doc called Stand-up on this call's board");
    assert!(!f.asked().iter().any(|p| p.ends_with("/docs")), "{:?}", f.asked());
}

#[tokio::test]
async fn a_big_doc_that_shares_no_word_with_the_question_gives_its_opening() {
    // #2237's 54 tokens: a stand-up past the whole Doc's budget, asked
    // "What's the decision waiting on me?", which none of its words match.
    // The outline alone was "ok" and answered nothing; its opening is the
    // part that answers ("Needs you").
    let mut big = standup();
    let more =
        (0..60).map(|n| format!("- Shipped {n}: one more line of what merged and went out.")).collect::<Vec<_>>();
    big["sections"][2]["body"] = json!(more.join("\n"));
    let (f, t) = staff_call_with(big);
    let done = t
        .answer_with(
            &f,
            read("doc_read", json!({ "doc": STANDUP, "question": "What's the decision waiting on me?" })),
            NOW,
        )
        .await;
    assert!(done.ok, "{done:?}");
    assert_eq!(done.shape, Some(Shape::Outline));
    let text = done.text.unwrap();
    assert!(done.tokens.unwrap() > 54 * 4 && done.tokens.unwrap() <= READ_MAX_TOKENS, "{text}");
    assert!(text.starts_with("## Doc: Stand-up · Sat 12-12\nSections: s1 Today; s2 Needs you; "), "{text}");
    assert!(text.contains("### Today (s1)\n> [!NOTE]"), "{text}");
    assert!(text.contains("### Needs you (s2)\n1. **The Feedback board's list.** Reply \"go\" for the lot."), "{text}");
    assert!(!text.contains("LAST-LINE"), "{text}");
    assert!(text.ends_with("this is its opening. Read a section by its id for the rest.\n"), "{text}");
}

#[test]
fn a_stop_word_with_an_apostrophe_is_never_a_match() {
    // "What's" became "what'" before STOP was looked at, so it matched any
    // "What's" in the Doc: #2237's question then "matched" one line.
    assert_eq!(terms(Some("What's the decision waiting on me? It's there's")), ["decision", "waiting"]);
}
