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
//! What was tracked apart from the call (the ticket's `tracked`, Arugula
//! #2127: the open issues on the boards its work went to, their open
//! asks, and issues closed lately) goes too: a proposal one of those
//! already covers goes as already tracked, a question asked on a row
//! links that ask, and a decision links where it's recorded. A proposal
//! the model left unmarked whose title is exactly one of theirs (once
//! normalised, never fuzzy) is marked all the same. A post in the room
//! while the call ran that says the work is done (a board's lead's
//! report, say, Arugula #2150) marks a proposal done too, by the post's
//! seq; one that only asks for it doesn't. Work several of them cover
//! between them (Arugula #2248: three issues that together are the
//! proposal) goes as done by each, and an issue the call named by its #N
//! is among what's tracked, control's to find. Something only one
//! person on the call can do goes as a to-do for them (Arugula #2133),
//! when control takes one (the ticket's `todos`) and they spoke on the
//! call; else as an open question, for them.
//!
//! The model, as the talker reaches it (#2002): Anthropic's API when
//! `ANTHROPIC_API_KEY` is in the daemon's environment, else Claude Code's
//! `claude -p` with no tools. `ARUGULA_SUMMARY_LLM` picks one (`api`,
//! `cli`, or `fake`, a model of no model for tests), and
//! `ARUGULA_SUMMARY_MODEL` the API's model.

use std::{path::PathBuf, process::Stdio, time::Duration};

use arugula_control_wire::chat::{
    CallItemLink, CallMade, CallMadeKind, CallProposal, CallProposalDone, CallProposalKind, CallSummary,
    CallSummaryTicket, ChatCallSummary, MAX_TEXT, SummaryPoint, TranscriptItem, TranscriptLine,
    agent_room_call_summary, summary_text,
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
/// The most items that mark one proposal done between them (Arugula #2248).
const MAX_ALREADY: usize = 6;
/// The most of what was done during the call the model reads.
const MAX_MADE: usize = 60;
/// The most of what was tracked apart from the call the model reads.
const MAX_TRACKED: usize = 150;
/// The longest point, title or body kept.
const MAX_POINT: usize = 300;
/// The most of a post in the room the model reads: an agent's report
/// names what it did in its first lines.
const MAX_POST: usize = 600;
const MAX_BODY: usize = 1500;
/// How long the model has.
const LLM_TIME: Duration = Duration::from_secs(180);
const MODEL: &str = "claude-haiku-4-5";

const SYSTEM: &str = "You summarise a voice call for the people on it. You get its transcript, one numbered \
line per turn, as `[N] Name: text`. Speech-to-text makes mistakes: read through them.

Answer with only a JSON object (no prose, no code fence):
{\"decisions\": [{\"text\": \"…\", \"line\": N}],
 \"questions\": [{\"text\": \"…\", \"line\": N}],
 \"proposals\": [{\"kind\": \"issue\" | \"ask\", \"title\": \"…\", \"body\": \"…\", \"options\": [\"…\"], \"who\": \"Name\", \"said_by\": \"Name\", \"line\": N, \"done\": [\"tN\"]}]}

- decisions: what the people on the call agreed, each one short sentence, in the call's order.
- questions: what was asked or raised and not settled.
- proposals: only work someone on the call said should be done, or a decision they said someone should make. \
`issue` for work to track (title: what to do, as an issue's title; body: the context from the call, a few \
sentences). `ask` for a decision to put to one named person (title: the question; options: up to four \
answers if the call named them; who: that person's name as said). said_by: who proposed it. A topic talked \
over, an idea mused on or something to look into isn't a proposal unless someone said it should be filed or \
done; it may be an open question.
- line: the number of the line it came from.
- Leave out small talk. Empty lists are fine. Never invent what wasn't said.

After the transcript may come what was done while the call ran, one per line, as `[dN] …`: issues filed, \
asks raised or answered, posts in the room and agents' hand-offs. Then what was tracked already, apart from \
the call, as `[tN] …`: open issues on the project's boards, open asks on their rows, issues closed lately, \
and issues the call named by their #N. Read both before you propose anything:
- When one of them already does or tracks a proposal (the same work, or work an issue there already holds; \
the same decision asked or answered), still list the proposal, with \"done\": [\"dN\"] or [\"tN\"]. When \
several together cover it (each holds part of the work, and between them they hold all of it), name each: \
\"done\": [\"t3\", \"t5\", \"t7\"].
- When one answers an open question, or the question is already asked there as an ask, still list the \
question, with \"done\" naming it.
- When a decision is recorded in one (an issue filed for it, an ask answered with it), give the decision \
\"done\" naming it.
- A proposal or question that names an issue's #N there is about that one.
- A post marks a proposal done only when it says that work is done (a report of it, a PR merged for it, a \
Doc section written for it), whoever posted it: an agent's posts say which session it is. A post that only \
asks for the work, or hands it off, doesn't.
Only when it's plainly the same thing; otherwise leave done out. What's listed there is only for done: never \
write its words into a decision, question or proposal the call didn't say.";

/// What the model is told of a to-do, when control takes one (Arugula
/// #2133).
const TODO_RULE: &str = "
- A proposal may also be `todo`: something only one named person on the call must do themselves, outside \
the software (share or open access to something, a credential, a sign-off, a purchase): title: what they're \
to do; who: that person's name as said. Not work an agent or anyone else could do: that's an `issue`.";

/// The line before what was done during the call, in the prompt.
const MADE_HEADING: &str = "Done while the call ran:";
/// The line before what was tracked apart from the call, in the prompt.
const TRACKED_HEADING: &str = "Tracked already, apart from the call:";

/// What came of [`summarise`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Summarised {
    /// Posted, as this message in the room.
    Posted(i64),
    /// Too short to summarise: nothing to post.
    TooShort,
    /// The model failed, or control refused the post: the log says why.
    Failed(String),
}

/// Summarise the call `ticket` covers and post it to `room`: nothing when
/// it's too short to summarise or the model fails, which the log says.
pub async fn summarise(app: &App, room: &str, ticket: CallSummaryTicket) -> Summarised {
    let Some(call) = Call::of(&ticket.items) else {
        tracing::info!("call in {room}: too short to summarise");
        return Summarised::TooShort;
    };
    let llm = Llm::pick();
    let made = &ticket.made[..ticket.made.len().min(MAX_MADE)];
    let tracked = &ticket.tracked[..ticket.tracked.len().min(MAX_TRACKED)];
    let seen = Seen { made, tracked, todos: ticket.todos };
    let failed = |why: String| {
        tracing::warn!("call in {room}: no summary: {why}");
        Summarised::Failed(why)
    };
    let said = match tokio::time::timeout(LLM_TIME, llm.ask(&call.prompt(&seen), seen.todos)).await {
        Ok(Ok(said)) => said,
        Ok(Err(e)) => return failed(format!("the model ({}): {e}", llm.name())),
        Err(_) => return failed(format!("the model ({}) took too long", llm.name())),
    };
    let summary = call.summary(said, &seen);
    let body = serde_json::to_value(CallSummary { ticket: ticket.ticket, summary }).unwrap_or_default();
    match app.control.cloud(reqwest::Method::POST, &agent_room_call_summary(room), Some(&body)).await {
        Ok(posted) => Summarised::Posted(posted["seq"].as_i64().unwrap_or_default()),
        Err(e) => failed(format!("posting it: {e:?}")),
    }
}

/// What the model is shown besides the transcript: what was done while
/// the call ran, `[dN]`, and what was tracked apart from it, `[tN]`; and
/// whether it may propose a to-do (control takes one, Arugula #2133).
#[derive(Debug, Default, Clone, Copy)]
struct Seen<'a> {
    made: &'a [CallMade],
    tracked: &'a [CallMade],
    todos: bool,
}

impl<'a> Seen<'a> {
    /// The one a model's `done` names: `dN` or `tN`, and whether it was
    /// tracked apart from the call. A bare `N` is `dN`; `#N` is the issue
    /// or ask of that item (Arugula #2248), what the call made first.
    fn of(&self, done: &Option<String>) -> Option<(&'a CallMade, bool)> {
        let d = done.as_deref()?.trim();
        if d.starts_with('#') {
            let item = |m: &&CallMade| m.kind != CallMadeKind::Post && m.item.as_deref() == Some(d);
            let made = self.made.iter().find(item).map(|m| (m, false));
            return made.or_else(|| self.tracked.iter().find(item).map(|m| (m, true)));
        }
        let (list, tracked, n) = match d.chars().next()? {
            't' | 'T' => (self.tracked, true, &d[1..]),
            'd' | 'D' => (self.made, false, &d[1..]),
            _ => (self.made, false, d),
        };
        Some((list.get(n.parse::<usize>().ok()?)?, tracked))
    }

    /// What a proposal of `kind` is done by, as the model's `done` names
    /// it (Arugula #2248): each item that fits, the first as its `item`
    /// and the rest `also`, or else a post's seq. A post never joins an
    /// item: an item's mark is a link, a post's the model's judgment.
    fn done(&self, kind: CallProposalKind, done: &[String]) -> Option<CallProposalDone> {
        let marks: Vec<CallProposalDone> =
            done.iter().filter_map(|d| self.of(&Some(d.clone()))).filter_map(|(m, t)| already(kind, m, t)).collect();
        let mut items = marks.iter().filter(|d| d.item.is_some());
        let Some(first) = items.next() else { return marks.into_iter().next() };
        let mut out = first.clone();
        for d in items {
            let item = d.item.clone().unwrap_or_default();
            if out.also.len() < MAX_ALREADY - 1
                && out.item.as_ref() != Some(&item)
                && !out.also.iter().any(|l| l.item == item)
            {
                out.also.push(CallItemLink { item, url: d.url.clone() });
            }
        }
        Some(out)
    }

    /// The one that does proposal `title` of `kind` by its exact title,
    /// once normalised (Arugula #2127): what the call made first, then what
    /// was tracked. Never fuzzy.
    fn same_title(&self, kind: CallProposalKind, title: &str) -> Option<(&'a CallMade, bool)> {
        let key = title_key(title);
        if key.is_empty() {
            return None;
        }
        let found = |list: &'a [CallMade]| {
            list.iter().find(|m| fits(kind, m) && m.item.is_some() && title_key(&m.title) == key)
        };
        found(self.made).map(|m| (m, false)).or_else(|| found(self.tracked).map(|m| (m, true)))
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

    /// The transcript, then what was done while the call ran and what was
    /// tracked apart from it, as the model reads them.
    fn prompt(&self, seen: &Seen) -> String {
        let mut out = self.transcript();
        let line = |id: String, what: &str, m: &CallMade| {
            let item = m.item.as_deref().map(|i| format!(" {i}")).unwrap_or_default();
            let by = Some(m.by.trim()).filter(|b| !b.is_empty());
            let by = match (by, m.agent.as_deref().map(str::trim).filter(|a| !a.is_empty())) {
                (Some(b), Some(a)) => format!(" by {b}'s agent ({a})"),
                (None, Some(a)) => format!(" by an agent ({a})"),
                (Some(b), None) => format!(" by {b}"),
                (None, None) => String::new(),
            };
            let most = if m.kind == CallMadeKind::Post { MAX_POST } else { MAX_POINT };
            format!("[{id}] {what}{item}{by}: {}", clip(&m.title, most).replace('\n', " "))
        };
        if !seen.made.is_empty() {
            let made: Vec<String> = seen
                .made
                .iter()
                .enumerate()
                .map(|(n, m)| {
                    let what = match m.kind {
                        CallMadeKind::Issue => "Issue filed",
                        CallMadeKind::Ask => "Ask raised",
                        CallMadeKind::Answer => "Ask answered",
                        CallMadeKind::Post => "Posted",
                    };
                    line(format!("d{n}"), what, m)
                })
                .collect();
            out = format!("{out}\n\n{MADE_HEADING}\n{}", made.join("\n"));
        }
        if !seen.tracked.is_empty() {
            let tracked: Vec<String> = seen
                .tracked
                .iter()
                .enumerate()
                .map(|(n, m)| {
                    let what = match (m.kind, m.closed) {
                        (CallMadeKind::Issue, false) if m.named => "Open issue the call named",
                        (CallMadeKind::Issue, true) if m.named => "Closed issue the call named",
                        (CallMadeKind::Issue, false) => "Open issue",
                        (CallMadeKind::Issue, true) => "Closed issue",
                        (CallMadeKind::Answer, _) => "Answered ask on",
                        _ => "Open ask on",
                    };
                    line(format!("t{n}"), what, m)
                })
                .collect();
            out = format!("{out}\n\n{TRACKED_HEADING}\n{}", tracked.join("\n"));
        }
        out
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

    /// The account on the call named `who`, as a to-do's person (Arugula
    /// #2133): the one person who spoke by that name, else none.
    fn person(&self, who: Option<&str>) -> Option<String> {
        let who = who?.trim();
        let mut ids = self
            .lines
            .iter()
            .filter(|l| l.speaker.kind == "account" && !who.is_empty() && l.name.trim().eq_ignore_ascii_case(who))
            .map(|l| l.speaker.id.as_str());
        let first = ids.next()?;
        ids.all(|id| id == first).then(|| first.to_owned())
    }

    /// When line `n` was said.
    fn at(&self, n: Option<usize>) -> Option<u64> {
        n.and_then(|n| self.lines.get(n)).map(|l| l.at)
    }

    /// The summary the model's answer makes, held to its limits, with what
    /// was done during the call or tracked apart from it (`seen`) marked
    /// where the model saw it, and where a proposal's title is exactly one
    /// of theirs. A to-do goes as one only when control takes one and its
    /// person spoke on the call; else as an open question, for them.
    fn summary(&self, mut said: Said, seen: &Seen) -> ChatCallSummary {
        let (started_at, ended_at) = self.span();
        let mut people: Vec<String> = vec![];
        for l in &self.lines {
            let name = l.name.trim();
            if !name.is_empty() && !people.iter().any(|p| p == name) {
                people.push(name.to_owned());
            }
        }
        let mut todo = vec![];
        let mut kept = vec![];
        for p in std::mem::take(&mut said.proposals) {
            if !p.kind.eq_ignore_ascii_case("todo") {
                kept.push(p);
                continue;
            }
            match self.person(p.who.as_deref()).filter(|_| seen.todos) {
                Some(person) => {
                    todo.push(person);
                    kept.push(p);
                }
                None => {
                    let who = p.who.as_deref().map(str::trim).filter(|w| !w.is_empty());
                    let text = match who {
                        Some(w) => format!("{} (for {w})", p.title.trim()),
                        None => p.title.trim().to_owned(),
                    };
                    said.questions.push(SaidPoint { text, line: p.line, done: None });
                }
            }
        }
        let mut todo = todo.into_iter();
        let points = |ps: Vec<SaidPoint>| -> Vec<SummaryPoint> {
            ps.into_iter()
                .filter(|p| !p.text.trim().is_empty())
                .take(MAX_POINTS)
                .map(|p| SummaryPoint {
                    text: clip(&p.text, MAX_POINT),
                    at: self.at(p.line),
                    answered: seen.of(&p.done).map(|(m, _)| m.clone()),
                })
                .collect()
        };
        let proposals = kept
            .into_iter()
            .map(|p| {
                let person = p.kind.eq_ignore_ascii_case("todo").then(|| todo.next()).flatten();
                (p, person)
            })
            .filter(|(p, _)| !p.title.trim().is_empty())
            .take(MAX_PROPOSALS)
            .enumerate()
            .map(|(n, (p, person))| {
                let kind = match p.kind.to_ascii_lowercase().as_str() {
                    "ask" => CallProposalKind::Ask,
                    "todo" => CallProposalKind::Todo,
                    _ => CallProposalKind::Issue,
                };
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
                    person,
                    at: self.at(p.line),
                    done: seen
                        .done(kind, &p.done)
                        .or_else(|| seen.same_title(kind, &p.title).and_then(|(m, t)| already(kind, m, t))),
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

/// Whether `m` can do a proposal of `kind`: an issue does an issue, an
/// ask raised or answered an ask, and a post in the room that says it's
/// done does either (Arugula #2150).
fn fits(kind: CallProposalKind, m: &CallMade) -> bool {
    match kind {
        CallProposalKind::Issue => matches!(m.kind, CallMadeKind::Issue | CallMadeKind::Post),
        CallProposalKind::Ask => matches!(m.kind, CallMadeKind::Ask | CallMadeKind::Answer | CallMadeKind::Post),
        // Control checks a to-do against its person's own.
        CallProposalKind::Todo => false,
    }
}

/// A proposal of `kind` that `m`, done during the call or `tracked` apart
/// from it, already does: done, with its link, or a post's seq.
fn already(kind: CallProposalKind, m: &CallMade, tracked: bool) -> Option<CallProposalDone> {
    let post = m.kind == CallMadeKind::Post;
    (fits(kind, m) && if post { m.seq.is_some() && !tracked } else { m.item.is_some() }).then(|| CallProposalDone {
        made: true,
        by: String::new(),
        name: m.by.clone(),
        at: m.at,
        item: m.item.clone(),
        url: m.url.clone(),
        already: true,
        tracked,
        seq: if post { m.seq } else { None },
        also: vec![],
    })
}

/// A title as it's compared (Arugula #2127), as control compares one on
/// Make (#2060): its words, lower case, one space apart, without
/// punctuation.
fn title_key(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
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
    /// What done during the call, or tracked apart from it, already does
    /// it: `dN` or `tN`, several when they cover it between them (Arugula
    /// #2248). One alone may come as a string.
    #[serde(deserialize_with = "one_or_many")]
    done: Vec<String>,
}

/// A model's `done` for a proposal: a list, or one as a string, which may
/// list several, "t3, t5" (Arugula #2248).
fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Done {
        One(Option<String>),
        Many(Vec<String>),
    }
    let all = match Done::deserialize(d)? {
        Done::One(one) => one.into_iter().collect(),
        Done::Many(many) => many,
    };
    Ok(all
        .iter()
        .flat_map(|d| d.split([',', ' ']))
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
        .collect())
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

    /// Its summary of `transcript`, with to-dos among what it may propose
    /// when `todos`.
    async fn ask(&self, transcript: &str, todos: bool) -> Result<Said, String> {
        let system = if todos { format!("{SYSTEM}{TODO_RULE}") } else { SYSTEM.to_owned() };
        match self {
            Llm::Api { key, model } => api(key, model, &system, todos, transcript).await,
            Llm::Cli(claude) => cli(claude, &system, transcript).await,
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
async fn api(key: &str, model: &str, system: &str, todos: bool, transcript: &str) -> Result<Said, String> {
    let kinds = if todos { json!(["issue", "ask", "todo"]) } else { json!(["issue", "ask"]) };
    let point = json!({ "type": "object", "properties": {
        "text": { "type": "string" }, "line": { "type": "integer" }, "done": { "type": "string" } },
        "required": ["text"] });
    let schema = json!({ "type": "object", "properties": {
        "decisions": { "type": "array", "items": point },
        "questions": { "type": "array", "items": point },
        "proposals": { "type": "array", "items": { "type": "object", "properties": {
            "kind": { "type": "string", "enum": kinds },
            "title": { "type": "string" }, "body": { "type": "string" },
            "options": { "type": "array", "items": { "type": "string" } },
            "who": { "type": "string" }, "said_by": { "type": "string" }, "line": { "type": "integer" },
            "done": { "type": "array", "items": { "type": "string" } } },
            "required": ["kind", "title"] } } },
        "required": ["decisions", "questions", "proposals"] });
    let body = json!({
        "model": model,
        "max_tokens": 4096,
        "system": system,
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
async fn cli(claude: &PathBuf, system: &str, transcript: &str) -> Result<Said, String> {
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
            system,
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
/// "ask NAME whether …" or "to-do for NAME: …" a proposal. Something done during the call, or
/// tracked apart from it, whose title holds a proposal's title, or a
/// question's words, does it, unless it's a post that hands it off or
/// asks for it; an issue's title that names items' #N is done by each of
/// them. It never marks a decision.
fn fake(prompt: &str) -> Said {
    let (transcript, rest) = prompt.split_once("\n\n").unwrap_or((prompt, ""));
    let made: Vec<(String, String)> = rest
        .lines()
        .filter_map(|l| {
            let (id, rest) = l.strip_prefix('[')?.split_once("] ")?;
            let text = rest.split_once(": ")?.1.to_lowercase();
            // A post that only asks for the work doesn't do it.
            let asks = rest.starts_with("Posted") && (text.starts_with("handing off") || text.starts_with("please"));
            (!asks).then(|| (id.to_owned(), text))
        })
        .collect();
    let done = |what: &str| {
        let what = what.trim().trim_end_matches(['.', '?']).to_lowercase();
        made.iter().find(|(_, title)| !what.is_empty() && title.contains(&what)).map(|(id, _)| id.clone())
    };
    // A proposal that names issues' #N there is done by each (Arugula #2248).
    let named = |what: &str| {
        let ids: Vec<String> = what
            .split(|c: char| c != '#' && !c.is_ascii_digit())
            .filter(|w| w.len() > 1 && w.starts_with('#'))
            .filter(|w| {
                rest.lines().any(|l| l.split_once(": ").is_some_and(|(head, _)| head.ends_with(&format!(" {w}"))))
            })
            .map(str::to_owned)
            .collect();
        (!ids.is_empty()).then_some(ids)
    };
    let mut said = Said::default();
    for row in transcript.lines() {
        let Some((n, rest)) = row.strip_prefix('[').and_then(|r| r.split_once("] ")) else { continue };
        let Some((who, text)) = rest.split_once(": ") else { continue };
        let line = n.parse().ok();
        let lower = text.to_lowercase();
        if lower.contains("we decided") {
            said.decisions.push(SaidPoint { text: text.into(), line, done: None });
        } else if let Some(i) = lower.find("to-do for ") {
            let (name, title) = text[i + "to-do for ".len()..].split_once(": ").unwrap_or(("", ""));
            said.proposals.push(SaidProposal {
                kind: "todo".into(),
                title: title.trim_end_matches('.').into(),
                who: Some(name.into()),
                said_by: Some(who.into()),
                line,
                ..Default::default()
            });
        } else if let Some(i) = lower.find("file an issue to ") {
            let title = text[i + "file an issue to ".len()..].trim_end_matches('.');
            said.proposals.push(SaidProposal {
                kind: "issue".into(),
                title: title.into(),
                body: text.into(),
                said_by: Some(who.into()),
                line,
                done: named(title).unwrap_or_else(|| done(title).into_iter().collect()),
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
                done: done(question).into_iter().collect(),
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
        let prompt = call.prompt(&Seen::default());
        assert!(prompt.starts_with("[0] Ada: So we decided"), "{prompt}");
        let s = call.summary(fake(&prompt), &Seen::default());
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
        let seen = Seen { made: &made, ..Default::default() };
        let prompt = call.prompt(&seen);
        assert!(
            prompt.contains("\n\nDone while the call ran:\n[d0] Issue filed #2058 by Chief: Play a tone"),
            "{prompt}"
        );
        assert!(prompt.contains("[d1] Posted by Chief: Handing off"), "{prompt}");
        let s = call.summary(fake(&prompt), &seen);
        let [tone, tune, notes, ship] = &s.proposals[..] else { panic!("{:?}", s.proposals) };
        let done = tone.done.as_ref().expect("filed during the call");
        assert!(done.made && done.already && done.by.is_empty());
        assert_eq!((done.item.as_deref(), done.url.as_deref()), (Some("#2058"), Some("/issues/iss_58")));
        assert_eq!(done.name, "Chief");
        assert!(tune.done.is_none(), "a post that hands it off doesn't do it: it can still be made");
        assert!(notes.done.is_none(), "nothing did it");
        assert_eq!(ship.done.as_ref().and_then(|d| d.item.as_deref()), Some("#2057"), "an answered ask does an ask");
        assert_eq!(s.questions[0].answered.as_ref().and_then(|m| m.item.as_deref()), Some("#2058"));
        assert!(summary_text(&s).contains("- Issue: play a tone when Chief joins and leaves (filed as #2058)"));
        // A model that names nothing there marks nothing; one that names a post marks it by its seq.
        let said = Said {
            proposals: vec![
                SaidProposal { kind: "issue".into(), title: "a".into(), done: vec!["d9".into()], ..Default::default() },
                SaidProposal { kind: "issue".into(), title: "b".into(), done: vec!["d1".into()], ..Default::default() },
                SaidProposal { kind: "issue".into(), title: "c".into(), done: vec!["0".into()], ..Default::default() },
            ],
            ..Default::default()
        };
        let s = call.summary(said, &seen);
        assert!(s.proposals[0].done.is_none());
        let by_post = s.proposals[1].done.as_ref().expect("the model said the post did it");
        assert_eq!((by_post.seq, by_post.item.as_deref(), by_post.tracked), (Some(40), None, false));
        assert_eq!(s.proposals[2].done.as_ref().and_then(|d| d.item.as_deref()), Some("#2058"));
    }

    /// A call about work that's already on the board (Arugula #2127, the
    /// Bradbury call): a proposal a row's issue holds goes as already
    /// tracked, a question asked on a row links that ask, a decision links
    /// where it's recorded, and one the model left unmarked is marked when
    /// its title is exactly a tracked issue's, never when it's only like
    /// one. What the call made wins over what was tracked.
    #[test]
    fn what_was_tracked_before_the_call_is_marked_tracked() {
        let mut items = vec![
            line("Aaron", "Bradbury, file an issue to add a gantry drill for direct loading.", 1000),
            line("Aaron", "Should gantry drills work on Fulgora too?", 3000),
            line("Aaron", "And file an issue to re-check the gantry tick counts.", 5000),
        ];
        items.extend((0..8).map(|i| line("Chief", "mm", 10_000 + i * 1000)));
        let tracked = vec![
            CallMade {
                kind: CallMadeKind::Issue,
                item: Some("#230".into()),
                url: Some("/issues/iss_230".into()),
                title: "Add a gantry drill for direct loading into trains".into(),
                at: 100,
                ..Default::default()
            },
            CallMade {
                kind: CallMadeKind::Ask,
                item: Some("#231".into()),
                url: Some("/boards/brd_1".into()),
                title: "Should gantry drills work on Fulgora too?".into(),
                at: 200,
                ..Default::default()
            },
            CallMade {
                kind: CallMadeKind::Issue,
                item: Some("#224".into()),
                url: Some("/issues/iss_224".into()),
                title: "Research freight gantries".into(),
                at: 300,
                closed: true,
                ..Default::default()
            },
        ];
        let call = Call::of(&items).unwrap();
        let seen = Seen { tracked: &tracked, ..Default::default() };
        let prompt = call.prompt(&seen);
        assert!(!prompt.contains(MADE_HEADING), "nothing made, no heading: {prompt}");
        assert!(prompt.contains("\n\nTracked already, apart from the call:\n[t0] Open issue #230: Add a gantry drill"));
        assert!(prompt.contains("[t1] Open ask on #231: Should gantry"), "{prompt}");
        assert!(prompt.contains("[t2] Closed issue #224: Research"), "{prompt}");
        let s = call.summary(fake(&prompt), &seen);
        let [drill, ticks] = &s.proposals[..] else { panic!("{:?}", s.proposals) };
        let done = drill.done.as_ref().expect("a row's issue holds it");
        assert!(done.made && done.already && done.tracked);
        assert_eq!((done.item.as_deref(), done.url.as_deref()), (Some("#230"), Some("/issues/iss_230")));
        assert!(ticks.done.is_none(), "nothing tracks it");
        assert_eq!(s.questions[0].answered.as_ref().and_then(|m| m.item.as_deref()), Some("#231"));
        let text = summary_text(&s);
        assert!(text.contains("- Should gantry drills work on Fulgora too? (asked on #231)"), "{text}");
        assert!(text.contains("(already tracked: #230)"), "{text}");
        // The model's own marks, and the exact-title check where it left one out.
        let made = vec![CallMade {
            kind: CallMadeKind::Issue,
            item: Some("#240".into()),
            title: "Research freight gantries".into(),
            at: 12_000,
            ..Default::default()
        }];
        let said = Said {
            decisions: vec![SaidPoint {
                text: "Gantries stay their own mod.".into(),
                line: None,
                done: Some("t2".into()),
            }],
            proposals: vec![
                SaidProposal {
                    kind: "issue".into(),
                    title: "Add a gantry drill for direct loading into trains!".into(),
                    ..Default::default()
                },
                SaidProposal { kind: "issue".into(), title: "Add a gantry drill".into(), ..Default::default() },
                SaidProposal { kind: "issue".into(), title: "research freight gantries".into(), ..Default::default() },
                SaidProposal {
                    kind: "ask".into(),
                    title: "Add a gantry drill for direct loading into trains".into(),
                    ..Default::default()
                },
                SaidProposal { kind: "issue".into(), title: "x".into(), done: vec!["t1".into()], ..Default::default() },
            ],
            ..Default::default()
        };
        let s = call.summary(said, &Seen { made: &made, tracked: &tracked, todos: false });
        assert_eq!(s.decisions[0].answered.as_ref().and_then(|m| m.item.as_deref()), Some("#224"));
        assert!(summary_text(&s).contains("- Gantries stay their own mod. (#224)"));
        let p = &s.proposals;
        assert_eq!(p[0].done.as_ref().map(|d| (d.item.as_deref(), d.tracked)), Some((Some("#230"), true)));
        assert!(p[1].done.is_none(), "only like a tracked title: never fuzzy");
        assert_eq!(p[2].done.as_ref().map(|d| (d.item.as_deref(), d.tracked)), Some((Some("#240"), false)));
        assert!(p[3].done.is_none(), "an issue doesn't do an ask");
        assert!(p[4].done.is_none(), "an ask doesn't do an issue");
    }

    /// The Freight gantries call (Arugula #2150, Feedback #127): while it
    /// ran, the board's lead posted in the room that it had done four of
    /// the eight things the summary went on to propose, and the chief of
    /// staff's hand-offs asked for them. The model reads each post with its
    /// session, as much of it as says what was done; a proposal one of the
    /// lead's reports did goes as done in this room, by its seq, with no
    /// item, and nothing marks one by a post's title.
    #[test]
    fn what_other_agents_did_in_the_room_during_the_call_is_marked_done() {
        let mut items = vec![
            line("Aaron", "Chief, file an issue to research the snouz catalog for gantry parts.", 1000),
            line("Aaron", "And file an issue to research loaders other mods kitbashed.", 3000),
            line("Aaron", "Then file an issue to research the loader-to-bay joint.", 5000),
            line("Aaron", "And file an issue to add gameplay polish for elevated stations.", 7000),
            line("Aaron", "Then file an issue to research connected visuals.", 8000),
        ];
        items.extend((0..8).map(|i| line("Chief of staff", "mm", 10_000 + i * 1000)));
        let post = |seq: i64, agent: &str, title: &str, at: u64| CallMade {
            kind: CallMadeKind::Post,
            seq: Some(seq),
            title: title.into(),
            by: "alecraso".into(),
            agent: Some(agent.into()),
            at,
            ..Default::default()
        };
        let chief = "Chief of staff · chr_9131";
        let lead = "Lead · Freight gantries";
        let long = format!(
            "The #29 kitbash shortlist is up, on the #29 row. {} Research the snouz catalog for gantry parts: done.",
            "Support: a 4×4 truss portal from Omega Drill's lattice towers (MIT), tinted red-brown. ".repeat(4)
        );
        let made = vec![
            post(
                49,
                chief,
                "Please put an agent on a research pass: research the snouz catalog for gantry parts.",
                2000,
            ),
            post(64, lead, &long, 4000),
            post(68, chief, "Please have #29's agent research the loader-to-bay joint.", 6000),
            post(73, lead, "Research loaders other mods kitbashed: the shortlist Doc has them now.", 8000),
            post(82, lead, "Research the loader-to-bay joint: the section is in the shortlist Doc.", 9000),
            post(83, chief, "Please add to the joint research: research connected visuals, sprite or engine.", 9500),
        ];
        let call = Call::of(&items).unwrap();
        let seen = Seen { made: &made, ..Default::default() };
        let prompt = call.prompt(&seen);
        assert!(prompt.contains("[d0] Posted by alecraso's agent (Chief of staff · chr_9131): Please"), "{prompt}");
        assert!(prompt.contains("[d1] Posted by alecraso's agent (Lead · Freight gantries): The #29"), "{prompt}");
        assert!(prompt.contains("for gantry parts: done."), "a report's end is read: {prompt}");
        let s = call.summary(fake(&prompt), &seen);
        let [snouz, kitbashed, joint, polish, visuals] = &s.proposals[..] else { panic!("{:?}", s.proposals) };
        for (p, seq) in [(snouz, 64), (kitbashed, 73), (joint, 82)] {
            let done = p.done.as_ref().unwrap_or_else(|| panic!("the lead's post {seq} did {}", p.title));
            assert!(done.made && done.already && !done.tracked && done.by.is_empty(), "{done:?}");
            assert_eq!((done.seq, done.item.as_deref(), done.url.as_deref()), (Some(seq), None, None));
        }
        assert!(polish.done.is_none(), "nothing did it: it's still to make");
        assert!(visuals.done.is_none(), "a post that only asks for the work doesn't do it");
        assert!(SYSTEM.contains("A post that only asks for the work, or hands it off, doesn't."), "the model's told");
        let text = summary_text(&s);
        assert!(text.contains("- Issue: research the loader-to-bay joint (done in this room)"), "{text}");
        // A post's title is never the exact-title check's: only an issue's or an ask's.
        let said = Said {
            proposals: vec![SaidProposal { kind: "issue".into(), title: made[4].title.clone(), ..Default::default() }],
            ..Default::default()
        };
        assert!(call.summary(said, &seen).proposals[0].done.is_none());
        // A post tracked apart from the call (control sends none) marks nothing.
        let said = Said {
            proposals: vec![SaidProposal {
                kind: "issue".into(),
                title: "x".into(),
                done: vec!["t0".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(call.summary(said, &Seen { tracked: &made, ..Default::default() }).proposals[0].done.is_none());
    }

    /// The staff room's call of Dec 12 (Arugula #2248, its summary at seq
    /// 1107): the Chief read out the Feedback board's six to build, and
    /// Aaron said build them. Four were each one tracked issue, and the
    /// summary marked them; the fifth, "Overview: stop hammering control",
    /// is three (#2099, #2108, #2110), and it went out as new work. Replayed
    /// with the model's marks: the fifth is done by all three, the other
    /// four and the post's stay as they were, and nothing marks it by a
    /// title it's only like.
    #[test]
    fn work_several_tracked_issues_cover_is_marked_with_each() {
        let mut items = vec![
            line("alecraso", "Chief, what's the latest this morning?", 1000),
            line(
                "Chief of staff",
                "The Feedback board recommends building these. A new chief of staff gets every permission it needs \
                 from the start. Chat is on from the start in personal projects. Machine settings move into the main \
                 Settings page. You can drag to resize the chat thread pane. Three fixes so the Overview stops \
                 hammering control: board reads, re-reading boards one by one, and reading the inbox twice.",
                3000,
            ),
            line("alecraso", "Yeah, I agree with all of those. Definitely let's fix and ship that batch.", 5000),
            line("Chief of staff", "Done. The three fixes for control's slow spikes go first.", 7000),
            line("alecraso", "I want the main agent to give his feedback on how Arugula has been going.", 9000),
        ];
        items.extend((0..8).map(|i| line("Chief of staff", "One sec.", 20_000 + i * 1000)));
        let issue = |n: u32, title: &str| CallMade {
            kind: CallMadeKind::Issue,
            item: Some(format!("#{n}")),
            url: Some(format!("/issues/iss_{n}")),
            title: title.into(),
            at: 100,
            ..Default::default()
        };
        let tracked = vec![
            issue(2189, "A new chief of staff gets every grant it needs from the start, and users can turn them off"),
            issue(2191, "Chat is on from the start in personal projects"),
            issue(2186, "Move machine settings into the main Settings page"),
            issue(2172, "Let the chat thread pane be resized by dragging"),
            issue(2099, "Control's p95 spikes over 2 s for a few minutes right after each server deploy"),
            issue(
                2108,
                "The Overview re-reads board by board on a burst of board pushes, and twice on a stream resync",
            ),
            issue(2110, "The Overview reads the project inbox twice for each inbox event"),
        ];
        let made = vec![CallMade {
            kind: CallMadeKind::Post,
            seq: Some(1102),
            title: "Here's my honest take from running this: what works, what hurts most, what I'd do next.".into(),
            by: "alecraso".into(),
            agent: Some("Chief of staff · prj_3e5d".into()),
            at: 9500,
            ..Default::default()
        }];
        let call = Call::of(&items).unwrap();
        let seen = Seen { made: &made, tracked: &tracked, todos: false };
        let prompt = call.prompt(&seen);
        assert!(!call.transcript().contains('#'), "the call named no numbers: the three are only tracked");
        assert!(tracked.iter().all(|m| !m.named), "board rows, not named on the call");
        assert!(prompt.contains("[t5] Open issue #2108: The Overview re-reads"), "{prompt}");
        assert!(SYSTEM.contains(r#""done": ["t3", "t5", "t7"]"#), "the model's told it may name several");
        // The model's answer, as Haiku gives it now: `done` a list.
        let said = said_of(
            &json!({
                "decisions": [{ "text": "Build the six recommended Feedback items and park the other five.", "line": 2 }],
                "questions": [],
                "proposals": [
                    { "kind": "issue", "title": "Chief of staff: every grant it needs is on from the start, and users can turn them off", "done": ["t0"] },
                    { "kind": "issue", "title": "Chat is on from the start in personal projects", "done": ["t1"] },
                    { "kind": "issue", "title": "Move machine settings into the main Settings page", "done": ["t2"] },
                    { "kind": "issue", "title": "Let the chat thread pane be resized by dragging", "done": ["t3"] },
                    { "kind": "issue", "title": "Overview: stop hammering control with board reads, per-board re-reads and double inbox reads", "done": ["t4", "t5", "t6"] },
                    { "kind": "issue", "title": "Ask the main chief of staff for its own feedback on how Arugula has been going", "done": ["d0"] },
                ],
            })
            .to_string(),
        )
        .unwrap();
        let s = call.summary(said, &seen);
        let [grants, chat, settings, pane, overview, feedback] = &s.proposals[..] else { panic!("{:?}", s.proposals) };
        for (p, n) in [(grants, "#2189"), (chat, "#2191"), (settings, "#2186"), (pane, "#2172")] {
            let d = p.done.as_ref().unwrap_or_else(|| panic!("{} is tracked", p.title));
            assert_eq!((d.item.as_deref(), d.tracked, d.also.len()), (Some(n), true, 0), "{}", p.title);
        }
        let d = overview.done.as_ref().expect("three tracked issues cover it between them");
        assert!(d.made && d.already && d.tracked && d.by.is_empty() && !d.by_post());
        assert_eq!((d.item.as_deref(), d.url.as_deref()), (Some("#2099"), Some("/issues/iss_2099")));
        assert_eq!(
            d.also,
            [
                CallItemLink { item: "#2108".into(), url: Some("/issues/iss_2108".into()) },
                CallItemLink { item: "#2110".into(), url: Some("/issues/iss_2110".into()) },
            ]
        );
        assert_eq!(feedback.done.as_ref().and_then(|d| d.seq), Some(1102), "the post's mark is as it was");
        let text = summary_text(&s);
        assert!(
            text.contains("- Issue: Chat is on from the start in personal projects (already tracked: #2191)"),
            "{text}"
        );
        assert!(
            text.contains(
                "- Issue: Overview: stop hammering control with board reads, per-board re-reads and double inbox reads \
                 (already tracked: #2099, #2108, #2110)"
            ),
            "{text}"
        );
        // Unmarked, it stays new work: no title of the three is its own, and nothing's fuzzy.
        let said = Said {
            proposals: vec![SaidProposal { kind: "issue".into(), title: overview.title.clone(), ..Default::default() }],
            ..Default::default()
        };
        assert!(call.summary(said, &seen).proposals[0].done.is_none());
        // One string listing several, or the items' #N, does the same; one
        // that names nothing there, twice the same, or a post among items,
        // drops out; an issue never does an ask.
        let one = |kind: &str, done: Value| -> Option<CallProposalDone> {
            let said = said_of(&json!({ "proposals": [{ "kind": kind, "title": "x", "done": done }] }).to_string());
            call.summary(said.unwrap(), &seen).proposals[0].done.clone()
        };
        let items = |d: Option<CallProposalDone>| d.and_then(|d| d.items());
        assert_eq!(items(one("issue", json!("t4, t5 t6"))).as_deref(), Some("#2099, #2108, #2110"));
        assert_eq!(items(one("issue", json!(["#2108", "#2110"]))).as_deref(), Some("#2108, #2110"));
        assert_eq!(items(one("issue", json!(["t9", "t5", "t5", "d0", "#9999"]))).as_deref(), Some("#2108"));
        assert!(one("ask", json!(["t4", "t5"])).is_none(), "an issue doesn't do an ask");
        // An issue the call named, though no row holds it, reads as one.
        let named = vec![CallMade { named: true, ..issue(2108, "The Overview re-reads board by board") }];
        let prompt = call.prompt(&Seen { tracked: &named, ..Default::default() });
        assert!(prompt.contains("[t0] Open issue the call named #2108: The Overview"), "{prompt}");
    }

    /// The fake model marks a proposal that names items' #N with each, so
    /// a summary end to end carries all of them (Arugula #2248).
    #[test]
    fn a_proposal_naming_several_items_is_done_by_each() {
        let mut items = vec![line("Aaron", "Chief, file an issue to stop hammering control (#2108 and #2110).", 1000)];
        items.extend((0..9).map(|i| line("Chief", "mm", 3000 + i * 1000)));
        let tracked: Vec<CallMade> = [2108, 2110]
            .map(|n| CallMade {
                kind: CallMadeKind::Issue,
                item: Some(format!("#{n}")),
                title: format!("Overview fix {n}"),
                named: true,
                ..Default::default()
            })
            .into();
        let call = Call::of(&items).unwrap();
        let seen = Seen { tracked: &tracked, ..Default::default() };
        let s = call.summary(fake(&call.prompt(&seen)), &seen);
        assert!(summary_text(&s).contains("(already tracked: #2108, #2110)"), "{}", summary_text(&s));
    }

    /// Something only one person on the call can do (Arugula #2133): with
    /// control taking to-dos, a to-do for the account that spoke by that
    /// name; for a name nobody on the call spoke by, or a control that
    /// takes none, an open question for them.
    #[test]
    fn a_to_do_goes_to_the_person_who_spoke_by_that_name() {
        let mut items = vec![
            line("Aaron", "Chief, a to-do for Aaron: share the design docs.", 1000),
            line("Aaron", "And a to-do for Jake: sign the vendor form.", 3000),
            line("Aaron", "Then file an issue to read the design docs.", 5000),
        ];
        items.extend((0..8).map(|i| line("Chief", "mm", 10_000 + i * 1000)));
        let call = Call::of(&items).unwrap();
        let seen = Seen { todos: true, ..Default::default() };
        let s = call.summary(fake(&call.prompt(&seen)), &seen);
        let [docs, read] = &s.proposals[..] else { panic!("{:?}", s.proposals) };
        assert_eq!((docs.kind, docs.title.as_str()), (CallProposalKind::Todo, "share the design docs"));
        assert_eq!((docs.who.as_deref(), docs.person.as_deref()), (Some("Aaron"), Some("aaron")));
        assert_eq!((read.id.as_str(), read.kind, read.person.as_deref()), ("p2", CallProposalKind::Issue, None));
        assert_eq!(s.questions[0].text, "sign the vendor form (for Jake)", "Jake wasn't on the call");
        assert!(summary_text(&s).contains("- To-do for Aaron: share the design docs"));
        // An older control: no to-dos, the same as questions.
        let s = call.summary(fake(&call.prompt(&Seen::default())), &Seen::default());
        assert!(s.proposals.iter().all(|p| p.kind != CallProposalKind::Todo), "{:?}", s.proposals);
        assert_eq!(s.questions[0].text, "share the design docs (for Aaron)");
        // A name two accounts spoke by is nobody's.
        let mut two = items.clone();
        if let TranscriptItem::Line(l) = &mut two[3] {
            l.name = "Aaron".into();
            l.speaker.kind = "account".into();
        }
        let s = Call::of(&two).unwrap().summary(fake(&call.prompt(&seen)), &seen);
        assert!(s.proposals.iter().all(|p| p.kind != CallProposalKind::Todo), "{:?}", s.proposals);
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
        let s = call.summary(said, &Seen::default());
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
        let p = Call::of(&items).unwrap().prompt(&Seen::default());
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
