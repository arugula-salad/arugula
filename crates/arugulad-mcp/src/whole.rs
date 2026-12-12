//! Checks of the whole tool list (#232): what an agent sees is the base's
//! table with the feature crates' tools in it (`registry.rs`), so these run
//! where every feature is registered, the binary's tests
//! (`crates/arugulad/src/whole_tests.rs`), with the cargo feature
//! `whole-tests`. Each panics with what's wrong.

use super::*;
use crate::mcp::tools::STANDARD_FORMATS;

/// Every Labs flag on, or none.
fn fl(labs: bool) -> arugula_proto::flags::On {
    if labs { arugula_proto::flags::On::all() } else { arugula_proto::flags::On::none() }
}

/// `tools/list` for every scope, with and without labs, against the
/// checked-in file: names, descriptions, annotations and every input
/// schema. `ARUGULA_BLESS=1` rewrites the file after a change meant to
/// alter what agents see. The file is a Labs build's (which has the
/// forge too): a build without Labs has no golden of its own, so it
/// checks the listing in
/// `unlisted_tools_are_not_listed_without_labs_but_are_there`.
///
/// Each tool as listed is written once, under `tools`, by its name (`name
/// #2` and on for a tool listed differently somewhere, as `show`'s kinds
/// are with labs), and `listings` gives each scope's list as those keys,
/// in order. Written out per listing, the six repeated the same tools and
/// passed `scripts/check-binaries`' 1 MiB.
pub fn the_tool_list_and_each_schema_are_unchanged() {
    if !crate::lab_flags::BUILT {
        return;
    }
    let mut tools = serde_json::Map::new();
    let mut listings = serde_json::Map::new();
    for (scope_name, scope) in [("full", Scope::Full), ("read", Scope::Read), ("block", Scope::Block(1))] {
        for labs in [true, false] {
            let mut keys = Vec::new();
            for tool in list(scope, fl(labs), true) {
                let v = serde_json::to_value(&tool).unwrap();
                let key = (1..)
                    .map(|n| if n == 1 { tool.name.to_string() } else { format!("{} #{n}", tool.name) })
                    .find(|k| tools.get(k).is_none_or(|have| *have == v))
                    .unwrap();
                tools.insert(key.clone(), v);
                keys.push(Value::String(key));
            }
            listings.insert(format!("{scope_name}, labs {labs}"), Value::Array(keys));
        }
    }
    let all = serde_json::json!({ "listings": listings, "tools": tools });
    let got = serde_json::to_string_pretty(&all).unwrap() + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mcp-tool-list.json");
    if std::env::var_os("ARUGULA_BLESS").is_some() {
        std::fs::write(&path, &got).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("tests/fixtures/mcp-tool-list.json (ARUGULA_BLESS=1 writes it)");
    assert!(got == want, "the tool list changed; ARUGULA_BLESS=1 rewrites {}", path.display());
}

/// Claude Code shows an agent only the first 2048 characters of a tool's
/// description and of the server's instructions, then cuts (#606). Each
/// description in the rendered list (every scope, with and without labs)
/// and the instructions fit.
pub fn every_description_and_the_instructions_fit_the_cut() {
    const CUT: usize = 2048;
    // Over the cut today, and filed as #607: each may only shrink, to the
    // longest it is in any variant. No tool is added here.
    const OVER: [(&str, usize); 4] = [("board_write", 5046), ("list", 2961), ("forge_read", 2697), ("show", 3097)];
    let mut wrong = vec![];
    for scope in [Scope::Full, Scope::Read, Scope::Block(1)] {
        for labs in [true, false] {
            for t in list(scope, fl(labs), true) {
                let len = t.description.as_deref().unwrap_or_default().chars().count();
                let cap = OVER.iter().find(|(n, _)| *n == t.name).map_or(CUT, |(_, cap)| *cap);
                if len > cap {
                    wrong.push(format!("{}: {len} characters, at most {cap}", t.name));
                }
            }
        }
    }
    let len = crate::instructions(true, true).chars().count();
    if len > CUT {
        wrong.push(format!("the instructions: {len} characters, at most {CUT}"));
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "text past the cut is lost to an agent: {wrong:?}");
}

pub fn annotations_are_honest() {
    let all = list(Scope::Full, fl(false), true);
    assert_eq!(all.len(), 48 - no_forge());
    let ro: Vec<&str> = all
        .iter()
        .filter(|t| t.annotations.as_ref().and_then(|a| a.read_only_hint) == Some(true))
        .map(|t| t.name.as_ref())
        .collect();
    let mut want = vec![
        "read_output",
        "wait",
        "list",
        "capabilities",
        "history",
        "read_forge",
        "forge_read",
        "read_invite",
        "read_file",
        "read_cloud",
        "read_thread",
        "search_threads",
        "board_read",
        "read_run",
        "read_deploy",
        "read_session",
        "project_split",
    ];
    want.retain(|n| crate::forges::built() || !FORGE_TOOLS.contains(n));
    assert_eq!(ro, want);
    assert_eq!(list(Scope::Read, fl(false), true).len(), ro.len(), "a read token sees the read-only tools only");
    let hint = |n: &str| all.iter().find(|t| t.name == n).unwrap().annotations.clone().unwrap();
    assert_eq!(hint("close").destructive_hint, Some(true));
    // A group is as careful as its most careful kind: draft has merge.
    if crate::forges::built() {
        assert_eq!(hint("draft").destructive_hint, Some(true));
    }
    assert_eq!((hint("show").destructive_hint, hint("show").open_world_hint), (Some(false), Some(true)));
}

/// Studio apps and chant workspaces are for what a stranger doesn't
/// have: without `labs` their kinds (and the `delegate` and `doc` tools)
/// aren't listed, with it all are, and a caller who names one reaches it
/// either way.
pub fn unlisted_tools_are_not_listed_without_labs_but_are_there() {
    for scope in [Scope::Full, Scope::Read] {
        let with: Vec<String> = list(scope, fl(true), true).iter().map(|t| t.name.to_string()).collect();
        for d in all_defs().iter().filter(|d| scope == Scope::Full || d.read_only) {
            if !crate::forges::built() && FORGE_TOOLS.contains(&d.name) {
                continue;
            }
            assert!(with.contains(&d.name.to_string()), "{} isn't listed for {scope:?} with labs", d.name);
        }
    }
    // A hidden kind is filtered out of its group: not in kind's enum,
    // nor its line in the description, nor the arguments only it takes.
    for (tool, kind) in flagged_kinds() {
        assert!(!kinds_of(false, tool).contains(&kind), "{tool} kind {kind} is listed without labs");
        assert!(kinds_of(true, tool).contains(&kind), "{tool} kind {kind} isn't listed with labs");
        // Still there by its kind.
        route(tool, json!({ "kind": kind }), fl(false)).unwrap_or_else(|e| panic!("{tool} {kind}: {e}"));
        // A tool all of whose kinds are flagged (`doc`) isn't listed at all.
        let Some(t) = list(Scope::Full, fl(false), true).into_iter().find(|t| t.name == tool) else {
            assert!(defs(fl(false)).iter().all(|d| d.name != tool), "{tool}");
            continue;
        };
        let kinds = t.input_schema["properties"]["kind"]["enum"].clone();
        assert!(!kinds.as_array().unwrap().contains(&json!(kind)), "{tool}: {kinds}");
        assert!(!t.description.as_deref().unwrap().contains(&format!("\n- {kind}")), "{tool}: {kind}");
    }
    let show = list(Scope::Full, fl(false), true).into_iter().find(|t| t.name == "show").unwrap();
    for arg in ["app", "env"] {
        assert!(show.input_schema["properties"].get(arg).is_none(), "show takes {arg} without labs");
    }
    // Daemon-side Managoat was removed: its kinds, by either name, and
    // its old tools say where cloud agents went; none is listed.
    let list_tool = list(Scope::Full, fl(false), true).into_iter().find(|t| t.name == "list").unwrap();
    for (tool, kind) in [
        ("show", "managoat"),
        ("show", "fountain"),
        ("list", "managoat_agents"),
        ("list", "managoat_agent"),
        ("list", "managoat_conversations"),
        ("list", "fountain_agents"),
    ] {
        assert!(!kinds_of(true, tool).contains(&kind), "{tool} kind {kind}");
        let e = route(tool, json!({ "kind": kind }), fl(true)).err().unwrap();
        assert_eq!(e, crate::agent::defs::CLOUD_MIGRATION, "{tool} {kind}");
    }
    for old in ["open_fountain", "list_agents", "read_agent"] {
        assert!(route(old, json!({}), fl(true)).is_err(), "{old}");
    }
    for args in [
        json!({ "agent": "managoat", "prompt": "hi" }),
        json!({ "agent": "fountain", "fountain_agent": "arena", "prompt": "hi" }),
        json!({ "managoat_agent": "arena", "prompt": "hi" }),
        json!({ "recipe": "r", "on": "managoat", "prompt": "hi" }),
    ] {
        assert!(managoat_start(&args), "{args}");
    }
    assert!(!managoat_start(&json!({ "recipe": "r", "on": "here", "prompt": "hi" })));
    for (t, arg) in
        [(&show, "query"), (&show, "source"), (&show, "profile"), (&list_tool, "name"), (&list_tool, "source")]
    {
        assert!(t.input_schema["properties"].get(arg).is_none(), "{} {arg}", t.name);
    }
    let start = list(Scope::Full, fl(true), true).into_iter().find(|t| t.name == "start_agent").unwrap();
    for arg in ["managoat_agent", "on", "vault", "environment"] {
        assert!(start.input_schema["properties"].get(arg).is_none(), "start_agent {arg}");
    }
    // An error names only the kinds that are listed.
    let e = route("show", json!({ "kind": "terminal" }), fl(false)).err().unwrap();
    // (The Managoat-backed `cloud_workspace` block went in M190.)
    let named = |k: &str| e.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w == k);
    assert!(named("port") && !named("cloud_workspace") && !e.contains("managoat") && !named("workspace"), "{e}");
    let every: Vec<&str> = all_defs().iter().map(|d| d.name).collect();
    for name in THREAD_TOOLS {
        assert!(defs(fl(false)).iter().any(|d| d.name == name), "{name} is everyone's");
    }
    assert_eq!(every.len(), 49);
    assert_eq!(defs(fl(false)).len(), 48 - no_forge());
    assert_eq!(defs(fl(true)).len(), 49 - no_forge());
    assert_eq!(every.len(), defs(fl(false)).len() + 1 + no_forge(), "and delegate");
}

/// A wrong kind on a control tool (`watch` given `pr`, `issue_write` given
/// `update`) says which kinds the tool has, in one line (#1554).
pub fn a_wrong_kind_lists_the_valid_ones() {
    let e = route("watch", json!({ "kind": "pr", "pr": "o/r#1" }), fl(true)).err().unwrap();
    assert!(e.contains("no kind \"pr\"") && e.contains("create, schedule, list, cancel, types, events"), "{e}");
    let e = route("issue_write", json!({ "kind": "update" }), fl(true)).err().unwrap();
    assert!(e.contains("create, comment, edit, label, assign, close, reopen"), "{e}");
    assert!(!e.contains('\n'), "{e}");
}

/// docs/mcp-permissions.json allows the read-only tools and asks for the
/// rest, every one of them: a new tool fails this until it's listed there
/// (#114). docs.arugula.io shows the same snippet, and the site repo's
/// check-code holds it to this file. [`ALLOWED_WRITES`] are allowed too.
/// The writes the snippet allows without asking (#1216): `feedback` only
/// sends what the agent wrote to the Arugula team, and the person turns it
/// off with the machine's switch, not per call.
const ALLOWED_WRITES: &[&str] = &["feedback"];

pub fn permissions_snippet_is_every_tool() {
    const SNIPPET: &str = include_str!("../../../docs/mcp-permissions.json");
    let list = |key: &str| -> Vec<&str> {
        let at = SNIPPET
            .find(&format!("\"{key}\": ["))
            .unwrap_or_else(|| panic!("no {key} list in docs/mcp-permissions.json"));
        let body = &SNIPPET[at..];
        let body = &body[..body.find(']').unwrap()];
        body.split('"')
            .filter_map(|s| s.strip_prefix("mcp__arugula__"))
            .filter(|n| crate::forges::built() || !FORGE_TOOLS.contains(n))
            .collect()
    };
    // The snippet lists what a stranger sees.
    let defs = defs(fl(false));
    let want = |allowed: bool| -> Vec<&str> {
        defs.iter().filter(|d| (d.read_only || ALLOWED_WRITES.contains(&d.name)) == allowed).map(|d| d.name).collect()
    };
    assert_eq!(
        list("allow"),
        want(true),
        "docs/mcp-permissions.json's allow list: the read-only tools and ALLOWED_WRITES, in defs() order"
    );
    assert_eq!(list("ask"), want(false), "docs/mcp-permissions.json's ask list: every other tool, in defs() order");
}

/// The card follows the tool list: a tool its flag leaves out, and a
/// line whose need this machine lacks, aren't on it.
pub fn the_card_lists_what_this_machine_offers() {
    let tools = |c: &[arugula_proto::api::AgentCan]| c.iter().map(|c| c.tool.clone()).collect::<Vec<_>>();
    let all = tools(&can_do(fl(true), |_| true));
    let bare = tools(&can_do(fl(false), |n| n == Needs::Nothing));
    for t in ["run", "show", "doc", "start_agent", "history"] {
        assert!(all.contains(&t.to_owned()) && bare.contains(&t.to_owned()), "{t}");
    }
    // Parts of another's line never show on their own.
    assert!(!all.contains(&"wait".to_owned()) && !all.contains(&"close".to_owned()));
    assert!(!all.contains(&"board_write".to_owned()), "board_write rides on board_read's line");
    // A flag: delegating (the agent catalog's).
    assert!(all.contains(&"delegate".to_owned()) && !bare.contains(&"delegate".to_owned()));
    // What control and its grants give.
    for t in ["cloud", "start_run", "read_thread", "issue_write", "board_read", "tracker_write"] {
        assert!(all.contains(&t.to_owned()) && !bare.contains(&t.to_owned()), "{t}");
    }
    if crate::forges::built() {
        assert!(all.contains(&"draft".to_owned()) && !bare.contains(&"draft".to_owned()));
        let signed = tools(&can_do(fl(false), |n| matches!(n, Needs::Nothing | Needs::Forge)));
        assert!(signed.contains(&"draft".to_owned()) && !signed.contains(&"cloud".to_owned()));
    }
}

/// #963: `doc` is a tool, with `new` and `fill`, and `capabilities`
/// offers it: everywhere, with no flag, since Docs left Labs (native
/// #204).
pub fn doc_is_listed_with_no_flag() {
    use arugula_proto::flags::On;
    let Some(Def { args: Args::Kinds { kinds, .. }, .. }) = defs(On::none()).into_iter().find(|d| d.name == "doc")
    else {
        panic!("doc has kinds")
    };
    assert_eq!(
        kinds.iter().map(|k| k.name).collect::<Vec<_>>(),
        ["new", "list", "open", "read", "fill", "add_section", "rename", "fences", "asset", "share", "move"]
    );
    let offers = block_offers(On::none());
    let offer = offers.iter().find(|o| o.kind == "doc").expect("capabilities offers a doc");
    assert_eq!(offer.open, "doc {kind: \"new\"}");
    // The schema carries the outline's shape.
    let tool = list(Scope::Full, On::none(), true).into_iter().find(|t| t.name == "doc").unwrap();
    let schema = Value::Object((*tool.input_schema).clone()).to_string();
    assert!(schema.contains("heading") && schema.contains("intent") && schema.contains("markdown"), "{schema}");
    // ...and the picture's: a file or its bytes.
    assert!(schema.contains("\"path\"") && schema.contains("\"data\""), "{schema}");
}

/// The thread tools (M198): agents are in conversations again
/// (aru-091), through control's platform, with no thread kept here.
const THREAD_TOOLS: [&str; 3] = ["read_thread", "search_threads", "post_thread"];

/// How many of the tools a build without the forge doesn't list.
fn no_forge() -> usize {
    if crate::forges::built() { 0 } else { FORGE_TOOLS.len() }
}

/// The kinds that aren't listed without a flag: the table's, and the
/// operations' own (`Op::FLAG`).
fn flagged_kinds() -> Vec<(&'static str, &'static str)> {
    let mut all: Vec<_> = UNLISTED.iter().map(|(t, k, _)| (*t, *k)).collect();
    for d in all_defs() {
        if let Args::Kinds { kinds, .. } = &d.args {
            all.extend(kinds.iter().filter(|k| k.flag.is_some()).map(|k| (d.name, k.name)));
        }
    }
    all
}

/// The kinds of a group a tool has, listed with `labs` or without.
fn kinds_of(labs: bool, tool: &str) -> Vec<&'static str> {
    defs(fl(labs))
        .into_iter()
        .find(|d| d.name == tool)
        .map(|d| match d.args {
            Args::Kinds { kinds, .. } => kinds.iter().map(|k| k.name).collect(),
            Args::One(_) => Vec::new(),
        })
        .unwrap_or_default()
}

/// Every tool that lists an outputSchema (the feature crates' too) has
/// an object with a summary, in standard formats.
pub fn an_output_schema_is_an_object_with_a_summary() {
    let mut with = 0;
    for tool in list(Scope::Full, fl(true), true) {
        let grouped = all_defs().into_iter().any(|d| d.name == tool.name && matches!(d.args, Args::Kinds { .. }));
        let Some(schema) = &tool.output_schema else {
            continue;
        };
        with += 1;
        assert!(!grouped, "{} answers by kind and lists an outputSchema", tool.name);
        let schema = Value::Object((**schema).clone());
        assert_eq!(schema["type"], "object", "{}", tool.name);
        assert_eq!(schema["properties"]["summary"], json!({ "type": "string" }), "{}", tool.name);
        assert!(schema["required"].as_array().unwrap().contains(&json!("summary")), "{}", tool.name);
        let mut found = vec![];
        fn formats(v: &Value, found: &mut Vec<String>) {
            match v {
                Value::Object(o) => {
                    if let Some(f) = o.get("format").and_then(Value::as_str) {
                        found.push(f.to_owned());
                    }
                    o.values().for_each(|x| formats(x, found));
                }
                Value::Array(a) => a.iter().for_each(|x| formats(x, found)),
                _ => {}
            }
        }
        formats(&schema, &mut found);
        assert!(found.iter().all(|f| STANDARD_FORMATS.contains(&f.as_str())), "{}: {found:?}", tool.name);
    }
    assert!(with >= 8, "only {with} tools list an outputSchema");
}

/// Every tool and kind there is, with every feature crate's, is placed:
/// an agent a guest stands behind may call it (`guests::TAB`) or only the
/// owner's own agents may (`guests::OWNERS`). A new one fails here until
/// it's put in one; until then, it's refused.
pub fn every_tool_and_kind_is_placed() {
    let mut missing = vec![];
    for (tool, kind) in every_tool_and_kind() {
        let in_list = |l: &[guests::Entry]| l.iter().any(|(t, k)| *t == tool && (k.is_none() || *k == kind));
        if !in_list(guests::TAB) && !in_list(guests::OWNERS) {
            missing.push(format!("{tool} {}", kind.unwrap_or("")));
        }
    }
    assert!(missing.is_empty(), "put each in guests::TAB or guests::OWNERS: {missing:?}");
}

/// An agent a guest stands behind is refused every tool and kind that acts
/// as the owner, and nothing else, from the one check `dispatch` makes
/// first; and every machine tool on a Cloud workspace.
pub fn a_guests_agent_is_refused_every_owners_tool() {
    let mut wrong = vec![];
    for (tool, kind) in every_tool_and_kind() {
        let args = kind.map_or_else(|| json!({}), |k| json!({ "kind": k }));
        let refused = guests::refusal(tool, &args, fl(true)).is_some();
        let owners = guests::OWNERS.iter().any(|(t, k)| *t == tool && (k.is_none() || *k == kind));
        if refused != owners {
            wrong.push(format!("{tool} {}: refused {refused}", kind.unwrap_or("")));
        }
    }
    assert!(wrong.is_empty(), "a guest's agent is refused exactly the owner's tools: {wrong:?}");
    for (tool, kind) in every_tool_and_kind() {
        if !crate::hosted::TOOLS.contains(&tool) {
            continue;
        }
        let mut args = json!({ "cloud_workspace": "hw_abc" });
        if let Some(k) = kind {
            args["kind"] = json!(k);
        }
        assert!(guests::refusal(tool, &args, fl(true)).is_some(), "{tool} {kind:?} on a Cloud workspace");
    }
}

/// Each renamed argument and kind (Arugula #668) is read under its new
/// name and its old one, on every tool that takes it: `session` on
/// `wait`, `session_reply`, `session_stop` and `read_session` is
/// `agent_session`; `start_run`'s `box` is `cloud_workspace`; a Cloud
/// workspace's `tab` on `wait`, `read_cloud` and `cloud` is `agent`;
/// `list` kinds `sessions` and `cloud_tabs` are `agent_sessions` and
/// `cloud_agents`. Both names with one value is that value; with two
/// values the call is refused.
pub fn old_argument_and_kind_names_are_read_as_the_new() {
    let r = |tool: &str, args: Value| route(tool, args, fl(true)).map(|(_, k, a)| (k, a));
    let cases: Vec<(&str, Value, Option<&str>, Value)> = vec![
        (
            "wait",
            json!({ "until": "done", "session": "ses_1" }),
            None,
            json!({ "until": "done", "agent_session": "ses_1" }),
        ),
        (
            "wait",
            json!({ "until": "idle", "cloud_workspace": "hw_1", "tab": "3" }),
            None,
            json!({ "until": "idle", "cloud_workspace": "hw_1", "agent_block": "3" }),
        ),
        (
            "session_reply",
            json!({ "session": "ses_1", "text": "go" }),
            None,
            json!({ "agent_session": "ses_1", "text": "go" }),
        ),
        ("session_stop", json!({ "session": "ses_1" }), None, json!({ "agent_session": "ses_1" })),
        ("read_session", json!({ "session": "ses_1" }), None, json!({ "agent_session": "ses_1" })),
        (
            "start_run",
            json!({ "project": "personal", "spec": "ci", "box": "dev" }),
            None,
            json!({ "project": "personal", "spec": "ci", "cloud_workspace": "dev" }),
        ),
        (
            "read_cloud",
            json!({ "kind": "events", "cloud_workspace": "hw_1", "tab": "3" }),
            Some("events"),
            json!({ "cloud_workspace": "hw_1", "agent_block": "3" }),
        ),
        (
            "cloud",
            json!({ "kind": "prompt", "cloud_workspace": "hw_1", "tab": "3", "text": "go" }),
            Some("prompt"),
            json!({ "cloud_workspace": "hw_1", "agent_block": "3", "text": "go" }),
        ),
        (
            "cloud",
            json!({ "kind": "open_tab", "cloud_workspace": "hw_1", "prompt": "go", "agent": "codex" }),
            Some("open_agent"),
            json!({ "cloud_workspace": "hw_1", "prompt": "go", "agent": "codex" }),
        ),
        (
            "cloud",
            json!({ "kind": "close_tab", "cloud_workspace": "hw_1", "tab": "3" }),
            Some("close_agent"),
            json!({ "cloud_workspace": "hw_1", "agent_block": "3" }),
        ),
        ("list", json!({ "kind": "sessions" }), Some("agent_sessions"), json!({})),
        (
            "list",
            json!({ "kind": "cloud_tabs", "cloud_workspace": "hw_1" }),
            Some("cloud_agents"),
            json!({ "cloud_workspace": "hw_1" }),
        ),
    ];
    for (tool, old, kind, new) in cases {
        assert_eq!(r(tool, old.clone()).unwrap(), (kind, new.clone()), "{tool} with the old name: {old}");
        let mut as_new = new.clone();
        if let Some(k) = kind {
            as_new["kind"] = json!(k);
        }
        assert_eq!(r(tool, as_new).unwrap(), (kind, new), "{tool} with the new name");
    }
    // The old and the new name together: one value is fine, two aren't.
    let (_, a) = r("wait", json!({ "until": "done", "session": "ses_1", "agent_session": "ses_1" })).unwrap();
    assert_eq!(a, json!({ "until": "done", "agent_session": "ses_1" }));
    let e = r("wait", json!({ "until": "done", "session": "ses_1", "agent_session": "ses_2" })).unwrap_err();
    assert!(e.contains("session is its old name") && e.contains("give one"), "{e}");
    let e = r("start_run", json!({ "project": "personal", "box": "a", "cloud_workspace": "b" })).unwrap_err();
    assert!(e.contains("box is its old name"), "{e}");
    // A null old name is as good as left out.
    let (_, a) = r("read_session", json!({ "session": null, "agent_session": "ses_1" })).unwrap();
    assert_eq!(a, json!({ "agent_session": "ses_1" }));
    // Parsed, the new field holds either spelling.
    for name in ["agent_session", "session"] {
        let a: WaitArgs = parse(json!({ "until": "done", name: "ses_1" })).unwrap();
        assert_eq!(a.agent_session.as_deref(), Some("ses_1"), "{name}");
    }
    for name in ["agent_block", "tab"] {
        let a: WaitArgs = parse(json!({ "until": "idle", "cloud_workspace": "hw_1", name: "3" })).unwrap();
        assert_eq!(a.agent_block.as_deref(), Some("3"), "{name}");
    }
    // agent is the program on cloud kind open_agent, and nothing else:
    // sent as a pane number, the refusal names agent_block.
    let e = r("wait", json!({ "until": "idle", "cloud_workspace": "hw_1", "agent": "3" })).unwrap_err();
    assert!(e.contains("wait has no agent") && e.contains("agent_block"), "{e}");
    let e = r("cloud", json!({ "kind": "prompt", "cloud_workspace": "hw_1", "agent": "3", "text": "go" })).unwrap_err();
    assert!(e.contains("cloud kind prompt has no agent") && e.contains("agent_block"), "{e}");
    let e = r("read_cloud", json!({ "kind": "events", "cloud_workspace": "hw_1", "agent": "3" })).unwrap_err();
    assert!(e.contains("read_cloud kind events has no agent") && e.contains("agent_block"), "{e}");
    assert!(
        r("cloud", json!({ "kind": "open_agent", "cloud_workspace": "hw_1", "prompt": "go", "agent": "claude" }))
            .is_ok()
    );
    // The tool list says only the new names.
    for d in all_defs() {
        let schema = serde_json::to_value(match &d.args {
            Args::One(s) => s(),
            Args::Kinds { kinds, default } => grouped_schema(kinds, *default),
        })
        .unwrap();
        let props = schema["properties"].as_object().cloned().unwrap_or_default();
        for (tool, old, new) in ARG_ALIASES.iter().filter(|(t, _, _)| *t == d.name) {
            assert!(!props.contains_key(*old), "{tool} lists {old}");
            assert!(props.contains_key(*new), "{tool} lists {new}");
        }
        if let Args::Kinds { kinds, .. } = &d.args {
            for (_, old, new) in KIND_ALIASES.iter().filter(|(t, _, _)| *t == d.name) {
                assert!(kinds.iter().all(|k| k.name != *old), "{} lists kind {old}", d.name);
                assert!(kinds.iter().any(|k| k.name == *new), "{} lists kind {new}", d.name);
            }
        }
    }
}

/// A recipe for an agent block on a machine (Arugula #1337) names only
/// tools such a block is listed, without Labs: each code span that is the
/// name of a tool, the machine's or a hosted session's, and each
/// "`tool` kind `kind`". Returns the tools it names.
pub fn a_recipe_names_only_a_blocks_tools(text: &str) -> Vec<String> {
    let listed = listed_names(Scope::Block(1), fl(false), true);
    let known: Vec<String> = all_defs()
        .into_iter()
        .map(|d| d.name.to_owned())
        .chain(crate::session::tools().into_iter().map(|t| t.name.into_owned()))
        .collect();
    // The odd pieces are the code spans: the recipe has no fences.
    let pieces: Vec<&str> = text.split('`').collect();
    let mut named = vec![];
    let mut wrong = vec![];
    for (i, span) in pieces.iter().enumerate().skip(1).step_by(2) {
        if !known.iter().any(|k| k == span) {
            continue;
        }
        if !listed.iter().any(|l| l == span) {
            wrong.push(span.to_string());
        }
        if pieces.get(i + 1).is_some_and(|between| between.trim().trim_start_matches('(') == "kind")
            && let Some(kind) = pieces.get(i + 2)
            && !listed.contains(&format!("{span}:{kind}"))
        {
            wrong.push(format!("{span} kind {kind}"));
        }
        if !named.contains(&span.to_string()) {
            named.push(span.to_string());
        }
    }
    assert!(wrong.is_empty(), "an agent block on a machine has no {wrong:?}");
    named
}

/// Each tool, and each kind of a grouped one, listed or not.
fn every_tool_and_kind() -> Vec<(&'static str, Option<&'static str>)> {
    let mut out = vec![];
    for d in all_defs() {
        match &d.args {
            Args::One(_) => out.push((d.name, None)),
            Args::Kinds { kinds, .. } => out.extend(kinds.iter().map(|k| (d.name, Some(k.name)))),
        }
    }
    out
}
