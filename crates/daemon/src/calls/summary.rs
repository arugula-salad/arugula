//! A call's summary (Arugula #1923), written here, on the machine that
//! transcribed the call's end, so no audio or text goes anywhere new.
//!
//! The call's `last`, `ended` batch is answered a [`CallSummaryTicket`]
//! with the whole call's transcript, whichever machines posted it (the
//! lease moves to a character's machine and back). [`summarise`] asks
//! Haiku for what was decided, what's still open and what to do next, and
//! posts it to the room as a `summary` message. What to do next goes as
//! proposals: a person makes each with one click, as themselves, or
//! dismisses it; nothing here writes it. What was done while the call
//! ran (the ticket's `made`, Arugula #2060) goes to the model too: a
//! proposal one of those already does goes as done, with its link, and an
//! open question one answers as answered, so nobody files it twice.
//!
//! The model, as the talker reaches it (#2002): Anthropic's API when
//! `ANTHROPIC_API_KEY` is in the daemon's environment, else Claude Code's
//! `claude -p` with no tools. `ARUGULA_SUMMARY_LLM` picks one (`api`,
//! `cli`, or `fake`, a model of no model for tests), and
//! `ARUGULA_SUMMARY_MODEL` the API's model.

use std::{path::PathBuf, process::Stdio, time::Duration};

use arugula_control_wire::chat::{
    CallMade, CallMadeKind, CallProposal, CallProposalDone, CallProposalKind, CallSummary, CallSummaryTicket,
    ChatCallSummary, MAX_TEXT, SummaryPoint, TranscriptItem, TranscriptLine, agent_room_call_summary, summary_text,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::server::App;

/// A call with fewer lines than this, and shorter than [`ENOUGH_TIME`],
/// has nothing to summarise.
const ENOUGH_LINES: usize = 10;
const ENOUGH_TIME: u64 = 2 * 60 * 1000;
/// The most of a transcript the model reads: about 100k tokens. A longer
/// call keeps its start and its end.
const MAX_TRANSCRIPT: usize = 400 * 1024;
/// At most so many of each.
const MAX_POINTS: usize = 12;
const MAX_PROPOSALS: usize = 8;
const MAX_OPTIONS: usize = 4;
/// The most of what was done during the call the model reads.
const MAX_MADE: usize = 60;
/// The longest point, title or body kept.
const MAX_POINT: usize = 300;
const MAX_BODY: usize = 1500;
/// How long the model has.
const LLM_TIME: Duration = Duration::from_secs(180);
const MODEL: &str = "claude-haiku-4-5";

const SYSTEM: &str = "You summarise a voice call for the people on it. You get its transcript, one numbered \
line per turn, as `[N] Name: text`. Speech-to-text makes mistakes: read through them.

Answer with only a JSON object (no prose, no code fence):
{\"decisions\": [{\"text\": \"…\", \"line\": N}],
 \"questions\": [{\"text\": \"…\", \"line\": N}],
 \"proposals\": [{\"kind\": \"issue\" | \"ask\", \"title\": \"…\", \"body\": \"…\", \"options\": [\"…\"], \"who\": \"Name\", \"said_by\": \"Name\", \"line\": N}]}

- decisions: what the people on the call agreed, each one short sentence, in the call's order.
- questions: what was asked or raised and not settled.
- proposals: only work someone on the call said should be done, or a decision they said someone should make. \
`issue` for work to track (title: what to do, as an issue's title; body: the context from the call, a few \
sentences). `ask` for a decision to put to one named person (title: the question; options: up to four \
answers if the call named them; who: that person's name as said). said_by: who proposed it.
- line: the number of the line it came from.
- Leave out small talk. Empty lists are fine. Never invent what wasn't said.

After the transcript may come what was done while the call ran, one per line, as `[dN] …`: issues filed, \
asks raised or answered, posts in the room. When one of them already does a proposal (the same work filed as \
an issue, the same decision asked or answered), still list the proposal, with \"done\": \"dN\". When one \
answers an open question, still list the question, with \"done\": \"dN\". Only when it's plainly the same \
thing; otherwise leave done out.";

/// The line before what was done during the call, in the prompt.
const MADE_HEADING: &str = "Done while the call ran:";

/// Summarise the call `ticket` covers and post it to `room`: nothing when
/// it's too short to summarise or the model fails, which the log says.
pub async fn summarise(app: &App, room: &str, ticket: CallSummaryTicket) {
    let Some(call) = Call::of(&ticket.items) else {
        tracing::info!("call in {room}: too short to summarise");
        return;
    };
    let llm = Llm::pick();
    let made = &ticket.made[..ticket.made.len().min(MAX_MADE)];
    let said = match tokio::time::timeout(LLM_TIME, llm.ask(&call.prompt(made))).await {
        Ok(Ok(said)) => said,
        Ok(Err(e)) => {
            tracing::warn!("call in {room}: no summary: the model ({}): {e}", llm.name());
            return;
        }
        Err(_) => {
            tracing::warn!("call in {room}: no summary: the model ({}) took too long", llm.name());
            return;
        }
    };
    let summary = call.summary(said, made);
    let body = serde_json::to_value(CallSummary { ticket: ticket.ticket, summary }).unwrap_or_default();
    if let Err(e) = app.control.cloud(reqwest::Method::POST, &agent_room_call_summary(room), Some(&body)).await {
        tracing::warn!("call in {room}: posting its summary: {e:?}");
    }
}

/// A call's lines, as the model reads them.
#[derive(Debug)]
struct Call<'a> {
    lines: Vec<&'a TranscriptLine>,
}

impl<'a> Call<'a> {
    /// The call `items` say, if there's enough of it to summarise.
    fn of(items: &'a [TranscriptItem]) -> Option<Self> {
        let lines: Vec<_> = items
            .iter()
            .filter_map(|i| match i {
                TranscriptItem::Line(l) if !l.text.trim().is_empty() => Some(l),
                _ => None,
            })
            .collect();
        let call = Call { lines };
        let (start, end) = call.span();
        (!call.lines.is_empty() && (call.lines.len() >= ENOUGH_LINES || end.saturating_sub(start) >= ENOUGH_TIME))
            .then_some(call)
    }

    fn span(&self) -> (u64, u64) {
        let start = self.lines.iter().map(|l| l.at).min().unwrap_or_default();
        let end = self.lines.iter().map(|l| l.end.max(l.at)).max().unwrap_or_default();
        (start, end)
    }

    /// The transcript, then what was done while the call ran, as the model
    /// reads them.
    fn prompt(&self, made: &[CallMade]) -> String {
        let transcript = self.transcript();
        if made.is_empty() {
            return transcript;
        }
        let made: Vec<String> = made
            .iter()
            .enumerate()
            .map(|(n, m)| {
                let what = match m.kind {
                    CallMadeKind::Issue => "Issue filed",
                    CallMadeKind::Ask => "Ask raised",
                    CallMadeKind::Answer => "Ask answered",
                    CallMadeKind::Post => "Posted",
                };
                let item = m.item.as_deref().map(|i| format!(" {i}")).unwrap_or_default();
                let by = Some(m.by.trim()).filter(|b| !b.is_empty()).map(|b| format!(" by {b}")).unwrap_or_default();
                format!("[d{n}] {what}{item}{by}: {}", clip(&m.title, MAX_POINT).replace('\n', " "))
            })
            .collect();
        format!("{transcript}\n\n{MADE_HEADING}\n{}", made.join("\n"))
    }

    /// The transcript, one numbered line per turn, its middle left out when
    /// it's longer than the model reads.
    fn transcript(&self) -> String {
        let all: Vec<String> =
            self.lines.iter().enumerate().map(|(n, l)| format!("[{n}] {}: {}", l.name.trim(), l.text.trim())).collect();
        let total: usize = all.iter().map(|l| l.len() + 1).sum();
        if total <= MAX_TRANSCRIPT {
            return all.join("\n");
        }
        let (mut head, mut tail, mut used) = (vec![], vec![], 0);
        let (mut i, mut j) = (0, all.len());
        while i < j {
            let take_head = head.len() <= tail.len();
            let l = if take_head { &all[i] } else { &all[j - 1] };
            if used + l.len() + 1 > MAX_TRANSCRIPT {
                break;
            }
            used += l.len() + 1;
            if take_head {
                head.push(l.clone());
                i += 1;
            } else {
                tail.push(l.clone());
                j -= 1;
            }
        }
        tail.reverse();
        format!("{}\n[… {} lines left out …]\n{}", head.join("\n"), j - i, tail.join("\n"))
    }

    /// When line `n` was said.
    fn at(&self, n: Option<usize>) -> Option<u64> {
        n.and_then(|n| self.lines.get(n)).map(|l| l.at)
    }

    /// The summary the model's answer makes, held to its limits, with what
    /// was done during the call (`made`) marked where the model saw it.
    fn summary(&self, said: Said, made: &[CallMade]) -> ChatCallSummary {
        let made_at = |d: &Option<String>| -> Option<&CallMade> {
            let n: usize = d.as_deref()?.trim().trim_start_matches(['d', 'D']).parse().ok()?;
            made.get(n)
        };
        let (started_at, ended_at) = self.span();
        let mut people: Vec<String> = vec![];
        for l in &self.lines {
            let name = l.name.trim();
            if !name.is_empty() && !people.iter().any(|p| p == name) {
                people.push(name.to_owned());
            }
        }
        let points = |ps: Vec<SaidPoint>| -> Vec<SummaryPoint> {
            ps.into_iter()
                .filter(|p| !p.text.trim().is_empty())
                .take(MAX_POINTS)
                .map(|p| SummaryPoint {
                    text: clip(&p.text, MAX_POINT),
                    at: self.at(p.line),
                    answered: made_at(&p.done).cloned(),
                })
                .collect()
        };
        let proposals = said
            .proposals
            .into_iter()
            .filter(|p| !p.title.trim().is_empty())
            .take(MAX_PROPOSALS)
            .enumerate()
            .map(|(n, p)| {
                let kind =
                    if p.kind.eq_ignore_ascii_case("ask") { CallProposalKind::Ask } else { CallProposalKind::Issue };
                CallProposal {
                    id: format!("p{}", n + 1),
                    kind,
                    title: clip(&p.title, MAX_POINT),
                    body: clip(&p.body, MAX_BODY),
                    options: p
                        .options
                        .iter()
                        .filter(|o| !o.trim().is_empty())
                        .take(MAX_OPTIONS)
                        .map(|o| clip(o, 80))
                        .collect(),
                    who: name(p.who),
                    said_by: name(p.said_by),
                    at: self.at(p.line),
                    done: made_at(&p.done).and_then(|m| already(kind, m)),
                    makes: None,
                }
            })
            .collect();
        let mut s = ChatCallSummary {
            from: 0,
            to: 0,
            started_at,
            ended_at,
            people,
            decisions: points(said.decisions),
            questions: points(said.questions),
            proposals,
            files_in: None,
        };
        // Its Markdown is the message's text: hold it to a message's size.
        while summary_text(&s).len() > MAX_TEXT {
            if s.questions.pop().is_none() && s.decisions.pop().is_none() && s.proposals.pop().is_none() {
                break;
            }
        }
        s
    }
}

/// A proposal of `kind` that `m`, done during the call, already does:
/// done, with its link. Only an issue does an issue, and an ask raised or
/// answered an ask; a post links nowhere to make it from.
fn already(kind: CallProposalKind, m: &CallMade) -> Option<CallProposalDone> {
    let fits = match kind {
        CallProposalKind::Issue => m.kind == CallMadeKind::Issue,
        CallProposalKind::Ask => matches!(m.kind, CallMadeKind::Ask | CallMadeKind::Answer),
    };
    (fits && m.item.is_some()).then(|| CallProposalDone {
        made: true,
        by: String::new(),
        name: m.by.clone(),
        at: m.at,
        item: m.item.clone(),
        url: m.url.clone(),
        already: true,
    })
}

fn clip(s: &str, most: usize) -> String {
    let s = s.trim();
    if s.len() <= most {
        return s.to_owned();
    }
    let mut end = most;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", s[..end].trim_end())
}

fn name(n: Option<String>) -> Option<String> {
    n.map(|n| clip(&n, 80)).filter(|n| !n.is_empty())
}

/// What the model answers.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Said {
    decisions: Vec<SaidPoint>,
    questions: Vec<SaidPoint>,
    proposals: Vec<SaidProposal>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SaidPoint {
    text: String,
    line: Option<usize>,
    /// What done during the call answers it: `dN`.
    done: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SaidProposal {
    kind: String,
    title: String,
    body: String,
    options: Vec<String>,
    who: Option<String>,
    said_by: Option<String>,
    line: Option<usize>,
    /// What done during the call already does it: `dN`.
    done: Option<String>,
}

/// The JSON object in a model's text: all of it, or between its first `{`
/// and last `}` when it wrapped it in a fence or a sentence.
fn said_of(text: &str) -> Result<Said, String> {
    let (Some(a), Some(b)) = (text.find('{'), text.rfind('}')) else {
        return Err("no JSON in its answer".into());
    };
    serde_json::from_str(&text[a..=b]).map_err(|e| format!("its answer: {e}"))
}

/// Which model summarises.
#[derive(Debug, PartialEq, Eq)]
enum Llm {
    Api { key: String, model: String },
    Cli(PathBuf),
    Fake,
}

impl Llm {
    fn pick() -> Self {
        let kind = std::env::var("ARUGULA_SUMMARY_LLM").unwrap_or_default();
        let key = std::env::var("ANTHROPIC_API_KEY").ok().filter(|k| !k.is_empty());
        Self::of(&kind, key)
    }

    fn of(kind: &str, key: Option<String>) -> Self {
        let model = std::env::var("ARUGULA_SUMMARY_MODEL").unwrap_or_else(|_| MODEL.into());
        match (kind, key) {
            ("fake", _) => Llm::Fake,
            ("cli", _) | ("api", None) => Llm::Cli(claude()),
            (_, Some(key)) => Llm::Api { key, model },
            (_, None) => Llm::Cli(claude()),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Llm::Api { .. } => "api",
            Llm::Cli(_) => "cli",
            Llm::Fake => "fake",
        }
    }

    async fn ask(&self, transcript: &str) -> Result<Said, String> {
        match self {
            Llm::Api { key, model } => api(key, model, transcript).await,
            Llm::Cli(claude) => cli(claude, transcript).await,
            Llm::Fake => Ok(fake(transcript)),
        }
    }
}

/// Claude Code's `claude`: on the daemon's `PATH`, or where its installer
/// puts it. The talker's too (`talker.start`'s `claude`, Arugula #2054).
pub(crate) fn claude() -> PathBuf {
    let name = if cfg!(windows) { "claude.exe" } else { "claude" };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join(name);
            if p.is_file() {
                return p;
            }
        }
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    home.map(|h| [h.join(".local/bin").join(name), h.join(".claude/local").join(name)])
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .unwrap_or_else(|| name.into())
}

/// Anthropic's API, its answer as a forced tool call.
async fn api(key: &str, model: &str, transcript: &str) -> Result<Said, String> {
    let point = json!({ "type": "object", "properties": {
        "text": { "type": "string" }, "line": { "type": "integer" }, "done": { "type": "string" } },
        "required": ["text"] });
    let schema = json!({ "type": "object", "properties": {
        "decisions": { "type": "array", "items": point },
        "questions": { "type": "array", "items": point },
        "proposals": { "type": "array", "items": { "type": "object", "properties": {
            "kind": { "type": "string", "enum": ["issue", "ask"] },
            "title": { "type": "string" }, "body": { "type": "string" },
            "options": { "type": "array", "items": { "type": "string" } },
            "who": { "type": "string" }, "said_by": { "type": "string" }, "line": { "type": "integer" },
            "done": { "type": "string" } },
            "required": ["kind", "title"] } } },
        "required": ["decisions", "questions", "proposals"] });
    let body = json!({
        "model": model,
        "max_tokens": 4096,
        "system": SYSTEM,
        "messages": [{ "role": "user", "content": transcript }],
        "tools": [{ "name": "summary", "description": "The call's summary.", "input_schema": schema }],
        "tool_choice": { "type": "tool", "name": "summary" },
    });
    let r = crate::roots::client()
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("the API: {e}"))?;
    let status = r.status();
    let v: Value = r.json().await.map_err(|e| format!("the API's answer: {e}"))?;
    if !status.is_success() {
        let why = v["error"]["message"].as_str().unwrap_or("no reason given");
        return Err(format!("the API said {status}: {why}"));
    }
    let input = v["content"]
        .as_array()
        .and_then(|c| c.iter().find(|b| b["type"] == "tool_use"))
        .map(|b| b["input"].clone())
        .ok_or("the API answered no summary")?;
    serde_json::from_value(input).map_err(|e| format!("the API's summary: {e}"))
}

/// Claude Code's `claude -p`, with no tools, settings or MCP, the
/// transcript on its stdin.
async fn cli(claude: &PathBuf, transcript: &str) -> Result<Said, String> {
    let mut child = tokio::process::Command::new(claude)
        .args([
            "-p",
            "--model",
            "haiku",
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--no-session-persistence",
            "--output-format",
            "json",
            "--system-prompt",
            SYSTEM,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("starting {}: {e}", claude.display()))?;
    let mut stdin = child.stdin.take().ok_or("claude's stdin")?;
    stdin.write_all(transcript.as_bytes()).await.map_err(|e| format!("writing to claude: {e}"))?;
    drop(stdin);
    let out = child.wait_with_output().await.map_err(|e| format!("claude: {e}"))?;
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| format!("claude exited {}", out.status))?;
    if v["is_error"] == true {
        return Err(format!("claude: {}", v["result"].as_str().unwrap_or("an error")));
    }
    said_of(v["result"].as_str().ok_or("claude answered no result")?)
}

/// A model of no model, for tests: a line that says "we decided" is a
/// decision, one that ends in `?` a question, and "file an issue to …" or
/// "ask NAME whether …" a proposal. Something done during the call whose
/// title holds a proposal's title, or a question's words, does it.
fn fake(prompt: &str) -> Said {
    let (transcript, made) = prompt.split_once(&format!("\n\n{MADE_HEADING}\n")).unwrap_or((prompt, ""));
    let made: Vec<(String, String)> = made
        .lines()
        .filter_map(|l| {
            let (id, rest) = l.strip_prefix('[')?.split_once("] ")?;
            Some((id.to_owned(), rest.split_once(": ")?.1.to_lowercase()))
        })
        .collect();
    let done = |what: &str| {
        let what = what.trim().trim_end_matches(['.', '?']).to_lowercase();
        made.iter().find(|(_, title)| !what.is_empty() && title.contains(&what)).map(|(id, _)| id.clone())
    };
    let mut said = Said::default();
    for row in transcript.lines() {
        let Some((n, rest)) = row.strip_prefix('[').and_then(|r| r.split_once("] ")) else { continue };
        let Some((who, text)) = rest.split_once(": ") else { continue };
        let line = n.parse().ok();
        let lower = text.to_lowercase();
        if lower.contains("we decided") {
            said.decisions.push(SaidPoint { text: text.into(), line, done: None });
        } else if let Some(i) = lower.find("file an issue to ") {
            let title = text[i + "file an issue to ".len()..].trim_end_matches('.');
            said.proposals.push(SaidProposal {
                kind: "issue".into(),
                title: title.into(),
                body: text.into(),
                said_by: Some(who.into()),
                line,
                done: done(title),
                ..Default::default()
            });
        } else if let Some(i) = lower.find("ask ") {
            let rest = &text[i + 4..];
            let (name, question) = rest.split_once(" whether ").unwrap_or((rest, rest));
            said.proposals.push(SaidProposal {
                kind: "ask".into(),
                title: format!("{}?", question.trim_end_matches(['.', '?'])),
                options: vec!["Yes".into(), "No".into()],
                who: Some(name.into()),
                said_by: Some(who.into()),
                line,
                done: done(question),
                ..Default::default()
            });
        } else if text.trim_end().ends_with('?') {
            said.questions.push(SaidPoint { text: text.into(), line, done: done(text) });
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use arugula_control_wire::chat::{CallPause, CallSpeaker};

    fn line(name: &str, text: &str, at: u64) -> TranscriptItem {
        TranscriptItem::Line(TranscriptLine {
            speaker: CallSpeaker { kind: "account".into(), id: name.to_lowercase() },
            name: name.into(),
            text: text.into(),
            at,
            end: at + 2000,
        })
    }

    /// A short call has nothing to summarise; ten lines, or two minutes,
    /// do; pauses aren't lines.
    #[test]
    fn a_call_needs_ten_lines_or_two_minutes() {
        let few: Vec<_> = (0..9).map(|i| line("Ada", "hm", i * 1000)).collect();
        assert!(Call::of(&few).is_none());
        let mut ten = few.clone();
        ten.push(line("Bo", "ok", 9000));
        assert_eq!(Call::of(&ten).unwrap().lines.len(), 10);
        let long = vec![line("Ada", "hi", 0), line("Bo", "bye", 119_000)];
        assert!(Call::of(&long).is_some(), "two minutes from first to last");
        let paused = TranscriptItem::Paused(CallPause {
            by: CallSpeaker { kind: "account".into(), id: "ada".into() },
            name: "Ada".into(),
            at: 1,
        });
        assert!(Call::of(&[paused, line("Ada", "  ", 0)]).is_none());
    }

    /// The fake model's summary goes back to the lines it came from, by
    /// who first spoke, numbered proposals, and within a message's size.
    #[test]
    fn the_summary_points_at_its_lines() {
        let mut items = vec![
            line("Ada", "So we decided to ship it Thursday.", 1000),
            line("Bo", "Who tells support?", 5000),
            line("Ada", "Bo, file an issue to write the release notes.", 9000),
            line("Bo", "And ask Cy whether we need a flag.", 13_000),
        ];
        items.extend((0..8).map(|i| line("Cy", "mm", 20_000 + i * 1000)));
        let call = Call::of(&items).unwrap();
        let prompt = call.prompt(&[]);
        assert!(prompt.starts_with("[0] Ada: So we decided"), "{prompt}");
        let s = call.summary(fake(&prompt), &[]);
        assert_eq!(s.people, ["Ada", "Bo", "Cy"]);
        assert_eq!((s.started_at, s.ended_at), (1000, 29_000));
        assert_eq!(
            s.decisions,
            [SummaryPoint { text: "So we decided to ship it Thursday.".into(), at: Some(1000), answered: None }]
        );
        assert_eq!(s.questions[0].at, Some(5000));
        assert_eq!(s.proposals.len(), 2);
        let (issue, ask) = (&s.proposals[0], &s.proposals[1]);
        assert_eq!(
            (issue.id.as_str(), issue.kind, issue.title.as_str()),
            ("p1", CallProposalKind::Issue, "write the release notes")
        );
        assert_eq!(issue.said_by.as_deref(), Some("Ada"));
        assert_eq!((ask.id.as_str(), ask.kind, ask.who.as_deref()), ("p2", CallProposalKind::Ask, Some("Cy")));
        assert_eq!(ask.title, "we need a flag?");
        assert!(issue.done.is_none() && ask.done.is_none(), "nothing is made by itself");
    }

    /// A call where Chief filed an issue while it ran (Arugula #2060): the
    /// summary shows that proposal filed, with its link and nothing to
    /// click, the question it answered answered, and only the new one
    /// waiting to be made. Something done that isn't an issue doesn't
    /// mark an issue's proposal.
    #[test]
    fn what_was_done_during_the_call_is_marked_done() {
        let mut items = vec![
            line("Aaron", "Chief, file an issue to play a tone when Chief joins and leaves.", 1000),
            line("Chief", "Filed as 2058.", 3000),
            line("Aaron", "How long is the window?", 5000),
            line("Aaron", "And file an issue to tune when Chief jumps in.", 7000),
            line("Aaron", "Then file an issue to write the release notes.", 9000),
            line("Aaron", "Ask Jake whether we ship the fix.", 11_000),
        ];
        items.extend((0..6).map(|i| line("Jake", "mm", 20_000 + i * 1000)));
        let made = vec![
            CallMade {
                kind: CallMadeKind::Issue,
                item: Some("#2058".into()),
                url: Some("/issues/iss_58".into()),
                title: "Play a tone when Chief joins and leaves; how long is the window: 8 s".into(),
                by: "Chief".into(),
                at: 2500,
                ..Default::default()
            },
            CallMade {
                kind: CallMadeKind::Post,
                seq: Some(40),
                title: "Handing off: tune when Chief jumps in".into(),
                by: "Chief".into(),
                at: 7500,
                ..Default::default()
            },
            CallMade {
                kind: CallMadeKind::Answer,
                item: Some("#2057".into()),
                url: Some("/boards/brd_1".into()),
                title: "Do we ship the fix? Yes".into(),
                by: "Jake".into(),
                at: 12_000,
                ..Default::default()
            },
        ];
        let call = Call::of(&items).unwrap();
        let prompt = call.prompt(&made);
        assert!(
            prompt.contains("\n\nDone while the call ran:\n[d0] Issue filed #2058 by Chief: Play a tone"),
            "{prompt}"
        );
        assert!(prompt.contains("[d1] Posted by Chief: Handing off"), "{prompt}");
        let s = call.summary(fake(&prompt), &made);
        let [tone, tune, notes, ship] = &s.proposals[..] else { panic!("{:?}", s.proposals) };
        let done = tone.done.as_ref().expect("filed during the call");
        assert!(done.made && done.already && done.by.is_empty());
        assert_eq!((done.item.as_deref(), done.url.as_deref()), (Some("#2058"), Some("/issues/iss_58")));
        assert_eq!(done.name, "Chief");
        assert!(tune.done.is_none(), "a post isn't an issue: it can still be made");
        assert!(notes.done.is_none(), "nothing did it");
        assert_eq!(ship.done.as_ref().and_then(|d| d.item.as_deref()), Some("#2057"), "an answered ask does an ask");
        assert_eq!(s.questions[0].answered.as_ref().and_then(|m| m.item.as_deref()), Some("#2058"));
        assert!(summary_text(&s).contains("- Issue: play a tone when Chief joins and leaves (filed as #2058)"));
        // A model that names nothing there, or names a post for an issue, marks nothing.
        let said = Said {
            proposals: vec![
                SaidProposal { kind: "issue".into(), title: "a".into(), done: Some("d9".into()), ..Default::default() },
                SaidProposal { kind: "issue".into(), title: "b".into(), done: Some("d1".into()), ..Default::default() },
                SaidProposal { kind: "issue".into(), title: "c".into(), done: Some("0".into()), ..Default::default() },
            ],
            ..Default::default()
        };
        let s = call.summary(said, &made);
        assert!(s.proposals[0].done.is_none() && s.proposals[1].done.is_none());
        assert_eq!(s.proposals[2].done.as_ref().and_then(|d| d.item.as_deref()), Some("#2058"));
    }

    /// What a model says is held to the limits: too many, too long, empty,
    /// or a line that isn't one.
    #[test]
    fn a_models_answer_is_held_to_its_limits() {
        let items: Vec<_> = (0..10).map(|i| line("Ada", "words", i * 1000)).collect();
        let call = Call::of(&items).unwrap();
        let said: Said = said_of(&format!(
            "Here it is:\n```json\n{}\n```",
            json!({
                "decisions": (0..40).map(|i| json!({ "text": "x".repeat(2000), "line": i })).collect::<Vec<_>>(),
                "questions": [{ "text": "  " }],
                "proposals": [{ "kind": "ASK", "title": "t", "options": ["a", "b", "c", "d", "e", ""], "who": "" },
                              { "kind": "issue", "title": "" }],
            })
        ))
        .unwrap();
        let s = call.summary(said, &[]);
        assert!(summary_text(&s).len() <= MAX_TEXT);
        assert!(!s.decisions.is_empty() && s.decisions.len() <= MAX_POINTS);
        assert!(s.decisions[0].text.ends_with('…') && s.decisions[0].text.len() <= MAX_POINT + 3);
        assert_eq!(s.decisions[0].at, Some(0));
        assert!(s.questions.is_empty());
        assert_eq!(s.proposals.len(), 1);
        assert_eq!(
            (s.proposals[0].kind, s.proposals[0].options.len(), &s.proposals[0].who),
            (CallProposalKind::Ask, 4, &None)
        );
        assert!(said_of("no").is_err());
    }

    /// A long call keeps its start and its end, and says what's left out.
    #[test]
    fn a_long_transcript_keeps_both_ends() {
        let long = "y".repeat(1000);
        let items: Vec<_> = (0..1000).map(|i| line("Ada", &format!("{i} {long}"), i * 1000)).collect();
        let p = Call::of(&items).unwrap().prompt(&[]);
        assert!(p.len() <= MAX_TRANSCRIPT + 100);
        assert!(p.starts_with("[0] Ada: 0 ") && p.ends_with(&format!("999 {long}")));
        assert!(p.contains("lines left out"));
    }

    /// The API with a key, else Claude Code's CLI, unless told; never the
    /// API without one.
    #[test]
    fn the_model_is_the_api_with_a_key() {
        assert!(matches!(Llm::of("", Some("k".into())), Llm::Api { .. }));
        assert!(matches!(Llm::of("", None), Llm::Cli(_)));
        assert!(matches!(Llm::of("api", None), Llm::Cli(_)));
        assert!(matches!(Llm::of("cli", Some("k".into())), Llm::Cli(_)));
        assert_eq!(Llm::of("fake", Some("k".into())), Llm::Fake);
    }
}
