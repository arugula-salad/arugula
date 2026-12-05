//! A team Doc's comments, as an agent reads them (Arugula #1933).
//!
//! A comment (#1258) is a message in the Doc's thread, the room control
//! keeps for its `pdc_…` id, whose text says where it is: a first line
//! linking to the Doc at its section (`[On “Heading”](…/docs/pdc_…#s2)`),
//! the passage quoted, then what was said. The web writes and parses that
//! shape (`web/src/shared/docs/doc-comment-text.ts`); this is the same
//! parse, so `doc open` lists them for any agent whose machine reads the
//! project's threads, not only the Doc's own.

use arugula_control_wire::chat::{ChatMessage, agent_messages};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use super::team::{Body, Cloud};

/// The most comments read: control's longest page.
const READ: u32 = 200;

/// The longest a comment's text is in `doc open`'s summary, in characters;
/// the answer's `comments` has all of it.
const LINE_MAX: usize = 400;

/// One comment on a Doc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comment {
    /// Its number in the Doc's thread: `read_thread` with the Doc's id and
    /// `thread` this reads its replies, and `post_thread` with `parent`
    /// answers it.
    pub seq: i64,
    /// When it was written (ms).
    pub at: u64,
    /// Who wrote it: a person's name, or `<name>'s agent on <machine>`.
    pub by: String,
    /// The section it is on, and its heading; none for a message in the
    /// Doc's thread that isn't on a passage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// The words it is about, as the Doc had them; empty for a whole
    /// paragraph or none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub quote: String,
    /// What was said.
    pub text: String,
    /// The replies in its thread, and when the newest was written (ms).
    pub replies: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replied_at: Option<u64>,
}

/// Where a comment is: a section, and the words it's about.
#[derive(Debug, PartialEq, Eq)]
pub struct Anchor {
    pub section: String,
    pub quote: String,
}

static HEAD: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"^\[On “([^\]\n]*)”\]\((\S+)#([\w-]+)\)$").expect("a regex"));

/// A message's text as a comment on `doc`: its anchor and heading when its
/// first line links to `doc`'s page at a section, and what was said; else
/// none, and the whole text. As `commentOf` in the web.
pub fn comment_of(doc: &str, text: &str) -> (Option<(Anchor, String)>, String) {
    let lines: Vec<&str> = text.split('\n').collect();
    let Some(m) = HEAD.captures(lines.first().copied().unwrap_or_default()) else {
        return (None, text.to_owned());
    };
    // The Doc's id, with or without the slug a page's address puts after it.
    let page = m[2].split("/docs/").nth(1).unwrap_or_default();
    if page != doc && !page.starts_with(&format!("{doc}-")) {
        return (None, text.to_owned());
    }
    let quoted: Vec<&str> = lines[1..]
        .iter()
        .take_while(|l| l.starts_with('>'))
        .map(|l| l.strip_prefix("> ").or_else(|| l.strip_prefix('>')).unwrap_or(l))
        .collect();
    let rest = lines[1 + quoted.len()..].join("\n");
    let anchor = Anchor { section: m[3].to_owned(), quote: quoted.join(" ").trim().to_owned() };
    (Some((anchor, m[1].trim().to_owned())), rest.trim().to_owned())
}

/// Who wrote a message, as a thread shows it.
fn by(m: &ChatMessage) -> String {
    match &m.agent {
        Some(a) if !a.machine_name.is_empty() => format!("{}'s agent on {}", m.name, a.machine_name),
        _ => m.name.clone(),
    }
}

/// The comments among a Doc thread's messages, oldest first: what people
/// said there, not what happened (a pin, a topic) or was deleted.
pub fn of_messages(doc: &str, messages: &[ChatMessage]) -> Vec<Comment> {
    let mut out: Vec<Comment> = messages
        .iter()
        .filter(|m| m.system.is_none() && m.deleted.is_none() && m.parent.is_none())
        .map(|m| {
            let (anchor, text) = comment_of(doc, &m.text);
            let (section, heading, quote) = match anchor {
                Some((a, heading)) => (Some(a.section), Some(heading).filter(|h| !h.is_empty()), a.quote),
                None => (None, None, String::new()),
            };
            Comment {
                seq: m.seq,
                at: m.at,
                by: by(m),
                section,
                heading,
                quote,
                text,
                replies: m.thread.as_ref().map_or(0, |t| t.replies),
                replied_at: m.thread.as_ref().filter(|t| t.replies > 0).map(|t| t.last),
            }
        })
        .collect();
    out.sort_by_key(|c| c.seq);
    out
}

/// What of control's `AgentMessages` is read here.
#[derive(Deserialize)]
struct Page {
    messages: Vec<ChatMessage>,
    #[serde(default)]
    more: bool,
}

/// A team Doc's comments, read from its thread through control as this
/// machine's agent (its owner's `threads.read` over the Doc's project).
/// Whether there were more than were read. Control's own sentence on a
/// refusal.
pub async fn read(cloud: &dyn Cloud, doc: &str) -> Result<(Vec<Comment>, bool), String> {
    let path = format!("{}?limit={READ}", agent_messages(doc));
    let got = cloud.call("GET", path, Body::None).await.map_err(|e| e.sentence())?;
    let page: Page =
        serde_json::from_value(got).map_err(|e| format!("control's answer isn't a thread's messages: {e}"))?;
    Ok((of_messages(doc, &page.messages), page.more))
}

/// The comments as lines for an agent to read: one each, oldest first.
pub fn lines(comments: &[Comment]) -> String {
    let mut out = String::new();
    for c in comments {
        let mut on = match (&c.section, &c.heading) {
            (Some(s), Some(h)) => format!(" on {s} {h:?}"),
            (Some(s), None) => format!(" on {s}"),
            _ => String::new(),
        };
        if !c.quote.is_empty() {
            on += &format!(" (“{}”)", cut(&c.quote, 120));
        }
        let replies = match c.replies {
            0 => String::new(),
            1 => " [1 reply]".to_owned(),
            n => format!(" [{n} replies]"),
        };
        let text = cut(&c.text.replace('\n', " "), LINE_MAX);
        out += &format!("\n#{} {}{on}{replies}: {text}", c.seq, c.by);
    }
    out
}

/// `s` cut to `max` characters, with an ellipsis when it was longer.
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    format!("{}…", s.chars().take(max).collect::<String>().trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arugula_control_wire::chat::{ChatAgent, ChatThread};
    use serde_json::json;

    const URL: &str = "https://app.arugula.io/p/prj_1/docs/pdc_1";

    fn message(seq: i64, name: &str, text: &str) -> ChatMessage {
        serde_json::from_value(json!({
            "seq": seq, "at": 1000 + seq as u64, "author": "acc_1", "name": name, "text": text,
            "quote": null, "pane": null, "mentions": [], "edited": null, "deleted": null, "imported": null,
        }))
        .unwrap()
    }

    /// The web's shape reads back: the section, its heading, the quote over
    /// one or more lines, and what was said; a link to another Doc, or no
    /// link, is a plain message.
    #[test]
    fn a_comment_reads_as_the_web_writes_it() {
        let text = format!("[On “Risks”]({URL}#s2)\n> the deploy\n> waits\n\nShip it Friday.\n\n@dust/lead");
        let (anchor, said) = comment_of("pdc_1", &text);
        let (a, heading) = anchor.unwrap();
        assert_eq!(a, Anchor { section: "s2".into(), quote: "the deploy waits".into() });
        assert_eq!(heading, "Risks");
        assert_eq!(said, "Ship it Friday.\n\n@dust/lead");
        // A page's address with the title's slug after the id.
        let slug = format!("[On “Goal”]({URL}-plan#s1)\n\nYes.");
        assert_eq!(comment_of("pdc_1", &slug).0.unwrap().0.section, "s1");
        assert!(comment_of("pdc_2", &text).0.is_none(), "another Doc's");
        assert_eq!(comment_of("pdc_1", "just a note"), (None, "just a note".into()));
    }

    /// The thread's messages as comments: oldest first, without replies,
    /// deleted ones or what happened, with who wrote each and its replies.
    #[test]
    fn a_threads_messages_are_its_comments() {
        let mut agent = message(5, "Aaron", "plain note");
        agent.agent = Some(ChatAgent { machine: "m1".into(), machine_name: "dust".into(), session: None });
        let mut answered = message(3, "Jake", &format!("[On “Plan”]({URL}#s1)\n> step two\n\nWhy?"));
        answered.thread = Some(
            serde_json::from_value::<ChatThread>(json!({
                "replies": 2, "last": 9, "repliers": [], "following": false, "read": 0, "unread": 0, "mentions": 0,
            }))
            .unwrap(),
        );
        let mut gone = message(4, "Jake", "x");
        gone.deleted = Some(1);
        let mut reply = message(6, "Aaron", "because");
        reply.parent = Some(3);
        let got = of_messages("pdc_1", &[agent, answered, gone, reply]);
        assert_eq!(got.iter().map(|c| c.seq).collect::<Vec<_>>(), [3, 5]);
        assert_eq!(got[0].section.as_deref(), Some("s1"));
        assert_eq!(got[0].heading.as_deref(), Some("Plan"));
        assert_eq!((got[0].quote.as_str(), got[0].text.as_str()), ("step two", "Why?"));
        assert_eq!((got[0].replies, got[0].replied_at), (2, Some(9)));
        assert_eq!(got[1].by, "Aaron's agent on dust");
        assert!(got[1].section.is_none());
        let l = lines(&got);
        assert!(l.contains("\n#3 Jake on s1 \"Plan\" (“step two”) [2 replies]: Why?"), "{l}");
        assert!(l.contains("\n#5 Aaron's agent on dust: plain note"), "{l}");
    }

    /// Control's thread of the Doc, by its `pdc_` id: one read, its
    /// comments, and a refusal in control's words.
    #[tokio::test]
    async fn read_asks_control_for_the_docs_thread() {
        use super::super::team::Refused;
        use futures_util::future::BoxFuture;
        use serde_json::Value;
        use std::sync::Mutex;

        #[derive(Default)]
        struct Thread {
            paths: Mutex<Vec<String>>,
            refuse: bool,
        }
        impl Cloud for Thread {
            fn call(&self, method: &'static str, path: String, _: Body) -> BoxFuture<'_, Result<Value, Refused>> {
                Box::pin(async move {
                    assert_eq!(method, "GET");
                    self.paths.lock().unwrap().push(path);
                    if self.refuse {
                        return Err(Refused::Said("this machine has no threads.read grant".into()));
                    }
                    let text = format!("[On “Plan”]({URL}#s1)\n\nYes.");
                    Ok(json!({
                        "room": { "id": "ob_1" },
                        "messages": [message(7, "Aaron", &text)],
                        "more": true,
                    }))
                })
            }
        }
        let cloud = Thread::default();
        let (got, more) = read(&cloud, "pdc_1").await.unwrap();
        assert_eq!(*cloud.paths.lock().unwrap(), ["/api/daemon/chat/rooms/pdc_1/messages?limit=200"]);
        assert_eq!((got.len(), got[0].text.as_str(), more), (1, "Yes.", true));
        let refused = Thread { refuse: true, ..Default::default() };
        assert_eq!(read(&refused, "pdc_1").await.unwrap_err(), "this machine has no threads.read grant");
    }
}
