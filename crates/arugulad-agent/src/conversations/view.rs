//! How the owner keeps Your work on this machine (Arugula #2135): folded to
//! one line, and the folders hidden from it. One small file in the state
//! directory, so every browser, phone and app that reaches the machine sees
//! the same; a folder is a path here, so hiding one is this machine's too.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use arugula_proto::api::{ConversationsView, ConversationsViewRequest};

/// One change at a time: a read, the change, the write.
static LOCK: Mutex<()> = Mutex::new(());

fn path(dir: &Path) -> PathBuf {
    dir.join("conversations-view.json")
}

/// As it is now; nothing yet (or a file we can't read) is open, nothing hidden.
pub fn read(dir: &Path) -> ConversationsView {
    std::fs::read(path(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Apply `req` and keep it; answers the view as it is after.
pub fn change(dir: &Path, req: &ConversationsViewRequest) -> std::io::Result<ConversationsView> {
    let _held = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut v = read(dir);
    if let Some(f) = req.folded {
        v.folded = f;
    }
    if let Some(cwd) = req.hide.as_deref().filter(|c| !c.is_empty())
        && !v.hidden.iter().any(|h| h == cwd)
    {
        v.hidden.push(cwd.to_owned());
    }
    if let Some(cwd) = req.show.as_deref() {
        v.hidden.retain(|h| h != cwd);
    }
    let bytes = serde_json::to_vec(&v).map_err(std::io::Error::other)?;
    crate::store::write_atomic(&path(dir), &bytes)?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("arugula-yw-view-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn nothing_kept_is_open_and_nothing_hidden() {
        assert_eq!(read(&dir("empty")), ConversationsView::default());
    }

    #[test]
    fn fold_and_hide_are_kept_and_undone() {
        let d = dir("keep");
        let req = |folded, hide: Option<&str>, show: Option<&str>| ConversationsViewRequest {
            folded,
            hide: hide.map(str::to_owned),
            show: show.map(str::to_owned),
        };
        let v = change(&d, &req(Some(true), None, None)).unwrap();
        assert!(v.folded && v.hidden.is_empty());
        change(&d, &req(None, Some("/src/a"), None)).unwrap();
        // Hiding it twice keeps one; an empty folder isn't one.
        change(&d, &req(None, Some("/src/a"), None)).unwrap();
        change(&d, &req(None, Some(""), None)).unwrap();
        let v = change(&d, &req(None, Some("/src/b"), None)).unwrap();
        assert_eq!(v.hidden, ["/src/a", "/src/b"]);
        // Read back as a restarted daemon would: the fold stays as it was.
        assert_eq!(read(&d), ConversationsView { folded: true, hidden: vec!["/src/a".into(), "/src/b".into()] });
        let v = change(&d, &req(Some(false), None, Some("/src/a"))).unwrap();
        assert_eq!(v, ConversationsView { folded: false, hidden: vec!["/src/b".into()] });
        assert_eq!(read(&d), v);
    }
}
