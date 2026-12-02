//! The Claude Code conversation a terminal pane runs, for the agent
//! panel's Transcript (Arugula #1591): its transcript file, followed with
//! [`Follow`] so each read converts only what was appended, and answered as
//! an agent block's Markdown, which the panel folds as it folds a block's.
//! Not the pane's screen: a conversation nobody found says so.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use arugula_proto::{PaneId, api::PaneConversation};

use super::{Dirs, convert::Follow, transcript_of};
use crate::agent::transcript::{Entry, Transcript};

/// How many panes' conversations are followed at once: the panels open now.
const KEPT: usize = 16;
/// How much of a tool call's output the panel gets: it's folded there.
const OUTPUT: usize = 4000;

/// One pane's conversation as last read.
struct Followed {
    path: PathBuf,
    follow: Follow,
}

/// A pane's follower, kept by the conversation it follows. `used` is when
/// it was last asked for, outside its lock: a slow read doesn't hold up
/// another pane's.
struct Slot {
    session: String,
    used: u64,
    f: Arc<Mutex<Followed>>,
}

#[derive(Default)]
pub struct Panels {
    panes: HashMap<PaneId, Slot>,
    clock: u64,
}

impl Panels {
    pub fn global() -> &'static Mutex<Panels> {
        static P: std::sync::OnceLock<Mutex<Panels>> = std::sync::OnceLock::new();
        P.get_or_init(Default::default)
    }

    /// The pane's follower of `session`, a new one when it runs another
    /// conversation now. The least recently read goes past [`KEPT`].
    fn of(
        &mut self,
        pane: PaneId,
        session: &str,
        path: impl FnOnce() -> Option<PathBuf>,
    ) -> Option<Arc<Mutex<Followed>>> {
        self.clock += 1;
        let used = self.clock;
        if let Some(s) = self.panes.get_mut(&pane).filter(|s| s.session == session) {
            s.used = used;
            return Some(s.f.clone());
        }
        let path = path()?;
        if self.panes.len() >= KEPT
            && !self.panes.contains_key(&pane)
            && let Some(oldest) = self.panes.iter().min_by_key(|(_, s)| s.used).map(|(p, _)| *p)
        {
            self.panes.remove(&oldest);
        }
        let f = Arc::new(Mutex::new(Followed { path, follow: Follow::default() }));
        self.panes.insert(pane, Slot { session: session.to_owned(), used, f: f.clone() });
        Some(f)
    }
}

/// `pane`'s conversation `session` (None: the mux knows of none running
/// there), as Markdown unless it's still at `rev`. Blocking: it reads the
/// file.
pub fn read(pane: PaneId, session: Option<&str>, rev: Option<&str>) -> PaneConversation {
    let none = |why: &str| PaneConversation {
        session: None,
        rev: String::new(),
        markdown: None,
        entries: None,
        why: Some(why.into()),
    };
    let Some(session) = session else {
        return none("No Claude Code conversation is running in this terminal that Arugula knows of.");
    };
    let found = Panels::global()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .of(pane, session, || transcript_of(&Dirs::from_env(), session));
    let Some(f) = found else {
        return none("Claude Code's transcript of this conversation isn't on this machine.");
    };
    let mut f = f.lock().unwrap_or_else(|p| p.into_inner());
    let path = f.path.clone();
    if let Err(e) = f.follow.read(&path) {
        tracing::warn!(pane, session, error = %e, "can't read a terminal's conversation");
        return none("Claude Code's transcript of this conversation can't be read.");
    }
    // Its pictures aren't kept here: the Markdown names them.
    let _ = f.follow.take_images();
    // What was read, as long as the file was just after.
    let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or_default();
    let now = format!("{session}:{len}");
    let (markdown, entries) = if rev == Some(now.as_str()) {
        (None, None)
    } else {
        let entries = cut_all(f.follow.entries(false));
        let json = entries.iter().filter_map(|e| serde_json::to_value(e).ok()).collect();
        (Some(Transcript::from_entries(entries).markdown()), Some(json))
    };
    PaneConversation { session: Some(session.to_owned()), rev: now, markdown, entries, why: None }
}

/// `entries`, each tool call's output cut to its last [`OUTPUT`] bytes.
fn cut_all(mut entries: Vec<Entry>) -> Vec<Entry> {
    for e in &mut entries {
        if let Entry::Tool(t) = e {
            cut(&mut t.output);
            cut(&mut t.text);
        }
    }
    entries
}

/// `s`'s last [`OUTPUT`] bytes, from a line's start, after a line that
/// says how much was left out.
fn cut(s: &mut String) {
    if s.len() <= OUTPUT {
        return;
    }
    let mut from = s.len() - OUTPUT;
    while !s.is_char_boundary(from) {
        from += 1;
    }
    let from = s[from..].find('\n').map(|n| from + n + 1).filter(|&n| n < s.len()).unwrap_or(from);
    let left = s[..from].lines().count();
    *s = format!("… {left} earlier lines\n{}", &s[from..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str =
        r#"{"type":"user","uuid":"u1","timestamp":"2026-11-29T10:00:00Z","message":{"role":"user","content":"hello"}}"#;
    const REPLY: &str = r#"{"type":"assistant","uuid":"a1","parentUuid":"u1","timestamp":"2026-11-29T10:00:01Z","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"hi there"}]}}"#;

    #[test]
    fn a_pane_with_no_conversation_says_so() {
        let got = read(9001, None, None);
        assert_eq!((got.session, got.markdown), (None, None));
        assert!(got.why.unwrap().contains("No Claude Code conversation"));
    }

    #[test]
    fn it_reads_the_whole_conversation_and_then_only_what_changed() {
        let path = std::env::temp_dir().join(format!("arugula-panel-{}.jsonl", std::process::id()));
        std::fs::write(&path, format!("{USER}\n")).unwrap();
        let f = Panels::global().lock().unwrap().of(9002, "s", || Some(path.clone())).unwrap();
        drop(f);
        let first = read(9002, Some("s"), None);
        let md = first.markdown.unwrap();
        assert!(md.contains("## You\n\nhello"), "{md}");
        // And as an agent block's entries, which the panel draws (#1793).
        let entries = first.entries.unwrap();
        assert_eq!(
            (entries[0]["type"].as_str(), entries[0]["text"].as_str()),
            (Some("user"), Some("hello")),
            "{entries:?}"
        );
        // The same rev: no Markdown, no entries.
        let same = read(9002, Some("s"), Some(&first.rev));
        assert_eq!((same.rev.as_str(), same.markdown, same.entries), (first.rev.as_str(), None, None));
        // Appended: the whole of it again, at a new rev.
        std::fs::write(&path, format!("{USER}\n{REPLY}\n")).unwrap();
        let next = read(9002, Some("s"), Some(&first.rev));
        assert_ne!(next.rev, first.rev);
        let md = next.markdown.unwrap();
        assert!(md.contains("hello") && md.contains("hi there"), "{md}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_long_output_keeps_its_end() {
        let mut s: String = (0..2000).map(|i| format!("line {i}\n")).collect();
        cut(&mut s);
        assert!(s.len() <= OUTPUT + 40);
        assert!(s.starts_with("… ") && s.contains("earlier lines\nline "), "{}", &s[..60]);
        assert!(s.ends_with("line 1999\n"));
    }
}
