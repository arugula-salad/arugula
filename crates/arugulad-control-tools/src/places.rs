//! `show` kind `place` (Arugula #1496): an agent puts a pane on a place its
//! person looks at, a board or a project's Overview, through the person's
//! layout of it on the platform (`arugula_control_wire::layout`). `beside`
//! puts it next to the place's own panes, part of the conversation now;
//! `for_you` opens a tab for something waiting on them, with a row under
//! Needs you pointing at it, and never switches them there. The platform
//! keeps the rules: the agent only moves what agents opened and the person
//! hasn't touched, and a fourth agent pane in a tab closes the oldest.
//! Each tab is a split tree (Arugula #1589): a pane goes next to the one
//! `beside` names, else under the agent's own; `close` takes the agent's
//! pane off once its work is done, so the view stays the person's.

use arugula_control_wire::layout::{
    Edge, InboxFilter, Intent, LayoutChange, LayoutChanged, LayoutPrefs, NewPane, PaneKind, Place, PlaceLayout,
    REF_MAX, TITLE_MAX, agent_layout,
};
use arugula_proto::{Attention, BlockType, PaneId, PaneInfo, api::RunRequest};
use reqwest::Method;
use rmcp::handler::server::common::schema_for_type;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use crate::{
    control::CloudRefused,
    mcp::tools::{Call, Kind, Out, done},
    mux::Api,
};

pub(crate) const SHOW: Kind = Kind {
    name: "place",
    description: "A pane on a board or the Overview in the app (place), not a block here; intent beside or for_you.",
    schema: schema_for_type::<ShowPlaceArgs>,
    flag: None,
};

#[derive(Deserialize, JsonSchema)]
pub struct ShowPlaceArgs {
    /// board brd_... or overview (overview prj_... for another project).
    pub place: String,
    /// What the pane shows: doc, pr, preview, run, terminal, card, prompt (a blocked agent's permission or question, answered there), room, board, issue, inbox (their Inbox, filtered) or block (a board, file, Changes, PR or embed block here, drawn as it is here).
    pub pane: String,
    /// What it is, by pane: a Doc's id (a team's pdc_…, or one kept on this machine), OWNER/REPO#N (a PR, or an issue), a URL or port, run_..., %N (a shell, command pane, agent or block: checked), iss_... (a card), a room's id, brd_..., an Inbox filter, or the waiting pane's %N. An inbox's ref is space-separated words, or all (alone) for all of it: review_requested, checks_failed, changes_requested, mentioned, assigned, done, project:prj_..., repo:OWNER/NAME; words of a kind are alternatives, kinds all apply (review_requested repo:acme/web: reviews waiting on them, in that repo). Terminal with no ref opens a new shell for your person here; send_input types into it; they press Enter.
    #[serde(rename = "ref", default)]
    pub target: String,
    /// Its title, one line.
    pub title: String,
    /// Its state now, one line ("running · 3m", "waits for Allow"): shown while its machine is offline.
    #[serde(default)]
    pub state: Option<String>,
    /// beside (default): next to the place's own panes, for what you're discussing. for_you: a tab of its own for what waits on them (a review, a PR, a prompt), with a Needs you row; with beside naming a pane in such a tab, it joins that tab instead. Neither takes their focus. close: take your pane with this ref off, its work done. You only move what you opened and they haven't touched; a fourth pane of yours in a tab closes your oldest. Shown again, a pane updates.
    #[serde(default)]
    pub intent: Option<String>,
    /// Next to this pane, in its tab: the ref of one on the place, or its own (lanes, boards, running). Default: under your own panes, a column of yours. Where they moved a pane is theirs: don't undo it.
    #[serde(default)]
    pub beside: Option<String>,
    /// Which side of beside: right (default), bottom, left or top.
    #[serde(default)]
    pub edge: Option<String>,
    /// For a while, in place of one of the place's own panes (its name, such as boards); closing yours puts it back.
    #[serde(default)]
    pub in_place_of: Option<String>,
    /// The machine its source is on, for terminal, preview, prompt and block. Default: this one.
    #[serde(default)]
    pub machine: Option<String>,
}

/// `board brd_…`, `board:brd_…`, `brd_…`, `overview` (the current
/// project's) or `overview prj_…`, as the platform names it.
async fn place_of(c: &Call<'_>, asked: &str) -> Result<String, String> {
    let asked = asked.trim();
    let (kind, id) = match asked.split_once([' ', ':']) {
        Some((k, id)) => (k.trim(), id.trim()),
        None if asked.starts_with("brd_") => ("board", asked),
        None => (asked, ""),
    };
    let s = match (kind, id) {
        ("overview", "") => format!("overview:{}", c.current_project(None).await?),
        (k, id) => format!("{k}:{id}"),
    };
    Place::parse(&s)
        .map(|p| p.to_string())
        .ok_or_else(|| format!("place is board brd_... or overview (overview prj_...), not {asked:?}"))
}

fn kind_of(s: &str) -> Result<PaneKind, String> {
    match serde_json::from_value(json!(s.trim())) {
        Ok(PaneKind::Other) | Err(_) => Err(format!(
            "pane is doc, pr, preview, run, terminal, card, prompt, room, board, issue, inbox or block, not {s:?}"
        )),
        Ok(k) => Ok(k),
    }
}

/// An Inbox pane's ref is a filter (`all`: the whole Inbox), said back in its one form.
fn inbox_ref(s: &str) -> Result<String, String> {
    InboxFilter::parse(s).map(|f| f.to_string()).map_err(|e| format!("ref for an inbox pane is a filter: {e}"))
}

fn line(what: &str, s: &str) -> Result<String, String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match s.chars().count() {
        0 => Err(format!("{what} can't be empty")),
        n if n > TITLE_MAX => Err(format!("{what} is at most {TITLE_MAX} characters")),
        _ => Ok(s),
    }
}

/// What a block is, in an agent's words, and the pane kind that shows it as
/// itself: its `KINDS` row's `place` (none: a name for another pane is all
/// there is to suggest).
fn block_is(t: BlockType) -> (&'static str, Option<&'static str>) {
    let what = match t {
        BlockType::Terminal => "a shell",
        BlockType::Browser => "a browser block",
        BlockType::Agent => "an agent block",
        BlockType::Chat => "a chat block",
        BlockType::Editor => "an editor block",
        BlockType::Diff => "a Changes block",
        BlockType::File => "a file block",
        BlockType::Forge => "a PR or issue block",
        BlockType::Doc => "a Doc",
        BlockType::Board => "a board block",
        BlockType::TeamChat => "a team chat block",
        BlockType::Embed => "an embed block",
        _ => "another kind of block",
    };
    (what, t.spec().place)
}

/// Whether the pane or block `info` can be shown as `kind`, for the kinds whose
/// source is a pane on this machine: a terminal is a shell, a run's pane a
/// command pane (a terminal), a prompt an agent (or a terminal, whose Claude
/// Code asked), a block one whose kind a place draws as itself (#1799).
/// Else what it is, and what to show it as.
fn pane_fits(kind: PaneKind, target: &str, info: &PaneInfo) -> Result<(), String> {
    let (what, want, name) = match kind {
        PaneKind::Terminal => (info.kind == BlockType::Terminal, "a terminal", "a shell"),
        PaneKind::Run => (info.kind == BlockType::Terminal, "a run", "a command pane"),
        PaneKind::Prompt => (
            info.kind.prompted() || (info.kind == BlockType::Terminal && info.attention == Attention::NeedsInput),
            "a prompt",
            "an agent block",
        ),
        PaneKind::Block => (info.kind.spec().place == Some("block"), "a block", "a block a place draws"),
        _ => return Ok(()),
    };
    if what {
        return Ok(());
    }
    let (is, shown) = block_is(info.kind);
    let as_ = shown.map(|k| format!("show it as {k}, or ")).unwrap_or_default();
    Err(format!("{target} is {is}, not {want}: {as_}name {name}"))
}

fn a_name(kind: PaneKind) -> &'static str {
    match kind {
        PaneKind::Terminal => "terminal",
        PaneKind::Run => "run",
        PaneKind::Block => "block",
        _ => "prompt",
    }
}

/// Whether `machine` (as the pane was given) is this one.
fn on_this_machine(c: &Call<'_>, machine: Option<&str>) -> bool {
    let Some(m) = machine else { return true };
    let Some(own) = c.app().control.enrolled() else { return m == "local" };
    m == "local" || m == own.saved.cert.device || m.eq_ignore_ascii_case(&own.saved.cert.name)
}

/// The pane a terminal, run or prompt ref names, on this machine, and
/// whether it fits.
async fn check_ref(c: &Call<'_>, kind: PaneKind, target: &str) -> Result<(), String> {
    if !(kind.is_machine_pane() || kind == PaneKind::Run) || target.starts_with("run_") {
        return Ok(());
    }
    let machine = c.app().control.enrolled().map(|e| e.saved.cert.name.clone());
    let at = machine.as_deref().unwrap_or("this machine");
    let Ok(id) = target.trim_start_matches('%').parse::<PaneId>() else {
        return Err(format!("ref for a {} pane is a pane's %N on {at}, not {target:?}", a_name(kind)));
    };
    let panes = c.panes().await;
    let Some(p) = panes.iter().find(|p| p.info.id == id) else {
        return Err(format!("no pane %{id} on {at}"));
    };
    pane_fits(kind, &format!("%{id}"), &p.info)
}

/// Whether `id` is what a library Doc is called: 16 lower-case hex digits.
fn is_library_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// That this machine's library has the Doc `id`.
fn kept_doc(state: &std::path::Path, id: &str) -> Result<(), String> {
    if state.join("docs").join(id).join("meta.json").is_file() {
        return Ok(());
    }
    Err(format!("no Doc {id} is kept on this machine: doc list has them, and a team Doc is its pdc_ id"))
}

/// A new shell for the person, in a session of theirs named for the place
/// (not the agent's tab), which the agent started and so may type into.
async fn open_shell(c: &Call<'_>, place: &str) -> Result<PaneId, String> {
    let session = match place.split_once(':') {
        Some(("overview", _)) => "Overview",
        _ => "Boards",
    };
    let req = RunRequest { session: Some(session.into()), ..Default::default() };
    let pane = match c.app().mux.api(|r| Api::Run(req, r)).await {
        Some(Ok(p)) => p,
        Some(Err(e)) => return Err(e),
        None => return Err("the daemon is shutting down".into()),
    };
    c.started(pane).await;
    Ok(pane)
}

/// What a refusal says to an agent.
fn said(e: CloudRefused) -> String {
    match e {
        CloudRefused::NotJoined => "this machine hasn't joined Arugula cloud, where places live: ask your person to join it (Getting started on the web page, or `arugulad join`)".into(),
        CloudRefused::OldControl | CloudRefused::Said { status: 404 | 405, .. } => {
            "Arugula cloud doesn't take panes on places yet, or there's no such place".into()
        }
        e => e.to_string(),
    }
}

/// What a refusal of a pane of `kind` says: a cloud from before `block`
/// panes (#1799) reads one as a kind it doesn't know, and refuses it
/// naming the kinds it has, which leave `block` out.
fn said_for(kind: PaneKind, e: CloudRefused) -> String {
    match e {
        CloudRefused::Said { status: 400, ref said, .. }
            if kind == PaneKind::Block && said.contains("a pane is a") && !said.contains("block") =>
        {
            "this Arugula cloud doesn't place blocks yet: show it another way (a board by its brd_..., a PR by OWNER/REPO#N), or wait for the cloud to update".into()
        }
        e => said(e),
    }
}

fn edge_of(s: &str) -> Result<Edge, String> {
    match s.trim() {
        "" | "right" => Ok(Edge::Right),
        "bottom" | "below" => Ok(Edge::Bottom),
        "left" => Ok(Edge::Left),
        "top" | "above" => Ok(Edge::Top),
        other => Err(format!("edge is right, bottom, left or top, not {other:?}")),
    }
}

/// The pane on `l` showing `kind` and `target` (an agent knows a pane by
/// what it shows, not its `pan_` id).
fn pane_showing(l: &PlaceLayout, kind: Option<PaneKind>, target: &str) -> Option<String> {
    l.tabs
        .iter()
        .flat_map(|t| &t.panes)
        .find(|p| p.target == target && kind.is_none_or(|k| p.kind == k))
        .map(|p| p.id.clone())
}

async fn layout_of(c: &Call<'_>, place: &str) -> Result<PlaceLayout, String> {
    let v = c.app().control.cloud(Method::GET, &agent_layout(place), None).await.map_err(said)?;
    serde_json::from_value(v).map_err(|e| format!("Arugula cloud answered oddly: {e}"))
}

/// intent close: the agent's pane showing `target` comes off.
async fn close_place(c: &Call<'_>, place: &str, kind: PaneKind, target: &str) -> Out {
    let l = layout_of(c, place).await?;
    let Some(pane) = pane_showing(&l, Some(kind), target) else {
        return done(
            format!("Nothing on {place} shows {target}: already closed"),
            json!({ "place": place, "closed": false }),
        );
    };
    let body = serde_json::to_value(LayoutChange::Close { pane }).map_err(|e| e.to_string())?;
    match c.app().control.cloud(Method::POST, &agent_layout(place), Some(&body)).await {
        Ok(_) => done(format!("Closed {target} on {place}"), json!({ "place": place, "closed": true })),
        Err(CloudRefused::Said { status: 403, .. }) => done(
            format!("{target} on {place} is your person's now (they moved or opened it): left it"),
            json!({ "place": place, "closed": false }),
        ),
        Err(e) => Err(said(e)),
    }
}

pub(crate) async fn show_place(c: &Call<'_>, a: ShowPlaceArgs) -> Out {
    c.owners_own("show (kind place)").await?;
    let place = place_of(c, &a.place).await?;
    let intent = match a.intent.as_deref().map(str::trim) {
        None | Some("" | "beside") => Intent::Beside,
        Some("for_you") => Intent::ForYou,
        Some("close") => return close_place(c, &place, kind_of(&a.pane)?, a.target.trim()).await,
        Some(other) => return Err(format!("intent is beside, for_you or close, not {other:?}")),
    };
    let kind = kind_of(&a.pane)?;
    let mut target = a.target.trim().to_owned();
    if kind == PaneKind::Inbox {
        // No ref is all of it.
        target = inbox_ref(if target.is_empty() { "all" } else { &target })?;
    }
    let machine = a.machine.map(|m| m.trim().to_owned()).filter(|m| !m.is_empty());
    let title = line("title", &a.title)?;
    let here = on_this_machine(c, machine.as_deref());
    let mut machine = machine;
    // A Doc kept on this machine (Arugula #1649) is shown through it.
    if kind == PaneKind::Doc && is_library_id(target.trim()) {
        let state = c.app().control.state_dir().to_owned();
        kept_doc(&state, target.trim())?;
        let own = c
            .app()
            .control
            .enrolled()
            .ok_or("this machine hasn't joined Arugula cloud: its Docs can't be shown there")?;
        if !here {
            return Err("a Doc kept on this machine is shown through this one: leave machine out".into());
        }
        machine = Some(own.saved.cert.device.clone());
    }
    let mut opened = None;
    if target.is_empty() && kind == PaneKind::Terminal {
        if !here {
            return Err(
                "a terminal with no ref opens a new shell on this machine: leave machine out, or name a pane".into()
            );
        }
        let id = open_shell(c, &place).await?;
        target = format!("%{id}");
        opened = Some(id);
    } else if target.is_empty() || target.chars().count() > REF_MAX {
        return Err(format!("ref names what the pane shows, in at most {REF_MAX} characters"));
    } else if here {
        check_ref(c, kind, &target).await?;
    }
    let pane =
        NewPane { kind, target, title, machine, state: a.state.as_deref().map(|s| line("state", s)).transpose()? };
    let in_place_of = a.in_place_of.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty());
    let edge = a.edge.as_deref().map(edge_of).transpose()?;
    // Beside a pane it names by what it shows, or one of the place's own by name.
    let beside = match a.beside.as_deref().map(str::trim).filter(|b| !b.is_empty()) {
        None => None,
        Some(b) if b.starts_with("pan_") || !b.contains(['#', '%', '_', '/', ':']) => Some(b.to_owned()),
        Some(b) => Some(
            pane_showing(&layout_of(c, &place).await?, None, b)
                .ok_or_else(|| format!("nothing on {place} shows {b} to go beside"))?,
        ),
    };
    let change = LayoutChange::Show { pane, intent, tab: None, in_place_of, beside, edge };
    let body = serde_json::to_value(&change).map_err(|e| e.to_string())?;
    let v = match c.app().control.cloud(Method::POST, &agent_layout(&place), Some(&body)).await {
        Ok(v) => v,
        Err(e) => {
            // The shell was for this pane: nobody has it now.
            if let Some(id) = opened {
                let _ = c.app().mux.api(|r| Api::Close(id, r)).await;
            }
            return Err(said_for(kind, e));
        }
    };
    let got: LayoutChanged = serde_json::from_value(v).map_err(|e| format!("Arugula cloud answered oddly: {e}"))?;
    let title = match &change {
        LayoutChange::Show { pane, .. } => pane.title.clone(),
        _ => unreachable!(),
    };
    let new =
        opened.map(|p| format!(" (a new shell, %{p}: send_input types into it, they press Enter)")).unwrap_or_default();
    let mut text = match intent {
        Intent::Beside => format!("Showing {title}{new} beside {place}'s own panes"),
        Intent::ForYou => {
            format!(
                "Put {title}{new} in a tab of its own on {place}, with a Needs you row pointing at it; they aren't switched there"
            )
        }
    };
    for p in &got.closed {
        text.push_str(&format!("; closed {} (your oldest) to make room", p.title));
    }
    let prefs = got.prefs.as_ref().map(LayoutPrefs::on).unwrap_or_default();
    if !prefs.is_empty() {
        text.push_str(&format!(". Their layout says: {}; follow it", prefs.join("; ")));
    }
    done(
        text,
        json!({ "place": place, "pane": got.pane, "tab": got.tab, "closed": got.closed.iter().map(|p| &p.title).collect::<Vec<_>>(), "prefs": prefs, "terminal": opened.map(|p| format!("%{p}")) }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arugula #1649: a library Doc's id is shown through this machine; one
    /// this machine doesn't keep is refused; a team Doc's is not a library id.
    #[test]
    fn a_library_doc_is_known_by_its_id_and_the_library() {
        let dir = std::env::temp_dir().join(format!("arugula-places-{}", std::process::id()));
        let id = "0123456789abcdef";
        std::fs::create_dir_all(dir.join("docs").join(id)).unwrap();
        std::fs::write(dir.join("docs").join(id).join("meta.json"), "{}").unwrap();
        assert!(is_library_id(id));
        assert!(!is_library_id("pdc_0123456789abcdef0123456789abcdef"));
        assert!(!is_library_id("0123456789ABCDEF"));
        assert_eq!(kept_doc(&dir, id), Ok(()));
        let why = kept_doc(&dir, "ffffffffffffffff").unwrap_err();
        assert!(why.contains("no Doc ffffffffffffffff is kept on this machine"), "{why}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_inbox_pane_takes_a_filter_and_refuses_a_bad_one() {
        assert_eq!(inbox_ref("all"), Ok("all".into()));
        assert_eq!(inbox_ref(""), Ok("all".into()));
        assert!(inbox_ref("all mentioned").unwrap_err().contains("stands alone"));
        assert_eq!(inbox_ref("  review_requested  repo:acme/web "), Ok("review_requested repo:acme/web".into()));
        let e = inbox_ref("review_requested urgent").unwrap_err();
        assert!(e.contains("\"urgent\"") && e.contains("changes_requested") && e.contains("project:prj_"), "{e}");
    }

    #[test]
    fn a_pane_kind_is_one_of_seven() {
        assert_eq!(kind_of("prompt"), Ok(PaneKind::Prompt));
        assert_eq!(kind_of("room"), Ok(PaneKind::Room));
        assert_eq!(kind_of("board"), Ok(PaneKind::Board));
        assert_eq!(kind_of("issue"), Ok(PaneKind::Issue));
        assert_eq!(kind_of("inbox"), Ok(PaneKind::Inbox));
        assert_eq!(kind_of(" doc "), Ok(PaneKind::Doc));
        assert!(kind_of("hologram").unwrap_err().contains("doc, pr, preview"));
    }

    fn info(kind: BlockType) -> PaneInfo {
        serde_json::from_value(json!({ "id": 12, "epoch": 0, "cwd": null, "command": null, "running": true,
            "policy": { "kind": "shell" }, "type": kind }))
        .unwrap()
    }

    #[test]
    fn a_terminal_is_a_shell_and_a_refusal_says_what_it_is() {
        assert_eq!(pane_fits(PaneKind::Terminal, "%12", &info(BlockType::Terminal)), Ok(()));
        let e = pane_fits(PaneKind::Terminal, "%12", &info(BlockType::Diff)).unwrap_err();
        assert_eq!(e, "%12 is a Changes block, not a terminal: show it as block, or name a shell");
        let e = pane_fits(PaneKind::Terminal, "%12", &info(BlockType::Forge)).unwrap_err();
        assert!(e.contains("show it as block, or name a shell"), "{e}");
        let e = pane_fits(PaneKind::Terminal, "%12", &info(BlockType::Agent)).unwrap_err();
        assert!(e.contains("show it as prompt"), "{e}");
    }

    #[test]
    fn a_prompt_is_an_agent_and_a_run_a_command_pane() {
        assert_eq!(pane_fits(PaneKind::Prompt, "%12", &info(BlockType::Agent)), Ok(()));
        assert!(pane_fits(PaneKind::Prompt, "%12", &info(BlockType::Terminal)).unwrap_err().contains("is a shell"));
        assert_eq!(pane_fits(PaneKind::Run, "%12", &info(BlockType::Terminal)), Ok(()));
        assert!(pane_fits(PaneKind::Run, "%12", &info(BlockType::Diff)).is_err());
        // The kinds with no pane here aren't checked.
        assert_eq!(pane_fits(PaneKind::Doc, "%12", &info(BlockType::Diff)), Ok(()));
    }

    /// Arugula #1799: a place draws a block whose `KINDS` row says `block`,
    /// and says what to show any other as.
    #[test]
    fn a_block_is_one_a_place_draws() {
        for t in [BlockType::Board, BlockType::File, BlockType::Diff, BlockType::Forge, BlockType::Embed] {
            assert_eq!(pane_fits(PaneKind::Block, "%12", &info(t)), Ok(()), "{t:?}");
        }
        let e = pane_fits(PaneKind::Block, "%12", &info(BlockType::Agent)).unwrap_err();
        assert_eq!(e, "%12 is an agent block, not a block: show it as prompt, or name a block a place draws");
        let e = pane_fits(PaneKind::Block, "%12", &info(BlockType::Editor)).unwrap_err();
        assert_eq!(e, "%12 is an editor block, not a block: name a block a place draws");
        assert_eq!(kind_of("block"), Ok(PaneKind::Block));
    }

    /// Every kind's place is a pane kind a place takes.
    #[test]
    fn every_place_is_a_pane_kind() {
        for k in arugula_proto::block_kind::KINDS {
            if let Some(p) = k.place {
                assert_eq!(kind_of(p).map(|_| ()), Ok(()), "{:?}'s place {p}", k.kind);
            }
        }
    }

    /// A cloud from before `block` panes refuses one as a kind it doesn't
    /// know: the agent is told so, not the cloud's list of kinds.
    #[test]
    fn an_old_cloud_says_it_doesnt_place_blocks_yet() {
        let old = || CloudRefused::Said {
            status: 400,
            said: "a pane is a doc, pr, preview, run, terminal, card, prompt, room, board, issue or inbox".into(),
            reason: None,
        };
        assert!(said_for(PaneKind::Block, old()).starts_with("this Arugula cloud doesn't place blocks yet"));
        assert!(said_for(PaneKind::Doc, old()).contains("a pane is a doc"), "another kind's refusal is as said");
    }

    #[test]
    fn an_edge_is_a_side() {
        assert_eq!(edge_of("below"), Ok(Edge::Bottom));
        assert_eq!(edge_of(""), Ok(Edge::Right));
        assert!(edge_of("center").is_err(), "a swap is the person's");
    }

    #[test]
    fn a_pane_is_found_by_what_it_shows() {
        let l: PlaceLayout = serde_json::from_value(json!({
            "place": "board:brd_1", "rev": 1, "tabs": [{ "id": "home", "title": "", "opened_by": { "account": "a" }, "opened_at": 0, "panes": [
                { "id": "pan_1", "kind": "pr", "ref": "o/r#7", "title": "PR", "opened_by": { "account": "a", "machine": "m" }, "opened_at": 1 },
            ] }],
        }))
        .unwrap();
        assert_eq!(pane_showing(&l, Some(PaneKind::Pr), "o/r#7").as_deref(), Some("pan_1"));
        assert_eq!(pane_showing(&l, Some(PaneKind::Doc), "o/r#7"), None);
        assert_eq!(pane_showing(&l, None, "o/r#7").as_deref(), Some("pan_1"));
    }

    #[test]
    fn a_line_is_one_line_and_not_too_long() {
        assert_eq!(line("title", " Review:\n Needs  you ").unwrap(), "Review: Needs you");
        assert!(line("title", "  ").is_err());
        assert!(line("title", &"x".repeat(TITLE_MAX + 1)).is_err());
    }
}
