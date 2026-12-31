//! The `doc` MCP tool (#963): a Doc made, listed, opened, filled, given a
//! picture and shared, by an agent. Registered into the base's tool list
//! after `show` (`arugulad_base::mcp::registry`), where it was.

use arugula_proto::{
    BlockType,
    api::{DocOpenRequest, OpenRequest},
    op::ops::{DocMove, DocsList},
};
use arugulad_base::mcp::{
    ops::{call_of, kind_of},
    registry,
    tools::{Args, Call, Def, Kind, Needs, NoArgs, Out, PaneArg, confine, done, line, parse},
};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use rmcp::handler::server::common::schema_for_type;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    Docs,
    docs::comments,
    docs::team::{self, Cloud},
    mux::Api,
};
use arugulad_base::mcp::issues::{Chosen, Rule};

#[derive(Deserialize, JsonSchema)]
pub struct DocShareArgs {
    /// The Doc block (from doc new).
    pub block: PaneArg,
}

/// One section of a Doc's outline.
// A field it doesn't know is refused, not dropped: `markdown` was once
// dropped unsaid (Arugula #2434).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocSection {
    /// The section's heading.
    pub heading: String,
    /// One line on what the section will hold: the user reads it while the section is pending.
    #[serde(default)]
    pub intent: String,
    /// Its body now, in Markdown (at most 64 KB), written as doc fill writes it. Leave it out to fill it later with doc fill.
    #[serde(default)]
    pub markdown: Option<String>,
}

/// How a Doc is laid out: doc, tabs or prototype.
#[derive(Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DocLayoutArg {
    Doc,
    Tabs,
    Prototype,
}

impl DocLayoutArg {
    fn name(self) -> &'static str {
        match self {
            DocLayoutArg::Doc => "doc",
            DocLayoutArg::Tabs => "tabs",
            DocLayoutArg::Prototype => "prototype",
        }
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct DocNewArgs {
    /// The Doc's title.
    pub title: String,
    /// Every section, in order (at most 40), so the user sees the whole outline at once. A prototype Doc has one, made for you if you leave this out.
    #[serde(default)]
    pub sections: Vec<DocSection>,
    /// How it is laid out: doc (the default, sections one after another), tabs (sections shown one at a time) or prototype (one section holding one prototype that fills the screen).
    #[serde(default = "default_layout")]
    pub layout: DocLayoutArg,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
    /// Only your person sees it: kept on this machine, never the team's, even in a team's project.
    #[serde(default)]
    pub private: bool,
    /// The project it is about, when that isn't the current one (a prj_ id): a team's, or your person's own personal one. The Doc is made there on Arugula and shows on its Overview.
    #[serde(default)]
    pub project: Option<String>,
}

fn default_layout() -> DocLayoutArg {
    DocLayoutArg::Doc
}

#[derive(Deserialize, JsonSchema)]
pub struct DocOpenArgs {
    /// The Doc's id (doc list has them).
    pub doc: String,
    /// A team Doc's project (a prj_ id), when it isn't the current one.
    #[serde(default)]
    pub project: Option<String>,
    /// Beside this pane. Default: the caller's own pane (an agent block, or the terminal pane `arugula mcp` runs in).
    #[serde(default)]
    pub beside: Option<PaneArg>,
}

#[derive(Deserialize, JsonSchema)]
pub struct DocReadArgs {
    /// The Doc's id: a team Doc's pdc_ id, or a library Doc's (doc list has them).
    pub doc: String,
    /// A team Doc's project (a prj_ id), when it isn't the current one.
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct DocFillArgs {
    /// The Doc block (from doc new).
    pub block: PaneArg,
    /// The section's id (s1, s2, … from doc new).
    pub section: String,
    /// The section's body, in Markdown (at most 64 KB). Filling a section again replaces it. In a prototype Doc: one line, then one ```prototype fence.
    pub markdown: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct DocAddSectionArgs {
    /// The Doc block (from doc new or doc open).
    pub block: PaneArg,
    /// The new section's heading: one line, at most 200 characters.
    pub heading: String,
    /// One line on what the section will hold, at most 500 characters: the user reads it while the section is pending.
    #[serde(default)]
    pub intent: String,
    /// Put it before this section: its id (s1, …) or exact heading.
    #[serde(default)]
    pub before: Option<String>,
    /// Or after this section: its id or exact heading. Neither: at the end. Not both.
    #[serde(default)]
    pub after: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct DocRenameArgs {
    /// The Doc's new title: one line, at most 200 characters.
    pub title: String,
    /// The Doc to rename: a Doc block as %N (any you can see, not only one you opened), or a Doc's id (a team Doc's pdc_ id, or a library Doc's).
    pub doc: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct DocAssetArgs {
    /// The Doc block (from doc new).
    pub block: PaneArg,
    /// The picture's name in the Doc: letters, digits, _ . and -, ending in .png, .jpg, .jpeg, .gif or .webp (the bytes must be that type). A name already used is replaced.
    pub name: String,
    /// A PNG, JPEG, GIF or WebP file you can read, as an absolute path (at most 2 MB). An agent on a machine of its own sends data instead.
    #[serde(default)]
    pub path: Option<String>,
    /// Or the file itself, base64 (at most 2 MB).
    #[serde(default)]
    pub data: Option<String>,
}

/// What `doc fences` returns: the reference for the fences a section can
/// hold, kept out of `doc`'s description, which an agent sees only the
/// first 2048 characters of (#606).
const FENCES: &str = r##"A callout is a quote whose first line is [!NOTE], [!TIP], [!IMPORTANT], [!WARNING] or [!CAUTION], as on GitHub: "> [!TIP]" then "> Run it twice." Keep them for what the reader mustn't miss.

Four kinds of fenced block draw as more than code, in the section that talks about them.
Stat tiles: a ```stats fence holding a list of 1 to 6 tiles; label and value are text, delta and its tone (up, down or flat) are optional. For example:
```stats
[{"label": "Sessions", "value": "1,284", "delta": "+12%", "tone": "up"}, {"label": "Errors", "value": "3"}]
```
A chart: a ```chart fence holding a JSON spec. type is "bar" or "line"; title is optional; x is the key of each row that labels it; y is a key, or a list of up to 4 keys, whose values are numbers (not strings); rows is 1 to 200 objects. A line chart's x must go up: numbers, ISO dates (2026-01-31), or labels listed in order with "order": [...]. For example:
```chart
{"type": "bar", "title": "Sales by month", "x": "month", "y": ["sales"], "rows": [{"month": "Jan", "sales": 12}, {"month": "Feb", "sales": 19}]}
```
A drawing: a ```svg fence holding one <svg> element, with xmlns="http://www.w3.org/2000/svg" on it and a viewBox. Any text after svg on the fence line is its alt text. It is shown as a picture, so scripts in it don't run.
Colours are named, so a Doc reads in light and dark: leaf, pepper, sky, plum, sun, stone, ink (text) and paper (the page), each with a soft fill (leaf-soft, stone-soft, …). In a drawing, fill, stroke, stop-color and color take a name; a chart's optional "colors" names one of the six hues for each y series ("colors": ["leaf", "stone"]).
Grey first (stone and ink), one accent per figure. Text stays ink. For example:
```svg Idea to app
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 40" font-size="11" text-anchor="middle"><rect x="2" y="8" width="60" height="24" rx="4" fill="stone-soft" stroke="stone"/><text x="32" y="24" fill="ink">Idea</text><path d="M62 20 H98" stroke="ink"/><rect x="98" y="8" width="60" height="24" rx="4" fill="leaf-soft" stroke="leaf"/><text x="128" y="24" fill="ink">App</text></svg>
```
An interactive or tunable prototype goes in a ```prototype fence (a ```html fence stays code). The fence line holds a title and height=N anywhere (120 to 2000 pixels, 480 by default), as in ```prototype Tuner height=480. It is one self-contained HTML page of at most 64 KB that runs in a sandboxed frame: inline <script> and <style>, no external src or href (so no <script src>, <link>, iframe, object, embed, base or meta http-equiv), no network, and fonts only as data: URLs. Pointer and touch work, and the viewer has a Full window button. Two calls reach out of the frame and return promises that reject with an error: arugula.copy(text) copies up to 16 KB, only from a click inside the frame; arugula.store.get(key), .set(key, value) and .all() keep settings per viewer (a key up to 128 characters, a JSON value up to 8 KB, 64 KB a section), in memory only on a shared link. Call store.all() on load to restore what the viewer set. Prototypes in one Doc can link to each other by file name (a link or location.assign to next-screen.html shows the prototype titled "Next screen" in place); anything else must route in memory. Every prototype has a small kit in its page, so start from it: colors that follow the Doc's light or dark (--ar-bg, --ar-surface, --ar-raised, --ar-text, --ar-muted, --ar-border, --ar-accent, --ar-danger, --ar-ok, --ar-warn), sizes --ar-text-xs to --ar-text-lg, and the classes ar-btn (with ar-btn-primary, ar-btn-ghost), ar-chip (ar-chip-accent, -ok, -warn, -danger), ar-header, ar-row, ar-dialog, ar-menu with ar-menu-item, ar-empty and ar-toolbar. Fill the section again to update it: every open view changes, and a share gets the new version when the person taps Update.
Every fence is checked before anything is written: a bad chart, tile, drawing or prototype is refused with one line saying what to fix, and the section stays as it was."##;

/// `doc`'s kinds.
pub static DOC: &[Kind] = &[
    Kind {
        name: "new",
        description: "Make a Doc and its outline. Layout: tabs, or prototype (whole screen). When the current project (your block's, else your session's, else your clone's repo's, else the default) is a team's, a new Doc goes in it on Arugula; else it stays here. private: true keeps it here, for your person only.",
        schema: schema_for_type::<DocNewArgs>,
        flag: None,
    },
    kind_of::<DocsList, Docs>(),
    Kind {
        name: "open",
        description: "Open a Doc in a block to fill, with its sections and comments.",
        schema: schema_for_type::<DocOpenArgs>,
        flag: None,
    },
    Kind {
        name: "read",
        description: "Its markdown, opening no block.",
        schema: schema_for_type::<DocReadArgs>,
        flag: None,
    },
    Kind {
        name: "fill",
        description: r##"Write one section in Markdown (no HTML). ![alt](assets/<name>) shows a picture from asset. At most 64 KB a section, 40 sections, 1 MiB; filling again replaces. Callouts, ```stats, ```chart, ```svg and ```prototype (interactive; arugula.copy, arugula.store) draw as more than code: read doc fences before writing one."##,
        schema: schema_for_type::<DocFillArgs>,
        flag: None,
    },
    Kind {
        name: "add_section",
        description: "Add a pending section at the end, or before or after one (id or heading; not both).",
        schema: schema_for_type::<DocAddSectionArgs>,
        flag: None,
    },
    Kind { name: "rename", description: "Retitle a Doc.", schema: schema_for_type::<DocRenameArgs>, flag: None },
    Kind {
        name: "fences",
        description: "Format of callouts and the ```stats, ```chart, ```svg, ```prototype fences: read first.",
        schema: schema_for_type::<NoArgs>,
        flag: None,
    },
    Kind {
        name: "asset",
        description: r##"Put a picture in a Doc: PNG, JPEG, GIF or WebP, up to 2 MB. path is absolute (or send base64 data). The name ends in the file's real extension; no SVG (use a ```svg fence). Put it before the fill naming it."##,
        schema: schema_for_type::<DocAssetArgs>,
        flag: None,
    },
    Kind {
        name: "share",
        description: r##"Ask the user to share a finished Doc by link. They decide on a card; returns {status: "waiting"}. Call share again for the outcome (shared with url, declined, lapsed, failed). Ask once."##,
        schema: schema_for_type::<DocShareArgs>,
        flag: None,
    },
    kind_of::<DocMove, Docs>(),
];

/// The `doc` tool's row.
fn def() -> Def {
    Def {
        name: "doc",
        title: "Build a document for the user",
        description: "Build a Doc, a report, plan or write-up longer than a screen, in a block beside your pane that the user watches fill in. Make the outline with new, then fill each section in order, saying one sentence about it in the pane. Never write its files by hand.",
        args: Args::Kinds { kinds: DOC.iter().collect(), default: None },
        read_only: false,
        destructive: false,
        idempotent: false,
        open_world: false,
        flag: None,
        output: None,
        human: line(
            "write a Doc you watch fill in: a report, a plan, a comparison",
            "Write me a Doc comparing the two approaches, with a chart.",
            Needs::Nothing,
        ),
    }
}

/// A call to `doc`, by its kind.
fn run<'a>(call: &'a Call<'a>, kind: Option<&'static str>, args: Value) -> BoxFuture<'a, Out> {
    Box::pin(async move {
        match kind {
            Some("new") => match parse(args) {
                Ok(a) => doc_new(call, a).await,
                Err(e) => Err(e),
            },
            Some("list") => doc_list(call, args).await,
            Some("open") => match parse(args) {
                Ok(a) => doc_open(call, a).await,
                Err(e) => Err(e),
            },
            Some("read") => match parse(args) {
                Ok(a) => doc_read(call, a).await,
                Err(e) => Err(e),
            },
            Some("fill") => match parse(args) {
                Ok(a) => doc_fill(call, a).await,
                Err(e) => Err(e),
            },
            Some("add_section") => match parse(args) {
                Ok(a) => doc_add_section(call, a).await,
                Err(e) => Err(e),
            },
            Some("rename") => match parse(args) {
                Ok(a) => doc_rename(call, a).await,
                Err(e) => Err(e),
            },
            Some("fences") => done(FENCES, json!({})),
            Some("asset") => match parse(args) {
                Ok(a) => doc_asset(call, a).await,
                Err(e) => Err(e),
            },
            Some("share") => match parse(args) {
                Ok(a) => doc_share(call, a).await,
                Err(e) => Err(e),
            },
            Some("move") if args["doc"].as_str().is_some_and(|d| d.starts_with("pdc_")) => match parse(args) {
                Ok(a) => doc_move_team(call, a).await,
                Err(e) => Err(e),
            },
            Some("move") => call_of::<DocMove, Docs>(call, args).await,
            _ => Err(format!("doc kind {} isn't wired up", kind.unwrap_or("?"))),
        }
    })
}

/// Lists `doc` after `show`.
pub fn register() {
    registry::tool(registry::Tool { after: Some("show"), def, run });
}

/// Where a new Doc goes (aru-139): the team's project when the call's
/// context is a team's, else this machine's library. Nobody picks.
enum Home {
    Team(Chosen),
    /// On this machine; the reason is control's, when it couldn't say.
    Library(Option<String>),
    /// A team machine that can't tell its project: its Docs are the team's,
    /// so none is made (the sentence says why).
    Refused(&'static str),
    /// The project named can't hold it, or control couldn't say: none is
    /// made (Arugula #1946).
    Named(String),
}

/// Said when a team machine can't reach control to choose its project.
const TEAM_UNREACHABLE: &str =
    "Arugula cloud can't be reached, and a team machine's Docs live in the team's project: try again when it's back.";

/// Said when `private` is asked on a team machine.
const TEAM_PRIVATE: &str = "a team machine's Docs are the team's; a private Doc is made on your person's own machine";

/// The home a project choice means: a team's project is the team's, a
/// personal one is never a Doc's home (the machine is), and no answer is
/// the machine too, which says why. A team machine (known without the
/// network) never falls back to the library.
fn home_of(chosen: Result<Chosen, String>, team_machine: bool) -> Home {
    match chosen {
        Ok(c) if c.team => Home::Team(c),
        Ok(_) => Home::Library(None),
        Err(_) if team_machine => Home::Refused(TEAM_UNREACHABLE),
        Err(why) => Home::Library(Some(why)),
    }
}

/// A private Doc: the library whatever the project, never a team machine's.
fn private_home(team_machine: bool) -> Home {
    if team_machine { Home::Refused(TEAM_PRIVATE) } else { Home::Library(None) }
}

/// A project `doc new` was given (Arugula #1946): the Doc is made in it, a
/// team's or the owner's own personal one, never kept here instead.
fn named_home(chosen: Result<Chosen, String>, owner: Option<&str>) -> Home {
    match chosen.and_then(|c| crate::doc_ops::holds_docs(&c, owner).map(|()| c)) {
        Ok(c) => Home::Team(c),
        Err(why) => Home::Named(why),
    }
}

/// `doc new`'s home for this call. Only the owner's own agents act as the
/// owner in a team's project.
async fn home(call: &Call<'_>, private: bool, project: Option<&str>) -> Home {
    let project = project.map(str::trim).filter(|p| !p.is_empty());
    if private {
        if project.is_some() {
            return Home::Refused("a private Doc is kept on this machine: leave project out");
        }
        return private_home(call.app().control.is_team());
    }
    if let Some(p) = project {
        if let Err(why) = call.owners_own("a project's Doc").await {
            return Home::Named(why);
        }
        return named_home(call.chosen_project(Some(p)).await, call.app().control.account().as_deref());
    }
    if call.owners_own("a team's Doc").await.is_err() {
        return Home::Library(None);
    }
    let chosen = call.chosen_project(None).await;
    if is_character(call).await {
        return named_home(chosen, call.app().control.account().as_deref());
    }
    home_of(chosen, call.app().control.is_team())
}

/// Whether the caller's block is a character's, the chief of staff's: its
/// Docs are its person's projects' (Arugula #2033). The current project
/// holds them as if named, a personal one too, so a Doc it makes there is
/// the one `show kind place`, `place overview` puts on that Overview, never
/// kept on this machine under another project.
async fn is_character(call: &Call<'_>) -> bool {
    match call.me() {
        Some(me) => arugulad_base::characters::of_block(call.app(), me).await.is_some(),
        None => false,
    }
}

/// `doc new`: a Doc in the library, or the team's in its project; its block
/// beside the caller's pane, then its outline.
async fn doc_new(call: &Call<'_>, a: DocNewArgs) -> Out {
    let layout = a.layout;
    // A prototype Doc is one section: made here when none is given.
    let mut sections = a.sections;
    if layout == DocLayoutArg::Prototype {
        if sections.len() > 1 {
            return Err("a prototype Doc has one section".into());
        }
        if sections.is_empty() {
            sections.push(DocSection { heading: a.title.clone(), intent: "the prototype".into(), markdown: None });
        }
    }
    let (beside, host) = call.beside(a.beside.as_ref()).await?;
    let kept = match home(call, a.private, a.project.as_deref()).await {
        Home::Team(chosen) => return doc_new_team(call, a.title, sections, layout, beside, host, chosen).await,
        Home::Library(why) => why,
        Home::Refused(why) => return Err(why.into()),
        Home::Named(why) => return Err(format!("no Doc was made: {why}")),
    };
    let state = call.app().control.state_dir().to_owned();
    // Two doc new make two Docs: each is made here, before its block.
    let by = call.by();
    let title = a.title.clone();
    let meta = {
        let state = state.clone();
        crate::task::spawn_blocking(move || crate::docs::library::make(&state, &title, &by))
            .await
            .map_err(|e| e.to_string())??
    };
    // A Doc with no outline is nothing to keep: undone if it fails.
    let undo = || {
        let (state, id) = (state.clone(), meta.id.clone());
        let _ = crate::docs::library::remove(&state, &id);
    };
    let req = OpenRequest {
        kind: BlockType::Doc,
        config: json!({ "doc": meta.id, "title": a.title }),
        session: None,
        split: beside,
        from_pane: beside,
        vm: false,
        image: None,
        host,
        local: host.is_none(),
        project: None,
        issue: None,
    };
    // Through `open`, which records who started it: an agent block may
    // drive only what it started, so it could not fill its own Doc
    // otherwise.
    let block = match call.open(req).await {
        Ok(b) => b,
        Err(e) => {
            undo();
            return Err(e);
        }
    };
    let given = given(&sections);
    let sections: Vec<Value> = sections.iter().map(|s| json!({ "heading": s.heading, "intent": s.intent })).collect();
    let args = json!({ "title": a.title, "sections": sections, "layout": layout.name() });
    let outlined = match call.app().mux.api(|r| Api::Block(block, r)).await.flatten() {
        Some(b) => b.call_by("doc_outline", args, Some(&call.by())).await,
        None => Err("the Doc's block closed".into()),
    };
    let outline = match outlined {
        Ok(o) => o,
        Err(e) => {
            let _ = call.app().mux.api(|r| Api::Close(block, r)).await;
            undo();
            return Err(e);
        }
    };
    let sections = outline["sections"].clone();
    let ids: Vec<&str> = sections.as_array().into_iter().flatten().filter_map(|s| s["id"].as_str()).collect();
    let written =
        fill_given(call, block, &ids, &given).await.map_err(|e| format!("Doc block %{block} was made, but {e}"))?;
    let home = match &kept {
        None if a.private => " It is kept on this machine, only your person sees it.".to_owned(),
        Some(why) => format!(" It is kept on this machine; control didn't name a team's project ({why})."),
        None => " It is kept on this machine.".to_owned(),
    };
    done(
        format!(
            "Doc block %{block} with {} sections ({}): {}.{home}",
            ids.len(),
            ids.join(", "),
            to_fill(&ids, &written)
        ),
        json!({ "block": block, "doc": meta.id, "sections": sections, "written": written, "home": "machine" }),
    )
}

/// `doc new` in a team's project: made through control as the owner's agent,
/// then its block. A refusal (no `docs.write`) is control's own sentence:
/// the Doc is never kept on this machine instead.
async fn doc_new_team(
    call: &Call<'_>,
    title: String,
    sections: Vec<DocSection>,
    layout: DocLayoutArg,
    beside: Option<arugula_core::PaneId>,
    host: Option<u32>,
    chosen: Chosen,
) -> Out {
    team::title_ok(&title)?;
    if sections.is_empty() {
        return Err("a Doc needs at least one section".into());
    }
    let cloud: Arc<dyn Cloud> = call.app().control.clone();
    let given = given(&sections);
    let plan: Vec<(String, String)> = sections.into_iter().map(|s| (s.heading, s.intent)).collect();
    // The session making it, by name, for a comment to mention (#1258), and
    // by its conversation, for a comment to reach it by (Arugula #1933).
    let maker = match call.own_pane() {
        Some(pane) => team::Maker {
            session: arugulad_base::agent_mentions::session_name(call.app(), pane).await,
            conversation: arugulad_base::agent_mentions::conversation(call.app(), pane).await,
        },
        None => team::Maker::default(),
    };
    let view = team::make(&*cloud, &chosen.id, &title, &plan, layout.name(), maker).await?;
    let id = view.doc.id.clone();
    let req = OpenRequest {
        kind: BlockType::Doc,
        config: json!({ "doc": id, "project": chosen.id, "project_name": chosen.name, "title": title }),
        session: None,
        split: beside,
        from_pane: beside,
        vm: false,
        image: None,
        host,
        local: host.is_none(),
        project: None,
        issue: None,
    };
    // An agent never deletes a team's Doc: if its block can't open, it is
    // there, and `doc open` shows it.
    let kept = |e: String| format!("{e}; the Doc {id} was made in {}: doc open {id} shows it", chosen.name);
    let block = call.open(req).await.map_err(&kept)?;
    let outlined = match call.app().mux.api(|r| Api::Block(block, r)).await.flatten() {
        Some(b) => b.call_by("doc_outline", json!({}), Some(&call.by())).await,
        None => Err("the Doc's block closed".into()),
    };
    let outline = match outlined {
        Ok(o) => o,
        Err(e) => {
            let _ = call.app().mux.api(|r| Api::Close(block, r)).await;
            return Err(kept(e));
        }
    };
    let sections = outline["sections"].clone();
    let ids: Vec<&str> = sections.as_array().into_iter().flatten().filter_map(|s| s["id"].as_str()).collect();
    let written = fill_given(call, block, &ids, &given).await.map_err(&kept)?;
    done(
        format!(
            "{}. Doc block %{block} with {} sections ({}): {}",
            made_in(&chosen),
            ids.len(),
            ids.join(", "),
            to_fill(&ids, &written)
        ),
        json!({ "block": block, "doc": id, "sections": sections, "written": written, "home": "team",
                "project": chosen.id, "link": view.link }),
    )
}

/// The Markdown `doc new` was given for each section, in order; a blank one
/// is none.
fn given(sections: &[DocSection]) -> Vec<Option<String>> {
    sections.iter().map(|s| s.markdown.clone().filter(|m| !m.trim().is_empty())).collect()
}

/// The sections `doc new` was given Markdown for, written through the Doc's
/// block as `doc fill` writes them, after its outline (Arugula #2434): the
/// same checks, and a team Doc's text kept by control as a filled one's is.
/// The ids written; on a refusal, which section and why.
async fn fill_given(
    call: &Call<'_>,
    block: arugula_core::PaneId,
    ids: &[&str],
    given: &[Option<String>],
) -> Result<Vec<String>, String> {
    let mut written = Vec::new();
    if given.iter().all(Option::is_none) {
        return Ok(written);
    }
    let b = call.app().mux.api(|r| Api::Block(block, r)).await.flatten().ok_or("the Doc's block closed")?;
    for (id, md) in ids.iter().zip(given) {
        let Some(md) = md else { continue };
        let args = json!({ "section": id, "markdown": md });
        if let Err(e) = to_control(&b.config(), b.call_by("doc_fill", args, Some(&call.by()))).await {
            let before = if written.is_empty() { String::new() } else { format!(" ({} written)", written.join(", ")) };
            return Err(format!("its section {id} wasn't written{before}: {e}; doc fill writes it"));
        }
        written.push((*id).to_owned());
    }
    Ok(written)
}

/// What `doc new` says is left to do: the sections still to fill.
fn to_fill(ids: &[&str], written: &[String]) -> String {
    if written.is_empty() {
        return "fill them in order with doc fill".into();
    }
    let rest: Vec<&str> = ids.iter().copied().filter(|i| !written.iter().any(|w| w == i)).collect();
    if rest.is_empty() {
        return "all written; doc fill rewrites one".into();
    }
    format!("{} written; fill the rest ({}) in order with doc fill", written.join(", "), rest.join(", "))
}

/// Where `doc new` made a project's Doc: a team's says its rule; the
/// owner's personal one was named (Arugula #1946), or is a character's
/// current project (Arugula #2033).
fn made_in(chosen: &Chosen) -> String {
    if chosen.team {
        return chosen.team_doc();
    }
    let name = if chosen.name.is_empty() { &chosen.id } else { &chosen.name };
    let which = match chosen.rule {
        Rule::Asked => "the one you named",
        _ => "your current project",
    };
    format!(
        "A Doc in your person's personal project {name}, {which}: show kind place, place overview {}, puts it on its Overview",
        chosen.id
    )
}

/// `doc move` of a team Doc (`pdc_…`) into the owner's own personal project
/// (Arugula #1946): copied there with a new id and thread. Control lets an
/// agent delete no team Doc, so the original stays until the person
/// deletes it from its page, which the answer has the agent ask for.
async fn doc_move_team(call: &Call<'_>, a: crate::doc_ops::DocMoveArgs) -> Out {
    call.owners_own("moving a Doc to a project").await?;
    let owner = call.app().control.account();
    let to = call.chosen_project(a.project.as_deref()).await?;
    crate::doc_ops::holds_docs(&to, owner.as_deref())?;
    let to_name = if to.name.is_empty() { to.id.clone() } else { to.name.clone() };
    if to.team {
        return Err(format!(
            "{} is a team Doc: doc move copies one only into your person's own personal project, and {to_name} is a team's",
            a.doc
        ));
    }
    let from = match a.from.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        Some(f) => call.chosen_project(Some(f)).await?,
        None => match open_in(call, &a.doc).await {
            Some(p) => call.chosen_project(Some(&p)).await?,
            None => call.chosen_project(None).await?,
        },
    };
    if from.id == to.id {
        return Err(format!("{} is in {to_name} already", a.doc));
    }
    let from_name = if from.name.is_empty() { from.id.clone() } else { from.name.clone() };
    let cloud: Arc<dyn Cloud> = call.app().control.clone();
    let target = crate::docs::moving::Target { project: to.id.clone(), name: to_name.clone() };
    let (copy, original) = crate::docs::copying::copy_doc(&*cloud, &from.id, &a.doc, &target)
        .await
        .map_err(|e| format!("can't copy {} from {from_name}: {e}", a.doc))?;
    let title = copy.doc.title.clone();
    let original = original.unwrap_or_else(|| a.doc.clone());
    let todo = json!({
        "what": format!("Delete the old \"{title}\" Doc in {from_name}"),
        "why": format!("It was copied to {to_name}; an agent can't delete a project's Doc."),
        "how": format!("Open {original}, then ⋯ → Delete."),
    });
    done(
        format!(
            "Copied Doc {} from {from_name} to {to_name}: the copy is {} there (a new id and thread; comments stay on the original). The original stays in {from_name} until your person deletes it: add a to-do with todo kind add, as `todo` here gives it.",
            a.doc, copy.doc.id
        ),
        json!({ "doc": a.doc, "from": from.id, "project": to.id, "project_name": to_name, "id": copy.doc.id,
                "link": copy.link, "original": original, "original_stays": true, "todo": todo }),
    )
}

/// The project a block here that shows the team Doc `doc` names.
async fn open_in(call: &Call<'_>, doc: &str) -> Option<String> {
    let blocks = crate::doc_ops::open_blocks_all(call.app()).await.remove(doc).unwrap_or_default();
    for block in blocks {
        if let Some(b) = call.app().mux.api(|r| Api::Block(block, r)).await.flatten()
            && let Some(p) = b.config()["project"].as_str().filter(|p| !p.is_empty())
        {
            return Some(p.to_owned());
        }
    }
    None
}

/// `doc list`: the library, and the team Docs open in blocks on this
/// machine, marked with their project.
async fn doc_list(call: &Call<'_>, args: Value) -> Out {
    let mut out = call_of::<DocsList, Docs>(call, args).await?;
    let mut rows = Vec::new();
    for p in call.panes().await {
        if p.info.kind != BlockType::Doc || call.readable(p.info.id).await.is_err() {
            continue;
        }
        let Some(b) = call.app().mux.api(|r| Api::Block(p.info.id, r)).await.flatten() else { continue };
        let (config, state) = (b.config(), b.state());
        if config["project"].as_str().is_none_or(str::is_empty) {
            continue;
        }
        rows.push(json!({
            "id": config["doc"], "title": state["title"], "project": config["project"],
            "project_name": config["project_name"], "open": p.info.id, "updated": state["updated"],
            "layout": state["layout"], "link": state["team"]["link"],
        }));
    }
    if !rows.is_empty() {
        let was = out["summary"].as_str().unwrap_or_default().to_owned();
        out["summary"] = json!(format!("{was}; {} team Docs open here (team_docs, with their project)", rows.len()));
        out["team_docs"] = json!(rows);
    }
    Ok(out)
}

/// `doc open`: a Doc from the library in a block beside the caller's
/// pane, or the block that has it. The caller drives a block it made;
/// one the user (or another agent) had open stays theirs unless nobody
/// started it, which the caller then does. A Doc whose blocks the caller
/// can't drive (another agent's, another tab's) gets a block of its own,
/// so the next `doc fill` is never refused (Arugula #1446).
async fn doc_open(call: &Call<'_>, a: DocOpenArgs) -> Out {
    let (beside, host) = call.beside(a.beside.as_ref()).await?;
    confine(call.on_machine().await?, host.is_some())?;
    let fit = fit_blocks(call).await;
    let fit = fit.as_deref();
    let project = a.project.as_deref().map(str::trim).filter(|p| !p.is_empty());
    let (block, made) = if a.doc.starts_with("pdc_") {
        open_team(call, &a.doc, project, fit, beside, host).await?
    } else {
        if project.is_some() {
            return Err("a library Doc is this machine's: leave project out".into());
        }
        // A Doc moved to a team opens as the team's, as the owner.
        let state = call.app().control.state_dir();
        if crate::docs::library::moved_to(state, &a.doc).is_some() {
            call.owners_own("a team's Doc").await?;
        }
        let req = DocOpenRequest { id: Some(a.doc.clone()), link: None, session: None, split: beside };
        crate::doc_ops::open_doc(call.app(), None, fit, req).await.map_err(crate::ops::OpError::sentence)?
    };
    let panes = call.panes().await;
    let unclaimed = panes.iter().find(|p| p.info.id == block).is_some_and(|p| p.info.started_by.is_none());
    if made || unclaimed {
        call.started(block).await;
    }
    let b = call.app().mux.api(|r| Api::Block(block, r)).await.flatten().ok_or_else(|| format!("no block %{block}"))?;
    // A team Doc's block reads it from control after it opens: read it now,
    // so the answer lists its sections (Arugula #1764). Offline, what the
    // block last read will do.
    if is_team(&b.config())
        && let Err(e) = b.call_by("doc_outline", json!({}), Some(&call.by())).await
        && b.state()["entries"].as_array().is_none_or(Vec::is_empty)
    {
        return Err(e);
    }
    let state = b.state();
    let entries = state["entries"].as_array().map(Vec::as_slice).unwrap_or_default();
    let (outline, cut) = open_outline(entries);
    let ids: Vec<&Value> = outline.iter().map(|s| &s["id"]).collect();
    // The Doc's other blocks, which this caller doesn't drive.
    let doc = b.config()["doc"].as_str().unwrap_or(&a.doc).to_owned();
    let others: Vec<_> = crate::doc_ops::open_blocks_all(call.app())
        .await
        .remove(&doc)
        .unwrap_or_default()
        .into_iter()
        .filter(|o| *o != block)
        .collect();
    let what = if made { "Opened" } else { "It was already open:" };
    let mut summary =
        format!("{what} Doc {} in block %{block} ({} sections); doc fill goes on with it", a.doc, outline.len());
    // Only a block whose agent still runs is driven by one: a block left by
    // an agent that exited or closed is nobody's (Arugula #1987).
    let driven = |o: &arugula_core::PaneId| {
        let starter = panes.iter().find(|p| p.info.id == *o).and_then(|p| p.info.started_by.as_ref()?.block);
        starter.is_some_and(|s| panes.iter().any(|p| p.info.id == s && p.info.running))
    };
    if let Some(m) = others.iter().find(|o| driven(o)) {
        summary += &format!("; it's also open in %{m}, which another agent drives");
    }
    for s in &outline {
        let line = match s["pending"].as_bool() {
            Some(true) => format!("pending, meant to hold: {}", s["intent"].as_str().unwrap_or_default()),
            _ => "filled".to_owned(),
        };
        summary += &format!(
            "\n{} {:?}: {line}",
            s["id"].as_str().unwrap_or_default(),
            s["heading"].as_str().unwrap_or_default()
        );
    }
    let mut out = json!({ "block": block, "doc": a.doc, "title": state["title"], "sections": ids, "outline": outline, "also_open": others });
    if let Some(from) = cut {
        summary += &format!(
            "\nThe outline's markdown stops before {from} ({} KB at most): read_output on %{block} has all of it",
            OPEN_MARKDOWN_MAX / 1024
        );
        out["markdown_cut_at"] = json!(from);
    }
    // A team Doc's comments (Arugula #1933): what people said on it, which
    // any agent reading it sees. One that can't be read leaves the Doc open.
    if doc.starts_with("pdc_") {
        let cloud: Arc<dyn Cloud> = call.app().control.clone();
        match comments::read(&*cloud, &doc).await {
            Ok((list, more)) => {
                summary += &comments_said(&doc, &list, more);
                out["comments"] = json!(list);
            }
            Err(e) => {
                summary += &format!("\nIts comments couldn't be read: {e}");
                out["comments_error"] = json!(e);
            }
        }
    }
    done(summary, out)
}

/// `doc read` (Arugula #2005): a Doc's sections as markdown, with no block
/// opened, so an agent (or a call's talker, whose credential reads the same
/// route) answers from it. A team Doc is read from control as the owner,
/// which says whether this caller may; a library Doc from this machine.
async fn doc_read(call: &Call<'_>, a: DocReadArgs) -> Out {
    let doc = a.doc.trim();
    let project = a.project.as_deref().map(str::trim).filter(|p| !p.is_empty());
    let (title, entries) = if doc.starts_with("pdc_") {
        call.owners_own("a team's Doc").await?;
        let chosen = call.chosen_project(project).await?;
        let cloud: Arc<dyn Cloud> = call.app().control.clone();
        let view = team::read(&*cloud, &chosen.id, doc).await?;
        (view.doc.title.clone(), serde_json::to_value(&view.sections).map_err(|e| e.to_string())?)
    } else {
        if project.is_some() {
            return Err("a library Doc is this machine's: leave project out".into());
        }
        let state = call.app().control.state_dir();
        if let Some(to) = crate::docs::library::moved_to(state, doc) {
            return Err(format!("Doc {doc} moved to project {} as {}: read that", to.project, to.id));
        }
        let got = crate::docs::read(state.to_owned(), doc.to_owned()).await?;
        (got["title"].as_str().unwrap_or_default().to_owned(), got["entries"].clone())
    };
    let entries = entries.as_array().map(Vec::as_slice).unwrap_or_default();
    let (outline, cut) = open_outline(entries);
    let text = read_text(&title, &outline, cut.as_deref());
    let mut out = json!({ "doc": doc, "title": title, "outline": outline, "text": text });
    if let Some(from) = cut {
        out["markdown_cut_at"] = json!(from);
    }
    done(text, out)
}

/// What `doc read` says: the title, then each section's heading (with its
/// id) and markdown, or what a pending one is meant to hold.
fn read_text(title: &str, outline: &[Value], cut: Option<&str>) -> String {
    let mut out = format!("# {title}\n");
    for s in outline {
        let (id, heading) = (s["id"].as_str().unwrap_or_default(), s["heading"].as_str().unwrap_or_default());
        let body = match (s["markdown"].as_str(), s["pending"].as_bool()) {
            (Some(m), _) => m.trim_end().to_owned(),
            (None, Some(true)) => format!("_(pending: {})_", s["intent"].as_str().unwrap_or_default()),
            (None, _) => "_(left out: too long)_".to_owned(),
        };
        out += &format!("\n## {heading} [{id}]\n\n{body}\n");
    }
    if let Some(from) = cut {
        out += &format!("\nThe markdown stops before {from} ({} KB at most).\n", OPEN_MARKDOWN_MAX / 1024);
    }
    out
}

/// The comments as `doc open` says them.
fn comments_said(doc: &str, list: &[comments::Comment], more: bool) -> String {
    if list.is_empty() {
        return "\nNo comments.".to_owned();
    }
    let n = list.len();
    let mut s = format!(
        "\n{n} comment{} (read_thread room {doc} with thread <#> reads one's replies; post_thread parent <#> answers it):",
        if n == 1 { "" } else { "s" }
    );
    s += &comments::lines(list);
    if more {
        s += "\nOlder comments than these: read_thread on the Doc's id pages them.";
    }
    s
}

/// How much of a Doc's Markdown `doc open` answers with (Arugula #1764):
/// past it, `read_output` on the block has the rest.
const OPEN_MARKDOWN_MAX: usize = 64 * 1024;

/// `doc open`'s outline: each section's id and heading, a pending one's
/// intent and a filled one's markdown, in order until [`OPEN_MARKDOWN_MAX`]
/// is spent. The section the markdown stops before, if it does.
fn open_outline(entries: &[Value]) -> (Vec<Value>, Option<String>) {
    let (mut left, mut cut) = (OPEN_MARKDOWN_MAX, None);
    let outline = entries
        .iter()
        .map(|e| {
            let Some(body) = e["body"].as_str() else {
                return json!({ "id": e["id"], "heading": e["heading"], "pending": true, "intent": e["intent"] });
            };
            let mut s = json!({ "id": e["id"], "heading": e["heading"], "pending": false });
            if cut.is_none() && body.len() <= left {
                left -= body.len();
                s["markdown"] = json!(body);
            } else if cut.is_none() {
                cut = Some(e["id"].as_str().unwrap_or_default().to_owned());
            }
            s
        })
        .collect();
    (outline, cut)
}

/// The Doc blocks this caller may use, its own first and then ones nobody
/// started in its tab; `None` for a caller that isn't confined (any will do).
async fn fit_blocks(call: &Call<'_>) -> Option<Vec<arugula_core::PaneId>> {
    let me = call.me()?;
    let panes = call.panes().await;
    let tab = panes.iter().find(|p| p.info.id == me).map(|p| p.tab);
    let docs = || panes.iter().filter(|p| p.info.kind == BlockType::Doc && Some(p.tab) == tab);
    let started = |p: &arugula_proto::api::PaneSummary| p.info.started_by.as_ref().map(|s| s.block);
    let mine = docs().filter(|p| started(p) == Some(Some(me)));
    let free = docs().filter(|p| started(p).is_none());
    Some(mine.chain(free).map(|p| p.info.id).collect())
}

/// A team Doc (`pdc_…`) in a block, or the block that has it: the Doc is in
/// the project named, else the call's team project, read through control,
/// which says whether the owner may read it there (Arugula #2288).
async fn open_team(
    call: &Call<'_>,
    doc: &str,
    project: Option<&str>,
    fit: Option<&[arugula_core::PaneId]>,
    beside: Option<arugula_core::PaneId>,
    host: Option<u32>,
) -> Result<(arugula_core::PaneId, bool), String> {
    if let Some(block) = crate::doc_ops::reusable(crate::doc_ops::open_blocks_all(call.app()).await.get(doc), fit) {
        return Ok((block, false));
    }
    call.owners_own("a team's Doc").await?;
    let chosen = call.chosen_project(project).await?;
    // A team's, or the owner's personal project's (Arugula #1946).
    if crate::doc_ops::holds_docs(&chosen, call.app().control.account().as_deref()).is_err() {
        return Err(format!(
            "no Doc {doc} in the library: a team Doc opens in its team's context (a repo or issue of a team project, or a team machine)"
        ));
    }
    let cloud: Arc<dyn Cloud> = call.app().control.clone();
    let view = match team::fetch(&*cloud, &chosen.id, doc).await {
        Ok(view) => view,
        // A Doc of another of the owner's projects isn't in this one: say
        // how to reach it (Arugula #2288).
        Err(team::Refused::Gone(said)) if project.is_none() => {
            return Err(format!(
                "{said}: Doc {doc} isn't in {}, the current project; if it's in another of your person's projects, open it with project (its prj_ id)",
                chosen.name
            ));
        }
        Err(e) => return Err(e.sentence()),
    };
    let req = OpenRequest {
        kind: BlockType::Doc,
        config: json!({ "doc": doc, "project": chosen.id, "project_name": chosen.name, "title": view.doc.title }),
        session: None,
        split: beside,
        from_pane: beside,
        vm: false,
        image: None,
        host,
        local: host.is_none(),
        project: None,
        issue: None,
    };
    Ok((call.open(req).await?, true))
}

/// Whether a Doc block's config is a team Doc's, kept in its project.
fn is_team(config: &Value) -> bool {
    config["project"].as_str().is_some_and(|p| !p.is_empty())
}

/// A write to a Doc block (`config` its config): a team Doc's goes through
/// control, so it answers within an agent's limit all told, and a cut one
/// says it may have gone through (Arugula #2415). A library Doc's is this
/// machine's and is never cut.
async fn to_control(
    config: &Value,
    write: impl std::future::Future<Output = Result<Value, String>>,
) -> Result<Value, String> {
    use arugulad_base::control::{agent_call, agent_limit};
    match is_team(config) {
        true => agent_call(agent_limit(), true, write).await?,
        false => write.await,
    }
}

/// `doc fill`: one section of a Doc this caller may drive.
async fn doc_fill(call: &Call<'_>, a: DocFillArgs) -> Out {
    let block = a.block.id()?;
    let p = call.drivable(block).await?;
    if p.info.kind != BlockType::Doc {
        return Err(format!("%{block} isn't a Doc: doc new makes one"));
    }
    let b = call.app().mux.api(|r| Api::Block(block, r)).await.flatten().ok_or_else(|| format!("no block %{block}"))?;
    let args = json!({ "section": a.section, "markdown": a.markdown });
    let out = to_control(&b.config(), b.call_by("doc_fill", args, Some(&call.by()))).await?;
    done(
        format!("Filled {} of Doc %{block} ({} bytes)", a.section, out["bytes"]),
        json!({ "block": block, "section": a.section, "bytes": out["bytes"] }),
    )
}

/// `doc add_section` (#1725): a pending section in a Doc this caller may
/// drive, at the end or beside a named one.
async fn doc_add_section(call: &Call<'_>, a: DocAddSectionArgs) -> Out {
    let block = a.block.id()?;
    let p = call.drivable(block).await?;
    if p.info.kind != BlockType::Doc {
        return Err(format!("%{block} isn't a Doc: doc new makes one"));
    }
    let b = call.app().mux.api(|r| Api::Block(block, r)).await.flatten().ok_or_else(|| format!("no block %{block}"))?;
    let args = json!({ "heading": a.heading, "intent": a.intent, "before": a.before, "after": a.after });
    let out = to_control(&b.config(), b.call_by("doc_add_section", args, Some(&call.by()))).await?;
    done(
        format!(
            "Added section {} {:?} to Doc %{block} at {}: fill it with doc fill",
            out["section"].as_str().unwrap_or_default(),
            out["heading"].as_str().unwrap_or_default(),
            out["position"]
        ),
        json!({ "block": block, "section": out["section"], "heading": out["heading"], "position": out["position"] }),
    )
}

/// `doc rename` (#979): a Doc's title, for the block that shows it or by
/// its id. Renaming isn't filling: any Doc block the caller may see, not
/// only one it opened. A team Doc goes through control, a library Doc's
/// folder is rewritten; an open block follows either way.
async fn doc_rename(call: &Call<'_>, a: DocRenameArgs) -> Out {
    team::title_ok(&a.title)?;
    let title = a.title.trim().to_owned();
    let named = a.doc.trim();
    // A block is %N (or a bare number: a Doc's id is 16 hex digits or pdc_…).
    let block = if named.starts_with('%') || (named.bytes().all(|b| b.is_ascii_digit()) && named.len() < 16) {
        Some(PaneArg::Name(named.to_owned()).id()?)
    } else {
        crate::doc_ops::open_blocks(call.app()).await.get(named).copied()
    };
    if let Some(block) = block {
        let p = call.readable(block).await?;
        if p.info.kind != BlockType::Doc {
            return Err(format!("%{block} isn't a Doc: doc new makes one"));
        }
        let b =
            call.app().mux.api(|r| Api::Block(block, r)).await.flatten().ok_or_else(|| format!("no block %{block}"))?;
        to_control(&b.config(), b.call_by("doc_rename", json!({ "title": title }), Some(&call.by()))).await?;
        return done(format!("Renamed Doc %{block} to {title:?}"), json!({ "block": block, "title": title }));
    }
    // Nothing shows it: the Doc is renamed where it's kept.
    let doc = named.to_owned();
    if doc.starts_with("pdc_") {
        call.owners_own("a team's Doc").await?;
        let chosen = call.chosen_project(None).await?;
        if !chosen.team {
            return Err(format!(
                "no Doc {doc} in the library: a team Doc renames in its team's context (a repo or issue of a team project, or a team machine)"
            ));
        }
        let cloud: Arc<dyn Cloud> = call.app().control.clone();
        let view = team::rename(&*cloud, &chosen.id, &doc, &title).await?;
        return done(
            format!("Renamed Doc {doc} to {:?}", view.doc.title),
            json!({ "doc": doc, "title": view.doc.title }),
        );
    }
    let state = call.app().control.state_dir().to_owned();
    if let Some(to) = crate::docs::library::moved_to(&state, &doc) {
        return Err(format!("Doc {doc} moved to the team's project: rename {} instead", to.id));
    }
    let dir = crate::docs::library::dir(&state, &doc)?;
    if crate::docs::library::read_meta(&dir).is_none() {
        return Err(format!("no Doc {doc} in the library (doc list has them)"));
    }
    let t = title.clone();
    crate::task::spawn_blocking(move || crate::docs::rename_in(&dir, &t)).await.map_err(|e| e.to_string())??;
    done(format!("Renamed Doc {doc} to {title:?}"), json!({ "doc": doc, "title": title }))
}

/// `doc share`: ask the owner to share a Doc this caller may drive, or
/// say what became of the ask. It never publishes: the owner's tap does.
async fn doc_share(call: &Call<'_>, a: DocShareArgs) -> Out {
    let block = a.block.id()?;
    let p = call.drivable(block).await?;
    if p.info.kind != BlockType::Doc {
        return Err(format!("%{block} isn't a Doc: doc new makes one"));
    }
    let b = call.app().mux.api(|r| Api::Block(block, r)).await.flatten().ok_or_else(|| format!("no block %{block}"))?;
    let out = b.call_by("doc_share_ask", json!({}), Some(&call.by())).await?;
    let status = out["status"].as_str().unwrap_or("waiting").to_owned();
    let summary = match status.as_str() {
        "shared" => match out["page"].as_str() {
            Some(page) => format!(
                "Doc %{block} is shared: {} (the team's page is {page})",
                out["url"].as_str().unwrap_or_default()
            ),
            None => format!("Doc %{block} is shared: {}", out["url"].as_str().unwrap_or_default()),
        },
        "team" => format!(
            "Doc %{block} is the team's: its page is {}; this control keeps no public links",
            out["url"].as_str().unwrap_or("not read yet")
        ),
        "waiting" => format!("Asked the user to share Doc %{block}; call share again to see what they chose"),
        "failed" => {
            format!("Sharing Doc %{block} failed: {}", out["why"].as_str().unwrap_or("it didn't go through"))
        }
        "declined" => format!("The user chose not to share Doc %{block} now; sharing again asks again"),
        _ => format!("Nobody answered the ask to share Doc %{block} in time; sharing again asks again"),
    };
    done(summary, out)
}

/// `doc asset`: a picture into a Doc this caller may drive, from a file
/// of the caller's or from base64.
async fn doc_asset(call: &Call<'_>, a: DocAssetArgs) -> Out {
    use base64::Engine;
    let block = a.block.id()?;
    let p = call.drivable(block).await?;
    if p.info.kind != BlockType::Doc {
        return Err(format!("%{block} isn't a Doc: doc new makes one"));
    }
    let cap = crate::docs::ASSET_MAX as u64;
    let data = match (a.path, a.data) {
        (Some(path), None) => {
            // As `attach` reads one: its paths are on its machine, not here.
            if let Some(me) = call.me()
                && call.app().mux.api(|r| Api::MachineOf(me, r)).await.flatten().is_some()
            {
                return Err("this agent runs on a machine of its own: send the file as data".into());
            }
            // The daemon's working directory is not the agent's.
            if !std::path::Path::new(&path).is_absolute() {
                return Err(format!("{path}: give an absolute path, or send data"));
            }
            let size = tokio::fs::metadata(&path).await.map_err(|e| format!("{path}: {e}"))?.len();
            if size > cap {
                return Err(format!("{path} is {size} bytes; a picture is {cap} (2 MB) at most: shrink it"));
            }
            let bytes = tokio::fs::read(&path).await.map_err(|e| format!("{path}: {e}"))?;
            base64::engine::general_purpose::STANDARD.encode(bytes)
        }
        (None, Some(data)) => data,
        _ => return Err("give path or data".into()),
    };
    let b = call.app().mux.api(|r| Api::Block(block, r)).await.flatten().ok_or_else(|| format!("no block %{block}"))?;
    let out = b.call_by("doc_asset_put", json!({ "name": a.name, "data": data }), Some(&call.by())).await?;
    let path = out["path"].as_str().unwrap_or_default().to_owned();
    done(
        format!("Saved {path} in Doc %{block}: show it with ![what it shows]({path}) in a section"),
        json!({ "block": block, "path": path, "mime": out["mime"], "size": out["size"] }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arugula #2005: `doc read` says each section's markdown, what a
    /// pending one is for, and where a long Doc stops.
    #[test]
    fn doc_read_says_the_markdown() {
        let entries = [
            json!({ "id": "s1", "heading": "Open items", "body": "- Ship it\n", "intent": "" }),
            json!({ "id": "s2", "heading": "Hazards", "body": null, "intent": "what could go wrong" }),
        ];
        let (outline, cut) = open_outline(&entries);
        let text = read_text("Chief notes", &outline, cut.as_deref());
        assert_eq!(
            text,
            "# Chief notes\n\n## Open items [s1]\n\n- Ship it\n\n## Hazards [s2]\n\n_(pending: what could go wrong)_\n"
        );

        let long = [
            json!({ "id": "s1", "heading": "A", "body": "x".repeat(OPEN_MARKDOWN_MAX), "intent": "" }),
            json!({ "id": "s2", "heading": "B", "body": "y", "intent": "" }),
        ];
        let (outline, cut) = open_outline(&long);
        let text = read_text("Long", &outline, cut.as_deref());
        assert!(text.contains("## B [s2]\n\n_(left out: too long)_"), "{text}");
        assert!(text.ends_with("The markdown stops before s2 (64 KB at most).\n"), "{text}");
    }

    /// #256: `doc fences` names the Doc's colours, and its drawing, which
    /// uses them, passes the check.
    #[test]
    fn doc_fences_teaches_the_named_colours() {
        let fill = FENCES;
        for name in ["leaf", "pepper", "sky", "plum", "sun", "stone", "ink", "paper", "leaf-soft", "\"colors\""] {
            assert!(fill.contains(name), "{name}");
        }
        assert!(fill.contains("Grey first (stone and ink), one accent per figure") && fill.contains("Text stays ink"));
        let svg = fill.split("```svg Idea to app\n").nth(1).and_then(|s| s.split("\n```").next()).unwrap();
        assert_eq!(crate::docs::embeds::check_svg(svg), Ok(()));
        assert!(svg.contains("fill=\"leaf-soft\"") && !svg.contains('#'), "{svg}");
        for name in ["arugula.copy", "arugula.store", "```prototype", "```chart", "```stats"] {
            assert!(fill.contains(name), "{name}");
        }
    }

    /// Arugula #1764: `doc open` answers with each filled section's markdown,
    /// in order, until 64 KB; from the section that doesn't fit on, none.
    #[test]
    fn open_carries_the_markdown_until_its_cap() {
        let entries = vec![
            json!({ "id": "s1", "heading": "Goal", "body": "One", "intent": "" }),
            json!({ "id": "s2", "heading": "Risks", "body": null, "intent": "what could go wrong" }),
            json!({ "id": "s3", "heading": "Plan", "body": "x".repeat(OPEN_MARKDOWN_MAX - 3), "intent": "" }),
        ];
        let (outline, cut) = open_outline(&entries);
        assert_eq!(cut, None);
        assert_eq!(outline[0]["markdown"], "One");
        assert_eq!((outline[1]["pending"].as_bool(), outline[1].get("markdown")), (Some(true), None));
        assert_eq!(outline[2]["markdown"].as_str().map(str::len), Some(OPEN_MARKDOWN_MAX - 3), "exactly the cap fits");

        let mut over = entries.clone();
        over.push(json!({ "id": "s4", "heading": "Next", "body": "y", "intent": "" }));
        over.push(json!({ "id": "s5", "heading": "Last", "body": "", "intent": "" }));
        let (outline, cut) = open_outline(&over);
        assert_eq!(cut.as_deref(), Some("s4"));
        assert!(outline[3].get("markdown").is_none() && outline[4].get("markdown").is_none(), "none after the cut");
        assert_eq!(outline[4]["pending"], false, "still listed as filled");
    }

    fn chosen(team: bool, rule: arugulad_base::mcp::issues::Rule) -> Chosen {
        Chosen { id: "prj_1".into(), name: "Acme".into(), team, person: None, rule }
    }

    /// aru-139: a team's project is the Doc's home; a personal one never is
    /// (the machine is), and no answer from control is the machine too.
    #[test]
    fn a_team_projects_docs_are_the_teams_and_a_personal_projects_stay_on_the_machine() {
        use arugulad_base::mcp::issues::Rule;
        assert!(matches!(home_of(Ok(chosen(true, Rule::Personal)), false), Home::Team(_)));
        assert!(matches!(home_of(Ok(chosen(true, Rule::Linked("acme/app".into()))), false), Home::Team(_)));
        assert!(matches!(home_of(Ok(chosen(false, Rule::Personal)), false), Home::Library(None)));
        assert!(matches!(home_of(Ok(chosen(false, Rule::Linked("acme/app".into()))), false), Home::Library(None)));
    }

    /// Arugula #1946: a project `doc new` names is the Doc's home when it's a
    /// team's or the owner's own personal one; another account's, or no
    /// answer, makes nothing (never the library instead).
    #[test]
    fn a_named_project_holds_the_doc_when_its_a_team_or_the_owners_own() {
        use arugulad_base::mcp::issues::Rule;
        let personal = |person: Option<&str>| Chosen {
            name: "Factorio mods".into(),
            person: person.map(Into::into),
            ..chosen(false, Rule::Asked)
        };
        assert!(matches!(named_home(Ok(chosen(true, Rule::Asked)), Some("a1")), Home::Team(_)));
        let Home::Team(c) = named_home(Ok(personal(Some("a1"))), Some("a1")) else { panic!("the owner's own refused") };
        assert_eq!(
            made_in(&c),
            "A Doc in your person's personal project Factorio mods, the one you named: show kind place, place overview prj_1, puts it on its Overview"
        );
        let Home::Named(why) = named_home(Ok(personal(Some("a2"))), Some("a1")) else { panic!("another's taken") };
        assert!(why.contains("Factorio mods is someone else's personal project"), "{why}");
        assert!(matches!(named_home(Ok(personal(Some("a1"))), None), Home::Named(_)), "a machine with no owner");
        let Home::Named(why) = named_home(Ok(personal(None)), Some("a1")) else { panic!("an unknown person taken") };
        assert!(why.contains("didn't say whose personal project"), "{why}");
        let Home::Named(why) = named_home(Err("can't reach control".into()), Some("a1")) else { panic!("fell back") };
        assert_eq!(why, "can't reach control");
    }

    /// Arugula #2033: a chief of staff's current project holds its Doc as a
    /// named one does, a personal one too, and the answer says it was the
    /// current one, not one it named.
    #[test]
    fn a_chief_of_staffs_current_personal_project_holds_its_doc() {
        use arugulad_base::mcp::issues::Rule;
        let current = Chosen {
            name: "Factorio mods".into(),
            person: Some("a1".into()),
            ..chosen(false, Rule::Started(String::new()))
        };
        let Home::Team(c) = named_home(Ok(current), Some("a1")) else { panic!("kept on the machine") };
        assert_eq!(
            made_in(&c),
            "A Doc in your person's personal project Factorio mods, your current project: show kind place, place overview prj_1, puts it on its Overview"
        );
    }

    /// Arugula #1649: `private` keeps a Doc in the library whatever the
    /// project, and a team machine, whose Docs are the team's, refuses it.
    #[test]
    fn a_private_doc_is_the_librarys_and_a_team_machine_refuses_it() {
        assert!(matches!(private_home(false), Home::Library(None)));
        let Home::Refused(why) = private_home(true) else { panic!("a team machine made a private Doc") };
        assert!(why.contains("a private Doc is made on your person's own machine"), "{why}");
    }

    /// A personal machine that can't reach control keeps its Docs on the
    /// machine, with the reason.
    #[test]
    fn a_personal_machine_without_control_keeps_the_library_and_says_why() {
        let Home::Library(Some(why)) = home_of(Err("can't reach control".into()), false) else { panic!() };
        assert_eq!(why, "can't reach control");
    }

    /// aru-139: a team machine's Docs are always the team's, so with control
    /// out of reach `new` is refused and nothing goes to the library.
    #[test]
    fn a_team_machine_without_control_refuses_new_and_never_uses_the_library() {
        let Home::Refused(why) = home_of(Err("can't reach control".into()), true) else { panic!("fell back") };
        assert_eq!(
            why,
            "Arugula cloud can't be reached, and a team machine's Docs live in the team's project: try again when it's back."
        );
    }

    /// The answer says which, in the rule's own words.
    #[test]
    fn the_answer_says_the_team_and_the_rule() {
        use arugulad_base::mcp::issues::Rule;
        assert_eq!(
            chosen(true, Rule::Linked("acme/app".into())).team_doc(),
            "A team Doc in Acme: this clone's repo acme/app is linked to it"
        );
        assert_eq!(
            chosen(true, Rule::Started("#9".into())).team_doc(),
            "A team Doc in Acme: you were started on its issue #9"
        );
        assert_eq!(
            chosen(true, Rule::Personal).team_doc(),
            "A team Doc in Acme: this is the team's machine, and no project was named"
        );
    }

    /// The tool says where Docs go, within the limit.
    #[test]
    fn the_tool_text_says_where_docs_go_and_fits() {
        let new = DOC.iter().find(|k| k.name == "new").unwrap().description;
        assert!(new.contains("When the current project (your block's, else your session's, else your clone's repo's, else the default) is a team's, a new Doc goes in it on Arugula; else it stays here."));
        for k in DOC {
            assert!(k.description.chars().count() <= 2048, "{}", k.name);
        }
    }

    /// #606: the description is cut at 2048 characters, so the fences' format
    /// is fetched with `doc fences`: `fill` has to keep naming it.
    #[test]
    fn doc_fill_points_to_the_fences() {
        let fill = DOC.iter().find(|k| k.name == "fill").unwrap().description;
        for name in ["fences", "prototype", "arugula.copy", "arugula.store"] {
            assert!(fill.contains(name), "{name}");
        }
        assert!(DOC.iter().any(|k| k.name == "fences"));
    }

    /// #828: `layout` is an enum of the three names in the generated schema,
    /// not a free string, and `sections` may be left out.
    #[test]
    fn doc_new_takes_a_layout_of_three_names() {
        let new = DOC.iter().find(|k| k.name == "new").unwrap();
        let schema = serde_json::to_value((new.schema)().as_ref()).unwrap().to_string();
        assert!(schema.contains(r#""enum":["doc","tabs","prototype"]"#), "{schema}");
        let a: DocNewArgs = serde_json::from_value(json!({ "title": "T", "layout": "prototype" })).unwrap();
        assert!(a.sections.is_empty() && a.layout == DocLayoutArg::Prototype);
        let a: DocNewArgs = serde_json::from_value(json!({ "title": "T", "sections": [] })).unwrap();
        assert!(a.layout == DocLayoutArg::Doc);
        let e = serde_json::from_value::<DocNewArgs>(json!({ "title": "T", "layout": "slides" }))
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("doc") && e.contains("tabs") && e.contains("prototype"), "{e}");
    }

    /// #1725: `add_section` is in the tool, with a place that is before or
    /// after and never both in its schema, and its text fits.
    #[test]
    fn doc_add_section_is_a_kind_with_a_place() {
        let k = DOC.iter().find(|k| k.name == "add_section").unwrap();
        for word in ["before or after", "id or heading", "not both"] {
            assert!(k.description.contains(word), "{word}");
        }
        let schema = serde_json::to_value((k.schema)().as_ref()).unwrap().to_string();
        for field in ["block", "heading", "intent", "before", "after"] {
            assert!(schema.contains(&format!("\"{field}\"")), "{field}");
        }
        let a: DocAddSectionArgs = serde_json::from_value(json!({ "block": "%1", "heading": "H" })).unwrap();
        assert!(a.before.is_none() && a.after.is_none() && a.intent.is_empty());
    }
}
