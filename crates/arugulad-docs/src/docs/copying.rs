//! A team Doc copied into its owner's personal project (Arugula #1946):
//! `doc move` of a `pdc_` id. Control lets an agent delete only a Doc its
//! machine half-made in a move, so the original stays where it was until
//! the person deletes it from its page; the copy is a new Doc, with a new
//! id and thread.
//!
//! The copy is made as a move makes a team Doc ([`super::moving`]): its
//! title, outline and layout, then its pictures, then each written
//! section, so a section never names a picture the copy lacks yet.

use arugula_control_wire::project_docs::{
    AssetData, DocView, DocWrite, NewDoc, NewSection, agent_project_doc, agent_project_doc_asset, agent_project_docs,
};
use base64::{Engine, engine::general_purpose::STANDARD};

use super::{
    moving::Target,
    team::{self, Body, Cloud},
};

/// Copy the Doc `doc` of project `from` into `to`: the copy, as control
/// last answered it, and the original's link. On an error after the copy
/// was made, its id is said.
pub async fn copy_doc(
    cloud: &dyn Cloud,
    from: &str,
    doc: &str,
    to: &Target,
) -> Result<(DocView, Option<String>), String> {
    let was = team::read(cloud, from, doc).await?;
    let mut pictures = Vec::new();
    for a in &was.assets {
        let got = cloud
            .call("GET", agent_project_doc_asset(from, doc, &a.name), Body::None)
            .await
            .map_err(|e| format!("{}: {}", a.name, e.sentence()))?;
        let data: AssetData = serde_json::from_value(got).map_err(|e| format!("{}: {e}", a.name))?;
        let bytes = STANDARD.decode(data.data).map_err(|e| format!("{}: {e}", a.name))?;
        pictures.push((a.name.clone(), bytes));
    }
    let new = NewDoc {
        title: was.doc.title.clone(),
        sections: was
            .sections
            .iter()
            .map(|s| NewSection { heading: s.heading.clone(), intent: s.intent.clone(), markdown: None })
            .collect(),
        layout: was.doc.layout.clone().filter(|l| l != "doc"),
        moved_from: None,
        session: None,
        conversation: None,
    };
    let body = serde_json::to_value(new).map_err(|e| e.to_string())?;
    let got = cloud.call("POST", agent_project_docs(&to.project), Body::Json(body)).await.map_err(|e| e.sentence())?;
    let parse = |v| serde_json::from_value::<DocView>(v).map_err(|e| format!("control's answer isn't a Doc: {e}"));
    let mut view = parse(got)?;
    let id = view.doc.id.clone();
    let partly = |e: String| format!("{e}; the copy {id} in {} is partly made", to.name);
    // The copy's sections are the original's, in order: its own ids.
    if view.sections.len() != was.sections.len() {
        return Err(partly(format!("control made {} sections of {}", view.sections.len(), was.sections.len())));
    }
    for (name, bytes) in pictures {
        let path = agent_project_doc_asset(&to.project, &id, &name);
        cloud.call("PUT", path, Body::Bytes(bytes)).await.map_err(|e| partly(format!("{name}: {}", e.sentence())))?;
    }
    let ids: Vec<String> = view.sections.iter().map(|s| s.id.clone()).collect();
    for (section, s) in ids.into_iter().zip(&was.sections) {
        let Some(md) = &s.body else { continue };
        let w = DocWrite { section: Some(section.clone()), markdown: Some(md.clone()), ..Default::default() };
        let body = serde_json::to_value(w).map_err(|e| e.to_string())?;
        let got = cloud
            .call("PUT", agent_project_doc(&to.project, &id), Body::Json(body))
            .await
            .map_err(|e| partly(format!("section {section}: {}", e.sentence())))?;
        view = parse(got).map_err(partly)?;
    }
    if !was.assets.is_empty() && was.sections.iter().all(|s| s.body.is_none()) {
        view = team::read(cloud, &to.project, &id).await.map_err(partly)?;
    }
    Ok((view, was.link))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use arugula_control_wire::project_docs::{Asset, Doc as Head, Section};
    use futures_util::future::BoxFuture;
    use serde_json::{Value, json};

    use super::*;
    use crate::docs::team::Refused;

    fn view(project: &str, id: &str, sections: Vec<Section>, assets: Vec<Asset>) -> DocView {
        DocView {
            doc: Head {
                id: id.into(),
                project: project.into(),
                title: "Factorio stock-take".into(),
                author: "a1".into(),
                agent: None,
                sections: sections.len() as u32,
                written: sections.iter().filter(|s| s.body.is_some()).count() as u32,
                rev: 1,
                created_at: 1,
                updated_at: 1,
                layout: Some("tabs".into()),
                moved_from: None,
            },
            sections,
            assets,
            writer: true,
            deleter: true,
            link: Some(format!("https://app.test/p/{project}/docs/{id}")),
            public: None,
        }
    }

    fn section(id: &str, heading: &str, body: Option<&str>) -> Section {
        Section { id: id.into(), heading: heading.into(), intent: "".into(), body: body.map(Into::into), rev: 0 }
    }

    /// Control with one Doc in `prj_a`; a POST to `prj_b` makes `pdc_new`.
    #[derive(Default)]
    struct Fake {
        calls: Mutex<Vec<(String, String, Value)>>,
        copy: Mutex<Option<DocView>>,
        refuse_put: bool,
    }

    impl Cloud for Fake {
        fn call(&self, method: &'static str, path: String, body: Body) -> BoxFuture<'_, Result<Value, Refused>> {
            Box::pin(async move {
                let sent = match &body {
                    Body::Json(v) => v.clone(),
                    Body::Bytes(b) => json!(b.len()),
                    Body::None => Value::Null,
                };
                self.calls.lock().unwrap().push((method.to_owned(), path.clone(), sent.clone()));
                let a = "/api/daemon/projects/prj_a/docs/pdc_old";
                let original = || {
                    // Added out of order: s1, then s3 before s2.
                    let sections = vec![
                        section("s1", "Mods", Some("![belt](assets/belt.png)")),
                        section("s3", "Next", None),
                        section("s2", "Ratios", Some("3:2")),
                    ];
                    let asset = Asset { name: "belt.png".into(), mime: "image/png".into(), size: 3, rev: 1 };
                    view("prj_a", "pdc_old", sections, vec![asset])
                };
                match (method, path.as_str()) {
                    ("GET", p) if p == a => Ok(serde_json::to_value(original()).unwrap()),
                    ("GET", p) if p == format!("{a}/assets/belt.png") => {
                        Ok(json!({ "mime": "image/png", "data": STANDARD.encode([1u8, 2, 3]) }))
                    }
                    ("POST", "/api/daemon/projects/prj_b/docs") => {
                        let new: NewDoc = serde_json::from_value(sent).unwrap();
                        let sections = (1..=new.sections.len())
                            .zip(&new.sections)
                            .map(|(n, s)| section(&format!("s{n}"), &s.heading, None))
                            .collect();
                        let v = view("prj_b", "pdc_new", sections, vec![]);
                        *self.copy.lock().unwrap() = Some(v.clone());
                        Ok(serde_json::to_value(v).unwrap())
                    }
                    ("PUT", _) if self.refuse_put => Err(Refused::Said("the project is full".into())),
                    ("PUT", p) if p.ends_with("/assets/belt.png") => Ok(json!({})),
                    ("PUT", "/api/daemon/projects/prj_b/docs/pdc_new") => {
                        let w: DocWrite = serde_json::from_value(sent).unwrap();
                        let mut held = self.copy.lock().unwrap();
                        let v = held.as_mut().unwrap();
                        let s = v.sections.iter_mut().find(|s| Some(&s.id) == w.section.as_ref()).unwrap();
                        s.body = w.markdown;
                        Ok(serde_json::to_value(v.clone()).unwrap())
                    }
                    _ => Err(Refused::Gone("not found".into())),
                }
            })
        }
    }

    fn b() -> Target {
        Target { project: "prj_b".into(), name: "Factorio mods".into() }
    }

    /// Arugula #1946: the copy has the original's title, layout, outline
    /// in its order, pictures and written sections, under its own ids; the
    /// original is only read, never deleted.
    #[tokio::test]
    async fn a_team_doc_is_copied_whole_and_the_original_is_left() {
        let fake = Fake::default();
        let (copy, original) = copy_doc(&fake, "prj_a", "pdc_old", &b()).await.unwrap();
        assert_eq!(original.as_deref(), Some("https://app.test/p/prj_a/docs/pdc_old"));
        assert_eq!((copy.doc.id.as_str(), copy.doc.project.as_str()), ("pdc_new", "prj_b"));
        let got: Vec<_> = copy.sections.iter().map(|s| (s.heading.as_str(), s.body.as_deref())).collect();
        assert_eq!(got, vec![("Mods", Some("![belt](assets/belt.png)")), ("Next", None), ("Ratios", Some("3:2"))]);
        let calls = fake.calls.lock().unwrap().clone();
        let made = calls.iter().find(|c| c.0 == "POST").unwrap();
        assert_eq!((made.2["title"].as_str(), made.2["layout"].as_str()), (Some("Factorio stock-take"), Some("tabs")));
        let order: Vec<_> =
            calls.iter().filter(|c| c.0 == "PUT").map(|c| c.1.rsplit('/').next().unwrap().to_owned()).collect();
        assert_eq!(order, vec!["belt.png", "pdc_new", "pdc_new"], "the picture before the sections");
        assert!(calls.iter().all(|c| c.0 != "DELETE" && !(c.0 != "GET" && c.1.contains("pdc_old"))), "{calls:?}");
    }

    /// A copy that fails partway names the half-made copy.
    #[tokio::test]
    async fn a_copy_cut_off_names_the_partly_made_copy() {
        let fake = Fake { refuse_put: true, ..Default::default() };
        let why = copy_doc(&fake, "prj_a", "pdc_old", &b()).await.unwrap_err();
        assert_eq!(why, "belt.png: the project is full; the copy pdc_new in Factorio mods is partly made");
    }
}
