//! A team's Doc as a block (Arugula #862, aru-139): in a team's context a Doc
//! lives in the team's project on Arugula's cloud, not in the library, and this
//! block shows and fills it through control, as its owner's agent.
//!
//! Config `{doc, project, project_name?, title}`: `doc` is the Doc's `pdc_` id
//! and `project` its project's, chosen once by `doc new` and kept, so the
//! block survives a restart. **Nothing here touches `<state>/docs/`**: that
//! stays the library's. The one thing kept is the last Doc read, in the
//! block's own folder, so a restart with control out of reach still shows it.
//!
//! **The state** is the library Doc's (`title`, `entries`, `assets`, `rev`,
//! `layout`, `made`, `updated`, `by`), read from the platform's `DocView`,
//! plus `team: {project, name, link, offline}` and `platform: true`, which
//! the Doc's bar reads as "has a page the team opens".
//!
//! **Reading:** one GET when the block opens and when a client draws it, then
//! every [`POLL`] while one does. A Doc's thread announces a change to the
//! people on the page, but the daemon holds no subscription to a thread, so
//! it reads again instead; each write of its own is answered with the whole
//! Doc, which it takes as it is, so a run of fills reads nothing.
//!
//! **Writing** goes through the PUT routes, one at a time, with the project
//! and id the block has: never a lookup per fill. A refusal (no `docs.write`,
//! a viewer, a copy) is control's own sentence and the Doc is never written
//! to the machine instead. With control out of reach the block shows what it
//! last read, says "Offline: read-only", and a write fails with that.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use arugula_control_wire::project_docs::{
    AssetData, DocView, DocWrite, NewDoc, NewSection, PublicLink, PublicMake, PublicServed, agent_project_doc,
    agent_project_doc_asset, agent_project_doc_public, agent_project_docs,
};
use arugula_proto::{BlockType, api::DocLayout, fs::READ_MAX};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::OnceLock;

use super::{
    ASSET_MAX, Changed, Entry, HEADING_MAX, SECTION_MAX, SECTIONS_MAX, assets, embeds, hash,
    link::{self, Fail, Manifest, ManifestAsset, ManifestEntry, PART_PLAIN, Remote},
    markdown,
};
use crate::{
    block::{Block, BlockCtx, Summary, no_method},
    store::{private_dir, write_atomic},
};

/// What a team Doc says while control is out of reach, and what a write then
/// begins with.
pub const OFFLINE: &str = "Offline: read-only";
/// How often a block a client draws reads its Doc again.
const POLL: Duration = Duration::from_secs(30);
/// Two reads closer than this are one: a client drawing it again at once
/// reads nothing.
const SETTLED: Duration = Duration::from_secs(3);
/// The last Doc read, in the block's own folder.
const CACHE: &str = "team-doc.json";

// ------------------------------------------------------------------ cloud

/// Why a call to control didn't give an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Control couldn't be reached, or this machine isn't in it: what the
    /// block shows offline. The words say why.
    Offline(String),
    /// What control said (its own sentence, as it is).
    Said(String),
    /// What control said of a Doc it hasn't got (a 404): a move's undo
    /// takes that as done (Arugula #863).
    Gone(String),
}

impl Refused {
    /// What an agent is told.
    pub fn sentence(&self) -> String {
        match self {
            Refused::Offline(why) => format!("{OFFLINE}: {why}"),
            Refused::Said(said) | Refused::Gone(said) => said.clone(),
        }
    }
}

/// A call's body.
pub enum Body {
    None,
    Json(Value),
    Bytes(Vec<u8>),
}

/// Control's platform routes as the Doc block calls them. `Control` is the
/// real one; tests put a fake that remembers what it was sent.
pub trait Cloud: Send + Sync {
    fn call(&self, method: &'static str, path: String, body: Body) -> BoxFuture<'_, Result<Value, Refused>>;
}

impl Cloud for crate::control::Control {
    fn call(&self, method: &'static str, path: String, body: Body) -> BoxFuture<'_, Result<Value, Refused>> {
        use crate::control::CloudRefused as C;
        Box::pin(async move {
            let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| Refused::Said(e.to_string()))?;
            let got = match body {
                // A read doesn't wait out a maintenance window: the block
                // shows what it has. It ends by an agent's call's end
                // (Arugula #2415).
                Body::None if method == "GET" => self.cloud_read_now(&path).await,
                Body::None => self.cloud(m, &path, None).await,
                Body::Json(v) => self.cloud(m, &path, Some(&v)).await,
                Body::Bytes(b) => self.cloud_bytes(m, &path, b).await,
            };
            got.map_err(|e| match e {
                C::NotJoined | C::Unreachable(_) | C::Maintenance => Refused::Offline(e.to_string()),
                C::Said { status: 404, said, .. } => Refused::Gone(said),
                C::Said { said, .. } => Refused::Said(said),
                other => Refused::Said(other.to_string()),
            })
        })
    }
}

static CLOUD: OnceLock<Arc<dyn Cloud>> = OnceLock::new();

/// The daemon's control, for team Doc blocks made after this.
pub fn init(control: Arc<crate::control::Control>) {
    let _ = CLOUD.set(control);
}

fn cloud() -> Option<Arc<dyn Cloud>> {
    CLOUD.get().cloned()
}

// ------------------------------------------------------------------- make

/// Who makes a team Doc: the session's name (#1258: a comment on the Doc
/// mentions it) and its Claude Code conversation (Arugula #1933: a comment
/// reaches the pane holding it, whatever the session is called by then).
#[derive(Debug, Default, Clone)]
pub struct Maker {
    pub session: Option<String>,
    pub conversation: Option<String>,
}

/// `doc new` in a team's project: the Doc made at once, its sections
/// pending (or written, where the caller had the Markdown), as the owner's
/// agent, by `maker`. Control's own sentence on a refusal.
pub async fn make(
    cloud: &dyn Cloud,
    project: &str,
    title: &str,
    sections: &[(String, String)],
    layout: &str,
    maker: Maker,
) -> Result<DocView, String> {
    let new = NewDoc {
        title: title.to_owned(),
        sections: sections
            .iter()
            .map(|(heading, intent)| NewSection { heading: heading.clone(), intent: intent.clone(), markdown: None })
            .collect(),
        layout: Some(layout.to_owned()).filter(|l| l != "doc"),
        moved_from: None,
        session: maker.session,
        conversation: maker.conversation,
    };
    let body = serde_json::to_value(new).map_err(|e| e.to_string())?;
    let got = cloud.call("POST", agent_project_docs(project), Body::Json(body)).await.map_err(|e| e.sentence())?;
    serde_json::from_value(got).map_err(|e| format!("control's answer isn't a Doc: {e}"))
}

/// A team Doc renamed, as the owner's agent (#979). Control's own sentence
/// on a refusal.
pub async fn rename(cloud: &dyn Cloud, project: &str, id: &str, title: &str) -> Result<DocView, String> {
    title_ok(title)?;
    let body = serde_json::to_value(DocWrite { title: Some(title.trim().to_owned()), ..Default::default() })
        .map_err(|e| e.to_string())?;
    let got = cloud.call("PUT", agent_project_doc(project, id), Body::Json(body)).await.map_err(|e| e.sentence())?;
    serde_json::from_value(got).map_err(|e| format!("control's answer isn't a Doc: {e}"))
}

/// A team Doc, read: for `doc open` of a `pdc_` id.
pub async fn read(cloud: &dyn Cloud, project: &str, id: &str) -> Result<DocView, String> {
    fetch(cloud, project, id).await.map_err(|e| e.sentence())
}

/// [`read`], with control's refusal as it came: a Doc not in `project` is
/// [`Refused::Gone`].
pub async fn fetch(cloud: &dyn Cloud, project: &str, id: &str) -> Result<DocView, Refused> {
    let got = cloud.call("GET", agent_project_doc(project, id), Body::None).await?;
    serde_json::from_value(got).map_err(|e| Refused::Said(format!("control's answer isn't a Doc: {e}")))
}

// ------------------------------------------------------------------ block

/// What the block has read.
#[derive(Default)]
struct State {
    title: String,
    view: Option<DocView>,
    /// Why control couldn't be reached at the last try.
    offline: Option<String>,
    /// The Doc can't be read at all (gone, or its owner no longer reads
    /// its project): control's words.
    error: Option<String>,
    /// Counts what clients are shown: it moves with every change, a read
    /// that found nothing new aside.
    rev: u64,
}

pub struct Team {
    me: Weak<Team>,
    project: String,
    name: String,
    id: String,
    cloud: Option<Arc<dyn Cloud>>,
    /// The owner's share card (`team_ask.rs`).
    pub(super) card: super::ask::Card,
    /// Control's Doc links, for the public link's parts (Arugula #871).
    remote: Mutex<Option<Arc<dyn Remote>>>,
    changed: Changed,
    cache: Option<PathBuf>,
    state: Mutex<State>,
    /// Orders the writes: each is answered with the whole Doc, and the last
    /// answer is what the block holds.
    io: tokio::sync::Mutex<()>,
    sent: Mutex<Vec<u64>>,
    /// Some client draws it now.
    shown: AtomicBool,
    /// When it was last read (ms since it was made, so a clock isn't kept).
    read_at: Mutex<Option<std::time::Instant>>,
    /// Reads made, for a test to say a run of fills made none.
    reads: AtomicU64,
}

impl Team {
    pub fn new(
        project: String,
        name: String,
        id: String,
        title: String,
        cloud: Option<Arc<dyn Cloud>>,
        changed: Changed,
        cache: Option<PathBuf>,
    ) -> Arc<Team> {
        let mut state = State { title: title.trim().to_owned(), ..Default::default() };
        // What it last read, from before a restart.
        if let Some(view) = cache
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<DocView>(&b).ok())
            .filter(|v| v.doc.id == id && v.doc.project == project)
        {
            state.title = view.doc.title.clone();
            state.view = Some(view);
        }
        Arc::new_cyclic(|me| Team {
            me: me.clone(),
            project,
            name,
            id,
            cloud,
            card: Default::default(),
            remote: Mutex::new(link::remote()),
            changed,
            cache,
            state: Mutex::new(state),
            io: tokio::sync::Mutex::new(()),
            sent: Mutex::new(Vec::new()),
            shown: AtomicBool::new(false),
            read_at: Mutex::new(None),
            reads: AtomicU64::new(0),
        })
    }

    /// Read it now, and again while a client draws it.
    pub fn start(&self, rt: &tokio::runtime::Handle) {
        let me = self.me.clone();
        rt.spawn(async move {
            if let Some(t) = me.upgrade() {
                let _ = t.refresh().await;
            }
            loop {
                tokio::time::sleep(POLL).await;
                let Some(t) = me.upgrade() else { break };
                if t.shown.load(Ordering::Relaxed) {
                    let _ = t.refresh().await;
                }
            }
        });
    }

    #[cfg(test)]
    fn set_remote(&self, r: Arc<dyn Remote>) {
        *self.remote.lock().unwrap() = Some(r);
    }

    fn cloud(&self) -> Result<&Arc<dyn Cloud>, String> {
        self.cloud
            .as_ref()
            .ok_or_else(|| Refused::Offline("this machine hasn't joined Arugula cloud".into()).sentence())
    }

    /// Take a Doc control gave: the newer one wins (a read that started
    /// before a write may arrive after it).
    fn adopt(&self, view: DocView) {
        {
            let mut st = self.state.lock().unwrap();
            if st.view.as_ref().is_some_and(|v| v.doc.rev > view.doc.rev) {
                return;
            }
            st.title = view.doc.title.clone();
            st.offline = None;
            st.error = None;
            st.view = Some(view.clone());
            st.rev += 1;
        }
        if let Some(path) = &self.cache {
            // The public link's key is the platform's and the person's
            // to read, never this folder's.
            let bytes = serde_json::to_vec(&DocView { public: None, ..view.clone() }).unwrap_or_default();
            if let Some(dir) = path.parent() {
                let _ = private_dir(dir);
            }
            let _ = write_atomic(path, &bytes);
        }
        (self.changed)();
    }

    /// Control couldn't be reached: say so, keeping what was read.
    fn offline(&self, why: &str) {
        let mut st = self.state.lock().unwrap();
        if st.offline.as_deref() == Some(why) {
            return;
        }
        st.offline = Some(why.to_owned());
        st.rev += 1;
        drop(st);
        (self.changed)();
    }

    /// Read the Doc again.
    pub async fn refresh(&self) -> Result<(), String> {
        let cloud = self.cloud()?;
        *self.read_at.lock().unwrap() = Some(std::time::Instant::now());
        self.reads.fetch_add(1, Ordering::Relaxed);
        match cloud.call("GET", agent_project_doc(&self.project, &self.id), Body::None).await {
            Ok(v) => {
                self.adopt(serde_json::from_value(v).map_err(|e| format!("control's answer isn't a Doc: {e}"))?);
                Ok(())
            }
            Err(Refused::Offline(why)) => {
                self.offline(&why);
                Err(Refused::Offline(why).sentence())
            }
            Err(Refused::Said(said) | Refused::Gone(said)) => {
                let mut st = self.state.lock().unwrap();
                st.error = Some(said.clone());
                st.rev += 1;
                drop(st);
                (self.changed)();
                Err(said)
            }
        }
    }

    /// A write's answer: the Doc, or what to tell the agent.
    async fn put(&self, w: DocWrite) -> Result<DocView, String> {
        let cloud = self.cloud()?;
        let body = serde_json::to_value(w).map_err(|e| e.to_string())?;
        match cloud.call("PUT", agent_project_doc(&self.project, &self.id), Body::Json(body)).await {
            Ok(v) => {
                let view: DocView =
                    serde_json::from_value(v).map_err(|e| format!("control's answer isn't a Doc: {e}"))?;
                self.adopt(view.clone());
                Ok(view)
            }
            Err(Refused::Offline(why)) => {
                self.offline(&why);
                Err(Refused::Offline(why).sentence())
            }
            Err(e) => Err(e.sentence()),
        }
    }

    /// A block opened a moment ago may not have read its Doc yet: a write
    /// reads it first rather than being refused (Arugula #1764). A read that
    /// fails leaves the reason for the write's checks to give.
    async fn read_first(&self) {
        let unread = {
            let st = self.state.lock().unwrap();
            st.view.is_none() && st.error.is_none()
        };
        if unread {
            let _ = self.refresh().await;
        }
    }

    /// The sections' ids and headings, as the Doc has them now: `doc_outline`
    /// of a Doc `doc new` made reads it, so `doc new` answers as it does for a
    /// library Doc.
    async fn outline(&self) -> Result<Value, String> {
        self.refresh().await?;
        let st = self.state.lock().unwrap();
        let sections: Vec<Value> = st
            .view
            .iter()
            .flat_map(|v| v.sections.iter())
            .map(|s| json!({ "id": s.id, "heading": s.heading }))
            .collect();
        Ok(json!({ "sections": sections }))
    }

    /// `doc_rename`: the title alone, as one PUT (#979). The block shows
    /// control's answer.
    async fn rename(&self, title: &str) -> Result<Value, String> {
        title_ok(title)?;
        let _io = self.io.lock().await;
        let w = DocWrite { title: Some(title.trim().to_owned()), ..Default::default() };
        let view = self.put(w).await?;
        Ok(json!({ "title": view.doc.title }))
    }

    /// `doc_fill`: one section's body. The same checks as a library Doc's,
    /// made here on what the block has read, so a bad fence is one line and
    /// nothing is sent; then one PUT.
    async fn fill(&self, section: &str, md: &str) -> Result<Value, String> {
        self.read_first().await;
        let _io = self.io.lock().await;
        self.check_fill(section, md)?;
        let w = DocWrite { section: Some(section.to_owned()), markdown: Some(md.to_owned()), ..Default::default() };
        self.put(w).await?;
        Ok(json!({ "section": section, "bytes": md.len() }))
    }

    /// `doc_add_section` (#1725): a pending section at the end, one PUT.
    /// A place (before, after) is resolved here, by the library Docs' rules,
    /// to a section's id, so the wire carries ids only. A platform that
    /// predates them ignores the fields and appends.
    async fn add_section(&self, a: super::Added) -> Result<Value, String> {
        self.read_first().await;
        let _io = self.io.lock().await;
        let (heading, intent) = (a.heading.trim(), a.intent.trim());
        super::check_added(heading, intent)?;
        let (before, after, known) = {
            let st = self.state.lock().unwrap();
            if let Some(e) = &st.error {
                return Err(e.clone());
            }
            let Some(view) = &st.view else {
                return Err(match &st.offline {
                    Some(why) => Refused::Offline(why.clone()).sentence(),
                    None => "this Doc hasn't been read yet: try again in a moment".into(),
                });
            };
            if view.doc.layout.as_deref() == Some("prototype") {
                return Err("a prototype Doc has one section".into());
            }
            if view.sections.len() >= SECTIONS_MAX {
                return Err(format!("a Doc has at most {SECTIONS_MAX} sections, and this one has them"));
            }
            let at = super::insert_at(view.sections.iter().map(|s| (s.id.as_str(), s.heading.as_str())), &a)?;
            // The section the place is next to, by id.
            let (before, after) = match (&a.before, &a.after) {
                (Some(_), _) => (view.sections.get(at).map(|s| s.id.clone()), None),
                (_, Some(_)) => (None, view.sections.get(at - 1).map(|s| s.id.clone())),
                _ => (None, None),
            };
            (before, after, view.sections.iter().map(|s| s.id.clone()).collect::<Vec<_>>())
        };
        let w = DocWrite {
            heading: Some(heading.to_owned()),
            intent: Some(intent.to_owned()),
            before,
            after,
            ..Default::default()
        };
        let view = self.put(w).await?;
        // The one section that wasn't there: where the platform put it.
        let at = view.sections.iter().position(|s| !known.contains(&s.id)).unwrap_or(view.sections.len() - 1);
        let id = view.sections[at].id.clone();
        Ok(json!({ "section": id, "heading": heading, "position": at + 1 }))
    }

    fn check_fill(&self, section: &str, md: &str) -> Result<(), String> {
        let st = self.state.lock().unwrap();
        if let Some(e) = &st.error {
            return Err(e.clone());
        }
        let Some(view) = &st.view else {
            // Nothing read yet (control was out of reach as it opened).
            return Err(match &st.offline {
                Some(why) => Refused::Offline(why.clone()).sentence(),
                None => "this Doc hasn't been read yet: try again in a moment".into(),
            });
        };
        let Some(at) = view.sections.iter().position(|s| s.id == section) else {
            let ids: Vec<&str> = view.sections.iter().map(|s| s.id.as_str()).collect();
            return Err(format!("this Doc has no section {section:?}; it has {}", ids.join(", ")));
        };
        if md.trim().is_empty() {
            return Err(format!("section {section} is empty: give its Markdown"));
        }
        if view.doc.layout.as_deref() == Some("prototype") {
            embeds::check_prototype_only(md)
                .map_err(|e| format!("section {section}: {e}; the section is unchanged"))?;
        }
        let pictures: Vec<assets::Asset> = view
            .assets
            .iter()
            .map(|a| assets::Asset {
                name: a.name.clone(),
                mime: assets::named_mime(&a.name).unwrap_or("image/png"),
                size: a.size,
                rev: a.rev,
            })
            .collect();
        embeds::check(md, &pictures).map_err(|e| format!("section {section}: {e}; the section is unchanged"))?;
        if md.len() > SECTION_MAX {
            return Err(format!(
                "section {section} is {} bytes; the cap is {SECTION_MAX} (64 KB): split it or shorten it",
                md.len()
            ));
        }
        let others: usize = view
            .sections
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, s)| s.body.as_ref().map_or(0, String::len))
            .sum();
        if (others + md.len()) as u64 > READ_MAX {
            return Err(format!(
                "the Doc would be {} bytes; the cap is {READ_MAX} (1 MiB): shorten a section",
                others + md.len()
            ));
        }
        Ok(())
    }

    /// `doc_asset_put`: a picture, by name; a name already kept is replaced.
    async fn asset_put(&self, name: &str, data: &str) -> Result<Value, String> {
        assets::check_name(name)?;
        if data.len() > ASSET_MAX / 3 * 4 + 8 {
            return Err(format!("{name} is too big; the cap is {ASSET_MAX} bytes (2 MB): shrink it"));
        }
        let Some(bytes) = crate::agent::images::decode(data) else { return Err(assets::not_a_picture(name, data)) };
        if bytes.len() > ASSET_MAX {
            return Err(format!("{name} is {} bytes; the cap is {ASSET_MAX} (2 MB): shrink it", bytes.len()));
        }
        let mime = assets::kind_of(name, &bytes)?;
        let _io = self.io.lock().await;
        {
            let st = self.state.lock().unwrap();
            if let Some(view) = &st.view {
                if let Some(a) = view.assets.iter().find(|a| a.name != name && a.name.eq_ignore_ascii_case(name)) {
                    return Err(format!("the Doc has {} already: use that name to replace it", a.name));
                }
                assets::check_room(view.assets.iter().map(|a| (a.name.as_str(), a.size)), name, bytes.len() as u64)?;
            }
        }
        let size = bytes.len() as u64;
        let path = agent_project_doc_asset(&self.project, &self.id, name);
        let got = match self.cloud()?.call("PUT", path, Body::Bytes(bytes)).await {
            Ok(v) => v,
            Err(Refused::Offline(why)) => {
                self.offline(&why);
                return Err(Refused::Offline(why).sentence());
            }
            Err(e) => return Err(e.sentence()),
        };
        let put: arugula_control_wire::project_docs::Asset =
            serde_json::from_value(got).map_err(|e| format!("control's answer isn't a picture: {e}"))?;
        // The Doc has it now: take that without another read.
        let view = {
            let st = self.state.lock().unwrap();
            st.view.clone()
        };
        if let Some(mut view) = view {
            match view.assets.iter().position(|a| a.name == put.name) {
                Some(i) => view.assets[i] = put.clone(),
                None => {
                    view.assets.push(put.clone());
                    view.assets.sort_by(|a, b| a.name.cmp(&b.name));
                }
            }
            view.doc.rev += 1;
            self.adopt(view);
        }
        Ok(json!({ "name": name, "path": format!("assets/{name}"), "mime": mime, "size": size, "rev": put.rev }))
    }

    /// `doc_asset`: a picture's type and bytes, for a client to show.
    async fn asset(&self, name: &str) -> Result<Value, String> {
        let known = self.state.lock().unwrap().view.as_ref().is_some_and(|v| v.assets.iter().any(|a| a.name == name));
        if !known {
            return Err(format!("this Doc has no asset {name:?}"));
        }
        let path = agent_project_doc_asset(&self.project, &self.id, name);
        let got = self.cloud()?.call("GET", path, Body::None).await.map_err(|e| e.sentence())?;
        let data: AssetData =
            serde_json::from_value(got).map_err(|e| format!("control's answer isn't a picture: {e}"))?;
        Ok(json!({ "mime": data.mime, "data": data.data }))
    }

    /// The Doc's public link as the platform has it, once it has been read.
    fn public(&self) -> Option<PublicLink> {
        self.state.lock().unwrap().view.as_ref().and_then(|v| v.public.clone())
    }

    fn remote(&self) -> Result<Arc<dyn Remote>, String> {
        self.remote.lock().unwrap().clone().ok_or_else(|| crate::control::DOC_NOT_JOINED.to_owned())
    }

    /// The URL of a link anyone can open: the viewer, the id and the key
    /// in the fragment.
    fn url(viewer: &str, p: &PublicLink) -> String {
        format!("{viewer}/{}#k={}", p.id, p.key)
    }

    /// One call to the platform's public-link route.
    async fn public_call<B: serde::Serialize>(&self, method: &'static str, body: Option<&B>) -> Result<Value, String> {
        let path = agent_project_doc_public(&self.project, &self.id);
        let body = match body {
            Some(b) => Body::Json(serde_json::to_value(b).map_err(|e| e.to_string())?),
            None => Body::None,
        };
        match self.cloud()?.call(method, path, body).await {
            Ok(v) => Ok(v),
            Err(Refused::Offline(why)) => {
                self.offline(&why);
                Err(Refused::Offline(why).sentence())
            }
            Err(e) => Err(e.sentence()),
        }
    }

    /// The Doc as a snapshot: its sections and its pictures, as the
    /// platform has them now.
    async fn plain(&self, view: &DocView) -> Result<Vec<u8>, String> {
        let (mut assets, mut blobs) = (Vec::new(), Vec::new());
        for a in &view.assets {
            let path = agent_project_doc_asset(&self.project, &self.id, &a.name);
            let got = self.cloud()?.call("GET", path, Body::None).await.map_err(|e| e.sentence())?;
            let data: AssetData =
                serde_json::from_value(got).map_err(|e| format!("control's answer isn't a picture: {e}"))?;
            let bytes = STANDARD.decode(&data.data).map_err(|_| format!("the picture {} isn't base64", a.name))?;
            assets.push(ManifestAsset { name: a.name.clone(), mime: data.mime, size: bytes.len() as u64 });
            blobs.push(bytes);
        }
        let manifest = Manifest {
            title: view.doc.title.clone(),
            layout: DocLayout::from_name(view.doc.layout.as_deref().unwrap_or("doc")),
            made: Some(view.doc.created_at),
            updated: Some(view.doc.updated_at),
            entries: view
                .sections
                .iter()
                .map(|s| ManifestEntry {
                    id: s.id.clone(),
                    heading: s.heading.clone(),
                    intent: s.intent.clone(),
                    body: s.body.clone(),
                })
                .collect(),
            assets,
        };
        Ok(link::snapshot(&manifest, &blobs))
    }

    /// `doc_share` and `doc_share_update` (Arugula #871): make the Doc's
    /// public link, or put what the Doc says now to the one it has. The
    /// platform keeps the key and says the id; this machine seals the
    /// snapshot and puts it to control; the platform is told which version
    /// is served. `{url, page, ver}`; the URL has the key.
    async fn share(&self, update: bool) -> Result<Value, String> {
        let _io = self.io.lock().await;
        let remote = self.remote()?;
        let viewer = remote.viewer().await?;
        self.refresh().await?;
        let view = self.state.lock().unwrap().view.clone().ok_or("this Doc can't be read")?;
        let served = view.public.as_ref().is_some_and(|p| p.ver > 0);
        if served && !update {
            return Err("this Doc is already shared: use Update to change what its link shows".into());
        }
        if !served && update {
            return Err("this Doc isn't shared: use Share link first".into());
        }
        let plain = self.plain(&view).await?;
        let made = self.public_call::<PublicMake>("PUT", Some(&PublicMake::default())).await?;
        let link: PublicLink =
            serde_json::from_value(made).map_err(|e| format!("control's answer isn't a link: {e}"))?;
        let key: [u8; 32] = URL_SAFE_NO_PAD
            .decode(&link.key)
            .ok()
            .and_then(|k| k.try_into().ok())
            .ok_or("the link's key isn't one: unshare the Doc and share it again")?;
        let ver = link.ver + 1;
        let mut nonce = || crate::push::random::<12>();
        let pushed = link::push_version(
            &*remote,
            &link.id,
            &key,
            ver,
            plain,
            PART_PLAIN,
            &mut nonce,
            (link.ver > 0).then_some(0),
            false,
        )
        .await;
        match pushed {
            Ok(_) => {}
            Err(Fail::Gone) => {
                // Control doesn't have it any more: the platform forgets it too.
                let _ = self.public_call::<()>("DELETE", None).await;
                let _ = self.refresh().await;
                return Err(link::UNSHARED_ELSEWHERE.into());
            }
            Err(Fail::Said(e)) => return Err(e),
        }
        let served = PublicServed { ver, rev: view.doc.rev };
        let got = self.public_call("POST", Some(&served)).await?;
        let link: PublicLink =
            serde_json::from_value(got).map_err(|e| format!("control's answer isn't a link: {e}"))?;
        let _ = self.refresh().await;
        Ok(json!({ "url": Self::url(&viewer, &link), "page": view.link, "ver": ver }))
    }

    /// `doc_unshare`: with an `id`, only if that is this Doc's link. Control
    /// takes the link down (a 404 is as good), then the platform forgets it.
    async fn unshare(&self, id: Option<String>) -> Result<Value, String> {
        let _io = self.io.lock().await;
        self.refresh().await?;
        let Some(link) = self.public() else {
            return if id.is_some() { Ok(json!({ "other": true })) } else { Err("this Doc isn't shared".into()) };
        };
        if id.as_ref().is_some_and(|i| *i != link.id) {
            return Ok(json!({ "other": true }));
        }
        let (status, v) = self.remote()?.call("DELETE", format!("/api/doc-links/{}", link.id), vec![]).await?;
        if status != 200 && status != 404 {
            return Err(link::refused(status, &v));
        }
        self.public_call::<()>("DELETE", None).await?;
        let _ = self.refresh().await;
        Ok(json!({}))
    }

    /// `doc_shares`, for the bar: the public link and the team's page.
    async fn shares(&self) -> Result<Value, String> {
        let _ = self.refresh().await;
        let page = self.link();
        let Some(link) = self.public().filter(|p| p.ver > 0) else {
            return Ok(match self.remote() {
                Ok(r) => match r.viewer().await {
                    Ok(_) => json!({ "shared": null, "can": true, "platform": page }),
                    Err(why) => json!({ "shared": null, "can": false, "why": why, "platform": page }),
                },
                Err(why) => json!({ "shared": null, "can": false, "why": why, "platform": page }),
            });
        };
        let viewer = self.remote()?.viewer().await?;
        Ok(json!({
            "url": Self::url(&viewer, &link), "made": link.updated_at, "updated": link.updated_at, "platform": page,
        }))
    }

    /// The Doc's page on the platform's page, once it has been read.
    fn link(&self) -> Option<String> {
        self.state.lock().unwrap().view.as_ref().and_then(|v| v.link.clone())
    }

    fn entries(view: &DocView) -> Vec<Entry> {
        view.sections
            .iter()
            .map(|s| Entry {
                id: s.id.clone(),
                heading: s.heading.clone(),
                intent: s.intent.clone(),
                body: s.body.clone(),
                rev: s.rev,
            })
            .collect()
    }

    fn state_json(&self) -> Value {
        let st = self.state.lock().unwrap();
        let team = |link: Option<String>, writer: bool| json!({ "project": self.project, "name": self.name, "link": link, "offline": st.offline, "writer": writer });
        let Some(view) = &st.view else {
            let mut v = json!({
                "title": st.title, "entries": [], "entries_from": 0, "assets": [], "rev": st.rev, "doc": self.id,
                "team": team(None, false),
            });
            if let Some(e) = &st.error {
                v["error"] = json!(e);
            }
            return v;
        };
        let mut v = json!({
            "title": st.title, "entries": Self::entries(view), "entries_from": 0, "assets": view.assets,
            "rev": st.rev, "doc": self.id,
            // A public link shows as a library Doc's does (Arugula #871),
            // without its key: the bar's Update reads `shared_older`.
            "shared": view.public.as_ref().filter(|p| p.ver > 0).map(|p| json!({ "made": p.updated_at, "updated": p.updated_at })),
            "shared_older": view.public.as_ref().is_some_and(|p| p.ver > 0 && p.behind),
            "made": view.doc.created_at, "updated": view.doc.updated_at,
            "by": view.doc.agent.as_ref().map(|a| a.machine_name.clone()).unwrap_or_else(|| view.doc.author.clone()),
            "team": team(view.link.clone(), view.writer),
        });
        // The team's page is what the bar's Copy link and Open use.
        if view.link.is_some() {
            v["platform"] = json!(true);
        }
        if let Some(l) = view.doc.layout.as_deref().filter(|l| *l != "doc") {
            v["layout"] = json!(l);
        }
        if let Some(e) = &st.error {
            v["error"] = json!(e);
        }
        v
    }
}

impl Block for Team {
    fn kind(&self) -> BlockType {
        BlockType::Doc
    }

    fn config(&self) -> Value {
        json!({
            "doc": self.id, "project": self.project, "project_name": self.name,
            "title": self.state.lock().unwrap().title,
        })
    }

    fn state(&self) -> Value {
        self.state_json()
    }

    fn state_and_changed(&self) -> Option<(Value, u64)> {
        let state = self.state_json();
        let hashes: Vec<u64> =
            state["entries"].as_array().map(|es| es.iter().map(|e| hash(&e.to_string())).collect()).unwrap_or_default();
        let mut sent = self.sent.lock().unwrap();
        let same = hashes.iter().zip(sent.iter()).take_while(|(a, b)| a == b).count();
        *sent = hashes;
        Some((state, same as u64))
    }

    fn text(&self) -> String {
        let st = self.state.lock().unwrap();
        match (&st.error, &st.view) {
            (Some(e), _) => format!("{e}\n"),
            (None, Some(v)) => markdown(&st.title, &Self::entries(v)),
            (None, None) => markdown(&st.title, &[]),
        }
    }

    fn call(&self, method: &str, args: Value) -> BoxFuture<'static, Result<Value, String>> {
        self.call_by(method, args, None)
    }

    fn call_by(&self, method: &str, args: Value, by: Option<&str>) -> BoxFuture<'static, Result<Value, String>> {
        let me = self.me.upgrade();
        match method {
            // `doc new` made it through control: read what it made.
            "doc_outline" => Box::pin(async move { me.ok_or("closed")?.outline().await }),
            "doc_fill" => {
                let section = args["section"].as_str().unwrap_or_default().to_owned();
                let markdown = args["markdown"].as_str().map(str::to_owned);
                Box::pin(async move {
                    let me = me.ok_or("closed")?;
                    let markdown = markdown.ok_or("doc_fill needs {section, markdown}")?;
                    me.fill(&section, &markdown).await
                })
            }
            "doc_add_section" => {
                let added = super::Added::from_json(&args);
                Box::pin(async move {
                    let me = me.ok_or("closed")?;
                    me.add_section(added?).await
                })
            }
            "doc_rename" => {
                let title = args["title"].as_str().map(str::to_owned);
                Box::pin(async move {
                    let me = me.ok_or("closed")?;
                    me.rename(&title.ok_or("doc_rename needs {title}")?).await
                })
            }
            "doc_asset_put" => {
                let name = args["name"].as_str().map(str::to_owned);
                let data = args["data"].as_str().map(str::to_owned);
                Box::pin(async move {
                    let me = me.ok_or("closed")?;
                    let (Some(name), Some(data)) = (name, data) else {
                        return Err("doc_asset_put needs {name, data}".into());
                    };
                    me.asset_put(&name, &data).await
                })
            }
            "doc_asset" => {
                let name = args["name"].as_str().map(str::to_owned);
                Box::pin(async move {
                    let me = me.ok_or("closed")?;
                    me.asset(&name.ok_or("doc_asset needs {name}")?).await
                })
            }
            // `doc share`: the public link and the team's page.
            // An agent's ask raises the owner's card; nothing is made until they tap (Arugula #871).
            "doc_share_ask" => {
                let by = by.map(str::to_owned);
                Box::pin(async move { me.ok_or("closed")?.share_ask(by).await })
            }
            // The public link (Arugula #871): made, updated and taken down
            // through the platform, which keeps the key.
            "doc_share" | "doc_share_update" => {
                let update = method == "doc_share_update";
                Box::pin(async move { me.ok_or("closed")?.share(update).await })
            }
            "doc_unshare" => {
                let id = args["id"].as_str().map(str::to_owned);
                Box::pin(async move { me.ok_or("closed")?.unshare(id).await })
            }
            // What the bar asks: the public link, and the team's page.
            "doc_shares" => Box::pin(async move { me.ok_or("closed")?.shares().await }),
            "state" => {
                let s = self.state();
                Box::pin(async move { Ok(s) })
            }
            m => {
                let e = no_method(BlockType::Doc, m);
                Box::pin(async move { Err(e) })
            }
        }
    }

    /// A client draws it: read it again unless that was just done, and
    /// read it every [`POLL`] while one does.
    fn drawn(&self, on: bool) {
        self.shown.store(on, Ordering::Relaxed);
        let settled = self.read_at.lock().unwrap().is_some_and(|t| t.elapsed() < SETTLED);
        if on
            && !settled
            && let Some(me) = self.me.upgrade()
        {
            tokio::spawn(async move {
                let _ = me.refresh().await;
            });
        }
    }

    fn close(&self) {
        self.drop_card();
    }

    fn summary(&self) -> Summary {
        let title = self.state.lock().unwrap().title.clone();
        Summary { title: Some(title).filter(|t| !t.is_empty()), ..Summary::default() }
    }
}

/// The block a Doc of the team's project makes. A title or heading over
/// [`HEADING_MAX`] is the platform's to refuse; the daemon says it first for
/// the outline only.
pub(super) fn open(ctx: BlockCtx, project: String, name: String, id: String, title: String) -> Arc<dyn Block> {
    let (rt, cache) = (ctx.rt.clone(), ctx.dir.join(CACHE));
    let card_ctx = ctx.clone();
    let team = Team::new(project, name, id, title, cloud(), Arc::new(move || ctx.changed()), Some(cache));
    let _ = team.card.ctx.set(card_ctx);
    team.start(&rt);
    team
}

/// The block a library Doc's block becomes once the Doc moved to a team
/// (Arugula #863): the same block, now showing the team Doc. It holds the
/// Doc the move made from the start, so an agent's next fill lands at once
/// without waiting for a read. `ctx` is the block's, when it has one.
pub(super) fn moved(
    ctx: Option<&BlockCtx>,
    cloud: Option<Arc<dyn Cloud>>,
    changed: Changed,
    project: String,
    name: String,
    view: DocView,
) -> Arc<Team> {
    let (id, title) = (view.doc.id.clone(), view.doc.title.clone());
    let team = Team::new(project, name, id, title, cloud, changed, ctx.map(|c| c.dir.join(CACHE)));
    team.adopt(view);
    if let Some(ctx) = ctx {
        let _ = team.card.ctx.set(ctx.clone());
        team.start(&ctx.rt);
    }
    team
}

/// The longest title: control's, so `doc new` and `doc rename` can say it
/// before asking.
pub fn title_ok(title: &str) -> Result<(), String> {
    if title.trim().is_empty() {
        return Err("a Doc needs a title".into());
    }
    if title.trim().contains(['\n', '\r']) {
        return Err("a title is one line".into());
    }
    if title.trim().chars().count() > HEADING_MAX {
        return Err(format!("the title is over {HEADING_MAX} characters: shorten it"));
    }
    Ok(())
}

#[path = "team_ask.rs"]
mod card_ask;

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use arugula_control_wire::chat::ChatAgent;
    use arugula_control_wire::project_docs::{Asset, Doc, Section};

    use super::*;

    /// A control that holds one team Doc and counts what it's asked.
    #[derive(Default)]
    struct Fake {
        view: Mutex<Option<DocView>>,
        /// `(method, path)` of each call, in order.
        calls: Mutex<Vec<(String, String)>>,
        /// Answered instead of the route's, for each call, while set.
        refuse: Mutex<Option<Refused>>,
        n: AtomicUsize,
        /// The Doc's rev sealed into the served public link, as the platform
        /// keeps it: a read says the link is behind when the Doc moved past it.
        served_rev: Mutex<u64>,
        /// Each PUT's JSON body, as it was sent.
        bodies: Mutex<Vec<Value>>,
    }

    impl Fake {
        /// What the platform says of the link in every view it gives: behind
        /// once the Doc's rev is past the one sealed into the served version.
        fn catch_up(&self, view: &mut DocView) {
            let sealed = *self.served_rev.lock().unwrap();
            if let Some(p) = view.public.as_mut() {
                p.behind = p.ver > 0 && view.doc.rev > sealed;
            }
        }

        fn calls(&self) -> Vec<(String, String)> {
            self.calls.lock().unwrap().clone()
        }

        fn count(&self, method: &str) -> usize {
            self.calls().iter().filter(|(m, _)| m == method).count()
        }
    }

    fn doc_view(project: &str, id: &str, rev: u64, sections: &[(&str, Option<&str>)]) -> DocView {
        DocView {
            doc: Doc {
                id: id.into(),
                project: project.into(),
                title: "Plan".into(),
                author: "a".into(),
                agent: Some(ChatAgent { machine: "m".into(), machine_name: "a's agent on geek".into(), session: None }),
                sections: sections.len() as u32,
                written: sections.iter().filter(|(_, b)| b.is_some()).count() as u32,
                rev,
                created_at: 10,
                updated_at: 20 + rev,
                layout: None,
                moved_from: None,
            },
            sections: sections
                .iter()
                .enumerate()
                .map(|(i, (h, b))| Section {
                    id: format!("s{}", i + 1),
                    heading: (*h).into(),
                    intent: String::new(),
                    body: b.map(str::to_owned),
                    rev: u64::from(b.is_some()),
                })
                .collect(),
            assets: vec![],
            writer: true,
            deleter: false,
            link: Some(format!("https://app.test/p/{project}/docs/{id}")),
            public: None,
        }
    }

    impl Cloud for Fake {
        fn call(&self, method: &'static str, path: String, body: Body) -> BoxFuture<'_, Result<Value, Refused>> {
            Box::pin(async move {
                self.calls.lock().unwrap().push((method.to_owned(), path.clone()));
                self.n.fetch_add(1, Ordering::Relaxed);
                if let Some(r) = self.refuse.lock().unwrap().clone() {
                    return Err(r);
                }
                let mut held = self.view.lock().unwrap();
                // The platform's public-link route, as it keeps the link.
                if path.ends_with("/public") {
                    let view = held.as_mut().unwrap();
                    return match (method, body) {
                        ("PUT", _) => {
                            let p = view.public.get_or_insert(PublicLink {
                                id: "ab".repeat(16),
                                key: URL_SAFE_NO_PAD.encode([7u8; 32]),
                                ver: 0,
                                updated_at: 0,
                                behind: false,
                                url: String::new(),
                            });
                            Ok(serde_json::to_value(p).unwrap())
                        }
                        ("POST", Body::Json(v)) => {
                            let s: PublicServed = serde_json::from_value(v).unwrap();
                            let rev = view.doc.rev;
                            *self.served_rev.lock().unwrap() = s.rev.min(rev);
                            let p = view.public.as_mut().unwrap();
                            (p.ver, p.updated_at, p.behind) = (s.ver, 99, rev > s.rev);
                            Ok(serde_json::to_value(p).unwrap())
                        }
                        ("DELETE", _) => {
                            view.public = None;
                            Ok(json!({}))
                        }
                        other => panic!("unexpected {} {path}", other.0),
                    };
                }
                match (method, body) {
                    ("POST", Body::Json(v)) => {
                        self.bodies.lock().unwrap().push(v.clone());
                        let new: NewDoc = serde_json::from_value(v).unwrap();
                        let sections: Vec<(&str, Option<&str>)> =
                            new.sections.iter().map(|s| (s.heading.as_str(), s.markdown.as_deref())).collect();
                        let mut view = doc_view("prj_t", "pdc_1", 1, &sections);
                        // As the platform keeps it: on the agent that made it.
                        view.doc.agent.as_mut().unwrap().session = new.session.clone();
                        *held = Some(view.clone());
                        Ok(serde_json::to_value(view).unwrap())
                    }
                    ("GET", _) => {
                        let view = held.as_mut().unwrap();
                        self.catch_up(view);
                        Ok(serde_json::to_value(view.clone()).unwrap())
                    }
                    ("PUT", Body::Json(v)) => {
                        self.bodies.lock().unwrap().push(v.clone());
                        let w: DocWrite = serde_json::from_value(v).unwrap();
                        let view = held.as_mut().unwrap();
                        if let Some(t) = w.title {
                            view.doc.title = t;
                        }
                        if w.section.is_some() {
                            let s = view.sections.iter_mut().find(|s| Some(&s.id) == w.section.as_ref()).unwrap();
                            s.body = w.markdown;
                            s.rev += 1;
                        } else if let Some(heading) = w.heading {
                            // As the platform does: pending, at the place or the end.
                            let id = format!("s{}", view.sections.len() + 1);
                            let intent = w.intent.unwrap_or_default();
                            let at = match (&w.before, &w.after) {
                                (Some(b), _) => view.sections.iter().position(|s| &s.id == b).unwrap(),
                                (_, Some(a)) => view.sections.iter().position(|s| &s.id == a).unwrap() + 1,
                                _ => view.sections.len(),
                            };
                            view.sections.insert(at, Section { id, heading, intent, body: None, rev: 0 });
                            view.doc.sections += 1;
                        }
                        view.doc.rev += 1;
                        self.catch_up(view);
                        Ok(serde_json::to_value(view.clone()).unwrap())
                    }
                    ("PUT", Body::Bytes(b)) => {
                        let view = held.as_mut().unwrap();
                        let name = path.rsplit('/').next().unwrap().to_owned();
                        let a = Asset { name, mime: "image/png".into(), size: b.len() as u64, rev: 1 };
                        view.assets.push(a.clone());
                        Ok(serde_json::to_value(a).unwrap())
                    }
                    other => panic!("unexpected {} {path}", other.0),
                }
            })
        }
    }

    fn temp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("arugula-team-doc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn block(fake: &Arc<Fake>, cache: Option<PathBuf>) -> (Arc<Team>, Arc<AtomicUsize>) {
        let changed = Arc::new(AtomicUsize::new(0));
        let n = changed.clone();
        let team = Team::new(
            "prj_t".into(),
            "Acme".into(),
            "pdc_1".into(),
            "Plan".into(),
            Some(fake.clone() as Arc<dyn Cloud>),
            Arc::new(move || {
                n.fetch_add(1, Ordering::Relaxed);
            }),
            cache,
        );
        (team, changed)
    }

    fn seeded() -> Arc<Fake> {
        let fake = Arc::new(Fake::default());
        *fake.view.lock().unwrap() =
            Some(doc_view("prj_t", "pdc_1", 1, &[("Goal", None), ("Risks", None), ("Plan", None)]));
        fake
    }

    /// #979: a rename is one PUT of the title alone; the block shows control's
    /// answer and tells its clients, and a bad title never leaves the daemon.
    #[tokio::test]
    async fn a_rename_is_one_put_of_the_title_and_the_block_follows() {
        let fake = seeded();
        let (team, changed) = block(&fake, None);
        team.refresh().await.unwrap();
        let (puts, was) = (fake.count("PUT"), changed.load(Ordering::Relaxed));
        let got = team.call("doc_rename", json!({ "title": " Renamed " })).await.unwrap();
        assert_eq!(got["title"], "Renamed");
        assert_eq!(fake.count("PUT"), puts + 1);
        assert_eq!(team.state()["title"], "Renamed");
        assert_eq!(changed.load(Ordering::Relaxed), was + 1);
        assert!(team.state()["entries"].as_array().unwrap().len() == 3, "its sections stay");
        for bad in ["", "a\nb", &"x".repeat(201)] {
            assert!(team.call("doc_rename", json!({ "title": bad })).await.is_err(), "{bad:?}");
        }
        assert_eq!(fake.count("PUT"), puts + 1, "nothing was sent for a bad title");
        // By id, with no block: the same one PUT.
        let view = rename(&*fake, "prj_t", "pdc_1", "By id").await.unwrap();
        assert_eq!((view.doc.title.as_str(), fake.count("PUT")), ("By id", puts + 2));
    }

    /// #1725: a project Doc takes a section at the end, as one PUT whose body
    /// has no place; and before or after, by id or heading, goes as the id.
    #[tokio::test]
    async fn add_section_sends_a_place_as_an_id_and_appends_without_one() {
        let fake = seeded();
        let (team, _) = block(&fake, None);
        team.refresh().await.unwrap();
        let puts = fake.count("PUT");
        let out = team.call("doc_add_section", json!({ "heading": " Next ", "intent": "later" })).await.unwrap();
        assert_eq!((out["section"].as_str(), out["position"].as_u64()), (Some("s4"), Some(4)));
        assert_eq!(fake.count("PUT"), puts + 1);
        assert_eq!(team.state()["entries"][3]["heading"], "Next");
        let body = fake.bodies.lock().unwrap().last().cloned().unwrap();
        assert!(body.get("before").is_none() && body.get("after").is_none(), "{body}");
        // Before by heading, after by id: the body carries ids.
        let out = team.call("doc_add_section", json!({ "heading": "B", "before": "Risks" })).await.unwrap();
        assert_eq!((out["section"].as_str(), out["position"].as_u64()), (Some("s5"), Some(2)));
        let body = fake.bodies.lock().unwrap().last().cloned().unwrap();
        assert_eq!((body["before"].as_str(), body.get("after")), (Some("s2"), None), "{body}");
        let out = team.call("doc_add_section", json!({ "heading": "A", "after": "s1" })).await.unwrap();
        assert_eq!(out["position"].as_u64(), Some(2));
        let body = fake.bodies.lock().unwrap().last().cloned().unwrap();
        assert_eq!((body["after"].as_str(), body.get("before")), (Some("s1"), None), "{body}");
        let heads: Vec<_> = team.state()["entries"].as_array().unwrap().iter().map(|e| e["heading"].clone()).collect();
        assert_eq!(heads, ["Goal", "A", "B", "Risks", "Plan", "Next"]);
        // Refused here, so nothing is sent.
        let sent = fake.count("PUT");
        for args in [
            json!({ "heading": "X", "before": "Nope" }),
            json!({ "heading": "X", "before": "s1", "after": "s2" }),
            json!({ "heading": "" }),
        ] {
            assert!(team.call("doc_add_section", args).await.is_err());
        }
        assert_eq!(fake.count("PUT"), sent, "a refusal sent nothing");
    }

    /// #1764: a filled Doc whose first block closed opens in a new block that
    /// hasn't read it yet. `doc_outline` (what `doc open` asks) lists every
    /// section, and a fill sent before any read revises one rather than being
    /// refused.
    #[tokio::test]
    async fn a_filled_doc_reopened_after_its_block_closed_lists_its_sections_and_takes_a_fill() {
        let fake = seeded();
        let (first, _) = block(&fake, Some(temp("reopen-first").join(CACHE)));
        first.refresh().await.unwrap();
        for id in ["s1", "s2", "s3"] {
            first.fill(id, &format!("Body {id}")).await.unwrap();
        }
        drop(first);
        // Its own folder, as a new block has: nothing cached, nothing read.
        let (again, _) = block(&fake, Some(temp("reopen-again").join(CACHE)));
        assert_eq!(again.state()["entries"], json!([]), "a new block hasn't read the Doc");
        let out = again.call("doc_outline", json!({})).await.unwrap();
        let ids: Vec<_> = out["sections"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
        assert_eq!(ids, ["s1", "s2", "s3"]);
        let entries = again.state()["entries"].clone();
        assert_eq!((entries[1]["heading"].as_str(), entries[1]["body"].as_str()), (Some("Risks"), Some("Body s2")));

        let (fresh, _) = block(&fake, Some(temp("reopen-fill").join(CACHE)));
        fresh.call("doc_fill", json!({ "section": "s2", "markdown": "Revised" })).await.unwrap();
        assert_eq!(fresh.state()["entries"][1]["body"], "Revised");
        assert_eq!(fake.view.lock().unwrap().as_ref().unwrap().sections[1].body.as_deref(), Some("Revised"));
    }

    /// Thirty fills are thirty PUTs and nothing else: the block holds the
    /// project and the Doc, and takes each answer as the Doc.
    #[tokio::test]
    async fn a_run_of_fills_is_one_put_each_and_reads_nothing() {
        let fake = seeded();
        let (team, _) = block(&fake, None);
        team.refresh().await.unwrap();
        let gets = fake.count("GET");
        for (i, id) in ["s1", "s2", "s3"].iter().enumerate() {
            team.fill(id, &format!("Body {i}")).await.unwrap();
        }
        assert_eq!((fake.count("PUT"), fake.count("GET"), fake.count("POST")), (3, gets, 0), "{:?}", fake.calls());
        assert!(fake.calls().iter().skip(1).all(|(_, p)| p == "/api/daemon/projects/prj_t/docs/pdc_1"));
        let s = team.state();
        assert_eq!(s["entries"][2]["body"], "Body 2");
        assert_eq!(s["entries"][0]["rev"], 1);
        team.fill("s1", "Again").await.unwrap();
        assert_eq!(team.state()["entries"][0]["rev"], 2, "a section filled again has a new rev");
        assert_eq!(s["team"]["project"], "prj_t");
        assert_eq!(s["doc"], "pdc_1");
        assert_eq!(s["by"], "a's agent on geek");
        assert_eq!(s["platform"], true);
    }

    /// A bad fence or a section that isn't there is one line, and nothing is sent.
    #[tokio::test]
    async fn a_bad_fill_is_refused_before_it_is_sent() {
        let fake = seeded();
        let (team, _) = block(&fake, None);
        team.refresh().await.unwrap();
        let before = fake.calls().len();
        let e = team.fill("s9", "x").await.unwrap_err();
        assert!(e.contains("no section") && e.contains("s1, s2, s3"), "{e}");
        let e = team.fill("s1", "```chart\n{}\n```").await.unwrap_err();
        assert!(e.contains("section s1") && e.contains("unchanged"), "{e}");
        assert_eq!(fake.calls().len(), before, "nothing was sent");
    }

    /// Control out of reach: the last Doc read stays, with the note, and a
    /// write fails saying why; it comes back when control does.
    #[tokio::test]
    async fn offline_the_block_keeps_what_it_read_and_a_fill_fails_with_why() {
        let fake = seeded();
        let (team, changed) = block(&fake, None);
        team.refresh().await.unwrap();
        team.fill("s1", "One").await.unwrap();
        *fake.refuse.lock().unwrap() = Some(Refused::Offline("can't reach Arugula cloud: down".into()));
        let was = changed.load(Ordering::Relaxed);
        assert!(team.refresh().await.is_err());
        assert!(changed.load(Ordering::Relaxed) > was, "clients are told");
        let s = team.state();
        assert_eq!(s["team"]["offline"], "can't reach Arugula cloud: down");
        assert_eq!(s["entries"][0]["body"], "One", "the last state read");
        let e = team.fill("s2", "Two").await.unwrap_err();
        assert!(e.starts_with("Offline: read-only") && e.contains("can't reach Arugula cloud"), "{e}");
        assert_eq!(team.state()["entries"][1]["body"], serde_json::Value::Null, "nothing was written here");
        *fake.refuse.lock().unwrap() = None;
        team.refresh().await.unwrap();
        assert_eq!(team.state()["team"]["offline"], serde_json::Value::Null);
    }

    /// Control's refusal (no `docs.write`) comes back as it is, and is never
    /// answered by keeping the Doc on this machine.
    #[tokio::test]
    async fn a_refusal_goes_back_as_it_is_and_nothing_is_kept_on_the_machine() {
        let fake = seeded();
        let state = temp("refused");
        let (team, _) = block(&fake, Some(state.join("blocks/7").join(CACHE)));
        team.refresh().await.unwrap();
        let said = "this machine isn't granted docs.write over this project: give it in Settings".to_owned();
        *fake.refuse.lock().unwrap() = Some(Refused::Said(said.clone()));
        assert_eq!(team.fill("s1", "One").await.unwrap_err(), said);
        assert!(!state.join("docs").exists(), "no library under the state");
        assert_eq!(team.state()["entries"][0]["body"], serde_json::Value::Null);
        let _ = std::fs::remove_dir_all(&state);
    }

    /// The last Doc read is in the block's folder, and a restart shows it
    /// with control out of reach. The library's folder is never made.
    #[tokio::test]
    async fn a_restart_offline_shows_the_last_doc_and_writes_no_library() {
        let fake = seeded();
        let state = temp("restart");
        let cache = state.join("blocks/7").join(CACHE);
        let (team, _) = block(&fake, Some(cache.clone()));
        team.refresh().await.unwrap();
        team.fill("s1", "Kept").await.unwrap();
        drop(team);
        let down = Arc::new(Fake::default());
        *down.refuse.lock().unwrap() = Some(Refused::Offline("down".into()));
        let (again, _) = block(&down, Some(cache));
        assert!(again.refresh().await.is_err());
        let s = again.state();
        assert_eq!((s["entries"][0]["body"].as_str(), s["team"]["offline"].as_str()), (Some("Kept"), Some("down")));
        assert!(!state.join("docs").exists(), "ls <state>/docs stays library-only");
        let _ = std::fs::remove_dir_all(&state);
    }

    /// A read that started before a write may arrive after it: the older Doc
    /// doesn't replace the newer.
    #[tokio::test]
    async fn an_older_read_arriving_late_doesnt_replace_a_newer_write() {
        let fake = seeded();
        let (team, _) = block(&fake, None);
        team.refresh().await.unwrap();
        let stale = fake.view.lock().unwrap().clone().unwrap();
        team.fill("s1", "Newer").await.unwrap();
        team.adopt(stale);
        assert_eq!(team.state()["entries"][0]["body"], "Newer");
    }

    /// A picture goes through the PUT and joins the state without a read.
    #[tokio::test]
    async fn a_picture_is_put_and_listed_without_a_read() {
        use base64::Engine;
        let fake = seeded();
        let (team, _) = block(&fake, None);
        team.refresh().await.unwrap();
        let gets = fake.count("GET");
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(b"pixels");
        let data = base64::engine::general_purpose::STANDARD.encode(&png);
        let out = team.asset_put("pic.png", &data).await.unwrap();
        assert_eq!(out["path"], "assets/pic.png");
        assert_eq!(fake.count("GET"), gets);
        assert_eq!(team.state()["assets"][0]["name"], "pic.png");
        team.fill("s1", "![a](assets/pic.png)").await.unwrap();
        assert!(team.asset_put("pic.jpg", &data).await.is_err(), "named for another type");
    }

    /// `doc new` in a team: one POST with the outline pending and the layout
    /// said only off `doc`; its sections are the platform's ids, and the
    /// session that made it is said, for a comment to mention (#1258), with
    /// its conversation, for a comment to reach it by (Arugula #1933).
    #[tokio::test]
    async fn making_a_team_doc_is_one_post_with_pending_sections() {
        let fake = Arc::new(Fake::default());
        let sections = vec![("Goal".to_owned(), "why".to_owned()), ("Risks".to_owned(), String::new())];
        let maker = Maker { session: Some("docs-agent".into()), conversation: Some("conv-1".into()) };
        let view = make(&*fake, "prj_t", "Plan", &sections, "tabs", maker).await.unwrap();
        assert_eq!(fake.calls(), [("POST".to_owned(), "/api/daemon/projects/prj_t/docs".to_owned())]);
        assert_eq!(view.sections.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s1", "s2"]);
        assert_eq!(view.doc.agent.unwrap().session.as_deref(), Some("docs-agent"));
        assert_eq!(fake.bodies.lock().unwrap()[0]["conversation"], "conv-1");
        *fake.refuse.lock().unwrap() = Some(Refused::Said("no docs.write".into()));
        let refused = make(&*fake, "prj_t", "Plan", &sections, "doc", Maker::default()).await.unwrap_err();
        assert_eq!(refused, "no docs.write");
    }

    /// `doc share` of a team Doc makes a public link (Arugula #871): the
    /// platform keeps the key, this machine seals what it reads and puts the
    /// ciphertext to control, and control is never sent the key.
    #[tokio::test]
    async fn sharing_a_team_doc_makes_a_public_link_whose_key_stays_with_the_platform() {
        let fake = seeded();
        let (team, _) = block(&fake, None);
        let control = link::fake::Fake::new();
        team.set_remote(control.clone());
        team.refresh().await.unwrap();
        let (id, key) = ("ab".repeat(16), URL_SAFE_NO_PAD.encode([7u8; 32]));

        let out = team.call("doc_share", json!({})).await.unwrap();
        assert_eq!(out["url"], format!("https://docs.test/{id}#k={key}"));
        assert_eq!(out["page"], "https://app.test/p/prj_t/docs/pdc_1", "both the public URL and the team's page");
        // Control had the parts and the commit; not one call or body has the key.
        let calls = control.calls.lock().unwrap().clone();
        assert!(calls.iter().all(|(_, path)| path.starts_with("/api/doc-links/") && !path.contains(&key)), "{calls:?}");
        assert!(control.parts.lock().unwrap().values().all(|p| !p.windows(32).any(|w| w == [7u8; 32])));
        // What control holds opens with the platform's key, as version 1.
        let parts: Vec<Vec<u8>> = control
            .parts
            .lock()
            .unwrap()
            .iter()
            .filter(|((i, v, _), _)| *i == id && *v == 1)
            .map(|(_, p)| p.clone())
            .collect();
        let plain = link::open(&[7u8; 32], &id, 1, &parts).expect("opens with the key");
        assert_eq!(&plain[..4], link::MAGIC);
        assert!(String::from_utf8_lossy(&plain).contains("\"title\":\"Plan\""));
        // The platform was told version 1 is served.
        let st = team.state();
        assert!(st["shared"].is_object() && st["shared_older"] == false, "{st}");
        assert!(!st.to_string().contains(&key), "the block's state never has the key");
        assert!(team.call("doc_share", json!({})).await.unwrap_err().contains("already shared"));

        // The Doc changes: the link shows an older version until Update.
        team.call("doc_fill", json!({ "section": "s1", "markdown": "hello" })).await.unwrap();
        assert_eq!(team.state()["shared_older"], true);
        let up = team.call("doc_share_update", json!({})).await.unwrap();
        assert_eq!(up["url"], out["url"], "the same link");
        assert_eq!(team.state()["shared_older"], false);
        assert_eq!(control.served.lock().unwrap().get(&id).map(|s| s.0), Some(2));

        // Unshare: control first, then the platform's record.
        team.call("doc_unshare", json!({})).await.unwrap();
        assert!(control.served.lock().unwrap().is_empty());
        assert!(fake.view.lock().unwrap().as_ref().unwrap().public.is_none());
        assert!(team.state()["shared"].is_null());
        assert!(team.call("doc_unshare", json!({})).await.unwrap_err().contains("isn't shared"));
        assert!(team.call("doc_share_update", json!({})).await.unwrap_err().contains("isn't shared"));
    }

    /// The Doc cached for a restart never has the key.
    #[tokio::test]
    async fn the_cached_team_doc_has_no_key() {
        let fake = seeded();
        fake.view.lock().unwrap().as_mut().unwrap().public = Some(PublicLink {
            id: "ab".repeat(16),
            key: URL_SAFE_NO_PAD.encode([7u8; 32]),
            ver: 1,
            updated_at: 5,
            behind: false,
            url: String::new(),
        });
        let dir = temp("cache-no-key");
        let file = dir.join(CACHE);
        let (team, _) = block(&fake, Some(file.clone()));
        team.refresh().await.unwrap();
        let held = std::fs::read_to_string(&file).unwrap();
        assert!(held.contains("pdc_1") && !held.contains(&URL_SAFE_NO_PAD.encode([7u8; 32])), "{held}");
    }

    /// An agent's `doc share` on a team Doc never publishes: it needs the
    /// owner's card, so with no card to show it says so, and control and the
    /// platform are never asked to make a link.
    #[tokio::test]
    async fn an_agents_share_of_a_team_doc_makes_no_link_without_the_owners_tap() {
        let fake = seeded();
        let (team, _) = block(&fake, None);
        let control = link::fake::Fake::new();
        team.set_remote(control.clone());
        team.refresh().await.unwrap();
        let err = team.call_by("doc_share_ask", json!({}), Some("mcp:claude-code")).await.unwrap_err();
        assert!(err.contains("can't ask"), "{err}");
        let err = team.call_by("doc_share_ask", json!({}), None).await.unwrap_err();
        assert!(err.contains("agent asks"), "{err}");
        assert!(control.calls.lock().unwrap().is_empty(), "nothing went to control");
        assert!(fake.view.lock().unwrap().as_ref().unwrap().public.is_none(), "the platform made no link");
        assert!(fake.calls().iter().all(|(m, p)| !(m != "GET" && p.ends_with("/public"))), "{:?}", fake.calls());
    }
}
