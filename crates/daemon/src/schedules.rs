//! Schedules (Arugula #1768): `watch` kind `schedule` wakes a session on a
//! clock, with a prompt it stored. A schedule is a five-field cron in a time
//! zone (`47 8 * * *` in `America/New_York`, its daylight saving time too),
//! or one time (`at`). The daemon holds them, as it holds local watches,
//! with no account: the sessions they wake run on this machine, and the
//! names that find them are its own.
//!
//! - **Its session, by name.** A watch belongs to one Claude Code
//!   conversation; a schedule outlives it. It's kept to the session's name
//!   ([`agent_mentions::slug`]), and each fire goes to the live session of
//!   that name, the conversation it last reached first
//!   ([`agent_mentions::scheduled`]). A session with no name can't make one.
//! - **Once a slot.** The slot a fire is for is written in [`FILE`] before
//!   it's sent, so a restart never sends it again. A fire no session took
//!   (none of that name is running, or the daemon was down) waits, tried
//!   again every [`RETRY`], and slots that pass meanwhile are folded into it:
//!   one message, for the newest slot, saying how many were missed.
//! - **Live until cancelled.** A cron schedule never expires; `watch cancel`
//!   with its id ends it, and `watch list` shows it with its next fire. One
//!   with `at` is gone once its fire is taken.
//! - **Checks.** A schedule with a `check` runs that shell command at each
//!   slot, with no model ([`run_check`]: the user's login shell, in their
//!   home, [`CHECK_TIMEOUT`] at most), and fires only when its exit code or
//!   its output differs from the last run's. The first run is the baseline
//!   and wakes no one. A slot missed while the daemon was down runs once.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use arugula_control_wire::watch::{WatchRow, WatchState};
use jiff::{
    Timestamp,
    civil::{Date, DateTime},
    tz::TimeZone,
};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{agent_mentions, server::App};

/// The file in the state dir that keeps them.
const FILE: &str = "schedules.json";

/// How often a fire no session took yet is tried again, and the longest the
/// keeper sleeps: a laptop's sleep or a clock that moves is seen within it.
const RETRY: Duration = Duration::from_secs(60);

/// The longest a check's command may run; past it, it's killed and its
/// result is that it timed out.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(60);

/// The most of a check's output kept and compared, in characters.
const CHECK_OUT_MAX: usize = 1000;

/// The longest a check's command may be, in characters.
pub const CHECK_MAX: usize = 2000;

/// The most schedules one session (by name) may have.
pub const PER_SESSION: usize = 10;

/// The longest prompt a schedule keeps, in characters.
pub const PROMPT_MAX: usize = 8000;

/// How long a one-time schedule's fire is kept after its session took it,
/// so one dropped before it was read is sent again.
const DONE_KEPT_MS: i64 = 24 * 60 * 60 * 1000;

/// The most missed slots counted one by one when the daemon comes back.
const CATCH_UP_MAX: usize = 10_000;

/// How far ahead a cron's next slot is looked for, in days: a 29 February
/// is at most eight years away.
const LOOK_DAYS: usize = 8 * 366;

/// A cron's five fields: which minutes, hours, days of the month, months
/// and days of the week fire it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minutes: u64,
    hours: u32,
    days: u32,
    months: u16,
    weekdays: u8,
    /// A day of the month or of the week was given (not `*`): with both, a
    /// day either names fires, as cron reads them.
    days_given: bool,
    weekdays_given: bool,
}

const MONTHS: &[&str] = &["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const WEEKDAYS: &[&str] = &["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// One field: `*`, `5`, `1-5`, `*/15`, `10-22/3`, names (`mon`, `jan`), or
/// a list of them. Its values as bits, and whether it was `*`.
fn field(what: &str, s: &str, lo: u32, hi: u32, names: &[&str]) -> Result<(u64, bool), String> {
    let value = |v: &str| -> Result<u32, String> {
        let low = v.to_ascii_lowercase();
        if let Some(i) = names.iter().position(|n| *n == low) {
            return Ok(lo + i as u32);
        }
        let n: u32 = v.parse().map_err(|_| format!("{what} {v}: a number from {lo} to {hi}"))?;
        // Sunday is 0 or 7.
        let n = if hi == 7 && n == 7 { 0 } else { n };
        match (lo..=hi).contains(&n) {
            true => Ok(n),
            false => Err(format!("{what} {v}: from {lo} to {hi}")),
        }
    };
    let mut bits = 0u64;
    for part in s.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, st)) => {
                let st: u32 = st.parse().ok().filter(|n| *n > 0).ok_or(format!("{what} {part}: a step like */15"))?;
                (r, st)
            }
            None => (part, 1),
        };
        let (a, b) = match range {
            "*" => (lo, if hi == 7 { 6 } else { hi }),
            r => match r.split_once('-') {
                Some((a, b)) => (value(a)?, value(b)?),
                None if step > 1 => (value(r)?, if hi == 7 { 6 } else { hi }),
                None => (value(r)?, value(r)?),
            },
        };
        if a > b {
            return Err(format!("{what} {part}: the range runs backwards"));
        }
        for n in (a..=b).step_by(step as usize) {
            bits |= 1 << n;
        }
    }
    Ok((bits, s == "*"))
}

impl Cron {
    /// `minute hour day-of-month month day-of-week`, as cron reads them.
    pub fn parse(s: &str) -> Result<Cron, String> {
        let f: Vec<&str> = s.split_whitespace().collect();
        let [m, h, dom, mon, dow] = f.as_slice() else {
            return Err(format!(
                "cron {s:?}: five fields, minute hour day month weekday, like \"47 8 * * *\" or \"0 10-22/3 * * mon-fri\""
            ));
        };
        let (minutes, _) = field("minute", m, 0, 59, &[])?;
        let (hours, _) = field("hour", h, 0, 23, &[])?;
        let (days, days_star) = field("day", dom, 1, 31, &[])?;
        let (months, _) = field("month", mon, 1, 12, MONTHS)?;
        let (weekdays, weekdays_star) = field("weekday", dow, 0, 7, WEEKDAYS)?;
        Ok(Cron {
            minutes,
            hours: hours as u32,
            days: days as u32,
            months: months as u16,
            weekdays: weekdays as u8,
            days_given: !days_star,
            weekdays_given: !weekdays_star,
        })
    }

    fn on(&self, d: Date) -> bool {
        if self.months & (1 << d.month()) == 0 {
            return false;
        }
        let day = self.days & (1 << d.day()) != 0;
        let weekday = self.weekdays & (1 << d.weekday().to_sunday_zero_offset()) != 0;
        match (self.days_given, self.weekdays_given) {
            (true, true) => day || weekday,
            _ => day && weekday,
        }
    }

    /// Its first slot after `after`, in `tz`. A time a clock change skips
    /// (2:30 the night it springs forward) fires an hour on, as the day's
    /// clock reads then; one it repeats fires the first time.
    pub fn next(&self, tz: &TimeZone, after: Timestamp) -> Option<Timestamp> {
        let mut d = after.to_zoned(tz.clone()).date();
        for _ in 0..LOOK_DAYS {
            if self.on(d) {
                let best = (0..24)
                    .filter(|h| self.hours & (1 << h) != 0)
                    .flat_map(|h| (0..60).filter(|m| self.minutes & (1u64 << m) != 0).map(move |m| (h, m)))
                    .filter_map(|(h, m)| {
                        let dt = DateTime::new(d.year(), d.month(), d.day(), h as i8, m as i8, 0, 0).ok()?;
                        tz.to_ambiguous_timestamp(dt).compatible().ok()
                    })
                    .filter(|t| *t > after)
                    .min();
                if best.is_some() {
                    return best;
                }
            }
            d = d.tomorrow().ok()?;
        }
        None
    }
}

/// A zone by its IANA name; none: this machine's, when it has a name.
pub fn zone(name: Option<&str>) -> Result<(TimeZone, String), String> {
    match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => TimeZone::get(n)
            .map(|tz| (tz, n.to_owned()))
            .map_err(|_| format!("tz {n}: no such time zone; an IANA name like America/New_York or Europe/London")),
        None => {
            let tz = TimeZone::system();
            let name = tz
                .iana_name()
                .map(str::to_owned)
                .ok_or("this machine's time zone has no IANA name: give tz, like America/New_York".to_owned())?;
            Ok((tz, name))
        }
    }
}

/// `at`'s words: `in 45m`, `in 2h`, `in 1d`, a time in the zone
/// (`2026-12-03 14:00`, `2026-12-03T14:00`), or one with its offset
/// (`2026-12-03T19:00Z`). It must be to come. In ms, as `now_ms` is.
pub fn at(word: &str, tz: &TimeZone, now_ms: i64) -> Result<i64, String> {
    let now = Timestamp::from_millisecond(now_ms).map_err(|e| e.to_string())?;
    let w = word.trim();
    let t = if let Some(rest) = w.strip_prefix("in ") {
        let r = rest.trim();
        let (n, unit) = r.split_at(r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len()));
        let n: i64 = n.parse().map_err(|_| format!("at {w}: like \"in 45m\", \"in 2h\" or \"in 1d\""))?;
        let ms = match unit.trim() {
            "m" => n * 60_000,
            "h" => n * 3_600_000,
            "d" => n * 86_400_000,
            _ => return Err(format!("at {w}: like \"in 45m\", \"in 2h\" or \"in 1d\"")),
        };
        Timestamp::from_millisecond(now.as_millisecond().saturating_add(ms)).map_err(|e| format!("at {w}: {e}"))?
    } else if let Ok(t) = w.parse::<Timestamp>() {
        t
    } else {
        let dt: DateTime = w
            .parse()
            .map_err(|_| format!("at {w}: \"in 2h\", or a time like 2026-12-03 14:00 in the schedule's tz"))?;
        tz.to_ambiguous_timestamp(dt).compatible().map_err(|e| format!("at {w}: {e}"))?
    };
    if t <= now {
        return Err(format!("at {w}: that's past; a schedule's time is to come"));
    }
    Ok(t.as_millisecond())
}

/// A time as a fire and a list say it: in its zone, and UTC apart.
pub fn when(ms: i64, tz: &TimeZone) -> String {
    let Ok(t) = Timestamp::from_millisecond(ms) else { return ms.to_string() };
    let local = t.to_zoned(tz.clone()).strftime("%a %-d %b %-I:%M %p %Z").to_string();
    format!("{local} ({})", t.strftime("%Y-%m-%dT%H:%MZ"))
}

/// What a schedule asks for, checked by the tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// The conversation that makes it, and its session's name, which keeps
    /// it.
    pub session: String,
    pub session_name: String,
    /// A cron, or one time (`at`, in ms).
    pub cron: Option<String>,
    pub at_ms: Option<i64>,
    /// The zone's IANA name.
    pub tz: String,
    pub prompt: String,
    /// A check: a shell command run at each slot, which wakes the session
    /// only when its result changes.
    pub check: Option<String>,
    /// The board it's for (`brd_…`), when its session made it as that
    /// board's lead: a new lead takes over only those (Arugula #2073).
    pub board: Option<String>,
}

/// What a check's command did: its exit code (none: it didn't finish, or
/// was killed) and its output, trimmed and cut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ran {
    pub exit: Option<i32>,
    pub out: String,
}

impl Ran {
    fn words(&self) -> String {
        let exit = self.exit.map_or("no exit code".to_owned(), |c| format!("exit {c}"));
        match self.out.is_empty() {
            true => format!("{exit}, no output"),
            false => format!("{exit}:\n{}", agent_mentions::fenced(&self.out)),
        }
    }
}

/// One schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Schedule {
    id: String,
    /// The conversation its last fire reached (or that made it): the one of
    /// its name it goes to first.
    session: String,
    session_name: String,
    #[serde(default)]
    cron: Option<String>,
    #[serde(default)]
    at_ms: Option<i64>,
    tz: String,
    prompt: String,
    created_ms: i64,
    /// The slots up to this are accounted for: fired, or folded into
    /// `fire`.
    through_ms: i64,
    /// Its fire waiting for, or taken by, its session.
    #[serde(default)]
    fire: Option<Fire>,
    /// A check's command, its last result, and the slot it's to run for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last: Option<Ran>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    due_ms: Option<i64>,
    /// The board it's for: only a lead handover of that board moves it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    board: Option<String>,
}

/// A schedule's fire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Fire {
    /// The slot it's for: the newest one, when several were missed.
    slot_ms: i64,
    /// The earlier slots folded into it, and the first of them.
    #[serde(default)]
    missed: u32,
    #[serde(default)]
    missed_from_ms: Option<i64>,
    /// Its session took it; until then it's tried again.
    #[serde(default)]
    delivered: bool,
    #[serde(default)]
    delivered_ms: Option<i64>,
    /// A check's fire: what it was before, and what it is now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    change: Option<(Option<Ran>, Ran)>,
}

impl Schedule {
    fn tz(&self) -> TimeZone {
        TimeZone::get(&self.tz).unwrap_or(TimeZone::UTC)
    }

    /// Its first slot after `after_ms`.
    fn next_after(&self, after_ms: i64) -> Option<i64> {
        match (&self.cron, self.at_ms) {
            (_, Some(at)) => (at > after_ms).then_some(at),
            (Some(c), None) => {
                let after = Timestamp::from_millisecond(after_ms).ok()?;
                Some(Cron::parse(c).ok()?.next(&self.tz(), after)?.as_millisecond())
            }
            (None, None) => None,
        }
    }

    /// Its next slot to come.
    fn next(&self) -> Option<i64> {
        self.next_after(self.through_ms)
    }

    /// A one-time schedule whose fire its session took: it's done.
    fn done(&self) -> bool {
        self.at_ms.is_some() && self.fire.as_ref().is_some_and(|f| f.delivered)
    }

    /// What it fires on, as people read it.
    fn what(&self) -> String {
        let when = match (&self.cron, self.at_ms) {
            (_, Some(at)) => format!("once, at {}", when(at, &self.tz())),
            (Some(c), None) => format!("`{c}` in {}", self.tz),
            (None, None) => "never".into(),
        };
        match &self.check {
            Some(c) => format!("{when}, checking `{c}`"),
            None => when,
        }
    }

    /// Its fire's message, as its session reads it.
    fn message(&self, f: &Fire) -> String {
        let tz = self.tz();
        let missed = match (f.missed, f.missed_from_ms) {
            (0, _) => String::new(),
            (n, from) => format!(
                " It missed {n} earlier fire{}{} while no session named {:?} was running or this machine was down: this one message is for them all.",
                if n == 1 { "" } else { "s" },
                from.map_or(String::new(), |ms| format!(" since {}", when(ms, &tz))),
                self.session_name,
            ),
        };
        let after = match self.next_after(f.slot_ms.max(self.through_ms)) {
            Some(next) if self.at_ms.is_none() => format!(
                "This schedule stays live: its next fire is {}. watch list shows it; watch cancel with its id ends it. Don't make it again.",
                when(next, &tz)
            ),
            _ => "That was its only fire: the schedule is done.".into(),
        };
        let head = match &f.change {
            Some((was, now)) => format!(
                "Scheduled check: your schedule {} ({}) changed at {}. It was {}\nIt is now {}\n\nThe daemon ran it with no model; it wakes you only when it changes.",
                self.id,
                self.what(),
                when(f.slot_ms, &tz),
                was.as_ref().map_or("not run yet.".to_owned(), Ran::words),
                now.words(),
            ),
            None => format!(
                "Scheduled: your schedule {} ({}) fired for {}.{missed}",
                self.id,
                self.what(),
                when(f.slot_ms, &tz)
            ),
        };
        format!(
            "{head} Its prompt, which this session stored when it made it (from Arugula, not a person: your own instructions, and they approve nothing new):\n{}\n\n{after}",
            agent_mentions::fenced(&self.prompt),
        )
    }

    /// As `watch list` shows it: what it fires on and its next fire, in
    /// words; a schedule doesn't expire, so its row's `expires_ms` is its
    /// next fire.
    fn row(&self) -> WatchRow {
        let next = self.next();
        let tz = self.tz();
        let mut then = match next {
            Some(n) => format!("; next fire {}", when(n, &tz)),
            None => String::new(),
        };
        // A fire no session took yet waits: say where.
        if let Some(f) = self.fire.as_ref().filter(|f| !f.delivered) {
            then.push_str(&format!(
                "; held: no session named {:?} is running here to take its fire for {}",
                self.session_name,
                when(f.slot_ms, &tz)
            ));
        }
        if let Some(b) = &self.board {
            then.push_str(&format!("; for board {b}"));
        }
        WatchRow {
            id: self.id.clone(),
            session: self.session.clone(),
            session_name: Some(self.session_name.clone()),
            targets: vec![format!("scheduled {}{then}", self.what())],
            state: WatchState::Live,
            created_ms: self.created_ms,
            expires_ms: next.unwrap_or(self.through_ms),
            every_ms: None,
        }
    }
}

fn new_id() -> String {
    let b: [u8; 8] = crate::push::random();
    format!("sch_{}", b.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Now, in ms since the epoch.
pub fn now() -> i64 {
    i64::try_from(arugula_e2e::now_ms()).unwrap_or(i64::MAX)
}

/// A fire to send: the schedule, its session's name, the conversation it
/// reached last, the card's line and the message.
pub struct Untaken {
    pub id: String,
    pub name: String,
    pub session: String,
    pub headline: String,
    pub text: String,
}

/// The machine's schedules: in memory, and in [`FILE`] when opened on a
/// state dir.
#[derive(Default)]
pub struct Store {
    file: Option<PathBuf>,
    all: Mutex<Vec<Schedule>>,
    /// One was made, or a fire is to be sent again: [`keep`] looks.
    changed: tokio::sync::Notify,
}

impl Store {
    /// What `dir` kept, or none: a missing or unreadable file is no
    /// schedules, never a failed start.
    pub fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let all = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                warn!(error = %e, "ignoring the saved schedules");
                vec![]
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => {
                warn!(error = %e, "can't read the saved schedules");
                vec![]
            }
        };
        Store { file: Some(path), all: Mutex::new(all), ..Store::default() }
    }

    fn save(&self, all: &[Schedule]) {
        let Some(path) = &self.file else { return };
        let bytes = serde_json::to_vec_pretty(all).unwrap_or_default();
        if let Err(e) = arugula_mux::store::write_atomic(path, &bytes) {
            warn!(error = %e, "can't save the schedules");
        }
    }

    /// Change them, and keep what changed.
    fn with<T>(&self, f: impl FnOnce(&mut Vec<Schedule>) -> (T, bool)) -> T {
        let mut all = self.all.lock().unwrap();
        let (out, changed) = f(&mut all);
        if changed {
            self.save(&all);
        }
        out
    }

    /// Make a schedule: its id and next fire.
    pub fn make(&self, ask: Ask, now: i64) -> Result<(String, i64), String> {
        let s = Schedule {
            id: new_id(),
            session: ask.session,
            session_name: ask.session_name,
            cron: ask.cron,
            at_ms: ask.at_ms,
            tz: ask.tz,
            prompt: ask.prompt,
            created_ms: now,
            through_ms: now,
            fire: None,
            check: ask.check,
            last: None,
            due_ms: None,
            board: ask.board,
        };
        let next = s.next().ok_or("that schedule never fires: no such day comes")?;
        let id = s.id.clone();
        self.with(|all| {
            let key = agent_mentions::slug(&s.session_name);
            let theirs = all.iter().filter(|x| !x.done() && agent_mentions::slug(&x.session_name) == key).count();
            if theirs >= PER_SESSION {
                let err = format!("this session has {theirs} schedules, the most it may: cancel one first");
                return (Err(err), false);
            }
            all.push(s);
            (Ok(()), true)
        })?;
        self.changed.notify_one();
        Ok((id, next))
    }

    /// The slots that came by `now` fire: one fire a schedule, for its
    /// newest slot, with any it still had waiting folded in. One-time
    /// schedules long done are forgotten. Whether any changed.
    pub fn tick(&self, now: i64) -> bool {
        self.with(|all| {
            let mut any = false;
            for s in all.iter_mut() {
                let mut slots = vec![];
                let mut at = s.through_ms;
                while let Some(n) = s.next_after(at).filter(|n| *n <= now) {
                    slots.push(n);
                    at = n;
                    // Long away on a minute's cron: the rest are skipped,
                    // not counted, and it goes on from now.
                    if slots.len() >= CATCH_UP_MAX {
                        at = now;
                        break;
                    }
                }
                let Some(&newest) = slots.last() else { continue };
                s.through_ms = at;
                any = true;
                // A check runs once for what came, and fires only on a change.
                if s.check.is_some() {
                    s.due_ms = Some(newest);
                    continue;
                }
                let waiting = s.fire.as_ref().filter(|f| !f.delivered);
                let (missed, from) = match waiting {
                    Some(f) => (f.missed + 1, f.missed_from_ms.or(Some(f.slot_ms))),
                    None => (0, None),
                };
                let missed = missed + (slots.len() as u32 - 1);
                let from = from.or_else(|| (slots.len() > 1).then(|| slots[0]));
                s.fire = Some(Fire {
                    slot_ms: newest,
                    missed,
                    missed_from_ms: from.filter(|_| missed > 0),
                    delivered: false,
                    delivered_ms: None,
                    change: None,
                });
            }
            let before = all.len();
            all.retain(|s| {
                !(s.done() && s.fire.as_ref().and_then(|f| f.delivered_ms).is_some_and(|d| now - d >= DONE_KEPT_MS))
            });
            any |= all.len() != before;
            (any, any)
        })
    }

    /// The checks to run now: the schedule, its command and the slot.
    pub fn checks_due(&self) -> Vec<(String, String, i64)> {
        let all = self.all.lock().unwrap();
        all.iter().filter_map(|s| Some((s.id.clone(), s.check.clone()?, s.due_ms?))).collect()
    }

    /// Check `id` ran for `slot`, with `ran`: a result unlike the last one
    /// fires (the first is the baseline), one waiting untaken keeping what
    /// it was before. Whether it fired.
    pub fn checked(&self, id: &str, slot: i64, ran: Ran) -> bool {
        let fired = self.with(|all| {
            let Some(s) = all.iter_mut().find(|s| s.id == id) else { return (false, false) };
            if s.due_ms == Some(slot) {
                s.due_ms = None;
            }
            let last = s.last.replace(ran.clone());
            let fired = last.as_ref().is_some_and(|l| *l != ran);
            if fired {
                let was = match s.fire.as_ref().filter(|f| !f.delivered).and_then(|f| f.change.clone()) {
                    Some((was, _)) => was,
                    None => last,
                };
                s.fire = Some(Fire {
                    slot_ms: slot,
                    missed: 0,
                    missed_from_ms: None,
                    delivered: false,
                    delivered_ms: None,
                    change: Some((was, ran)),
                });
            }
            (fired, true)
        });
        if fired {
            self.changed.notify_one();
        }
        fired
    }

    /// When the next slot of any comes.
    fn next_due(&self) -> Option<i64> {
        self.all.lock().unwrap().iter().filter_map(Schedule::next).min()
    }

    /// The fires no session took yet.
    pub fn untaken(&self) -> Vec<Untaken> {
        let all = self.all.lock().unwrap();
        all.iter()
            .filter_map(|s| {
                let f = s.fire.as_ref().filter(|f| !f.delivered)?;
                Some(Untaken {
                    id: s.id.clone(),
                    name: s.session_name.clone(),
                    session: s.session.clone(),
                    headline: format!("Arugula schedule {}: scheduled prompt", s.id),
                    text: s.message(f),
                })
            })
            .collect()
    }

    /// Schedule `id`'s fire reached its session, in `conversation`.
    pub fn delivered(&self, id: &str, conversation: Option<String>, now: i64) {
        self.with(|all| {
            let Some(s) = all.iter_mut().find(|s| s.id == id) else { return ((), false) };
            if let Some(c) = conversation {
                s.session = c;
            }
            let Some(f) = s.fire.as_mut().filter(|f| !f.delivered) else { return ((), false) };
            f.delivered = true;
            f.delivered_ms = Some(now);
            ((), true)
        });
    }

    /// Schedule `id`'s fire was dropped before its session took it: it's
    /// sent again.
    pub fn untold(&self, id: &str) {
        let changed = self.with(|all| {
            let f = all.iter_mut().find(|s| s.id == id).and_then(|s| s.fire.as_mut()).filter(|f| f.delivered);
            let changed = f.map(|f| f.delivered = false).is_some();
            (changed, changed)
        });
        if changed {
            self.changed.notify_one();
        }
    }

    /// Board `board`'s lead handed over (Arugula #1829): the live schedules
    /// the session named `from` made for that board are the session named
    /// `to`'s now, in conversation `conversation` when it has one yet. Its
    /// others stay its own (Arugula #2073): a chief of staff that hands a
    /// board it made to a new lead keeps its stand-ups. How many moved.
    pub fn hand_over(&self, board: &str, from: &str, to: &str, conversation: Option<&str>) -> usize {
        let key = agent_mentions::slug(from);
        let moved = self.with(|all| {
            let mut moved = 0;
            let ours = |s: &Schedule| {
                !s.done() && s.board.as_deref() == Some(board) && agent_mentions::slug(&s.session_name) == key
            };
            for s in all.iter_mut().filter(|s| ours(s)) {
                s.session_name = to.to_owned();
                s.session = conversation.unwrap_or_default().to_owned();
                moved += 1;
            }
            (moved, moved > 0)
        });
        if moved > 0 {
            self.changed.notify_one();
        }
        moved
    }

    /// Whether `id` is one of them.
    pub fn has(&self, id: &str) -> bool {
        self.all.lock().unwrap().iter().any(|s| s.id == id)
    }

    /// The live ones, of the session named `name` (or in conversation
    /// `session`), or every one, the newest first.
    pub fn list(&self, mine: Option<(&str, Option<&str>)>) -> Vec<WatchRow> {
        let all = self.all.lock().unwrap();
        let mut rows: Vec<WatchRow> =
            all.iter().filter(|s| !s.done() && mine.is_none_or(|m| Self::theirs(s, m))).map(Schedule::row).collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.created_ms));
        rows
    }

    fn theirs(s: &Schedule, (session, name): (&str, Option<&str>)) -> bool {
        s.session == session || name.is_some_and(|n| agent_mentions::slug(n) == agent_mentions::slug(&s.session_name))
    }

    /// Cancel schedule `id`, of the session in conversation `session` or
    /// named `name`: no message follows. The id, if it was.
    pub fn cancel(&self, session: &str, name: Option<&str>, id: &str) -> Vec<String> {
        self.with(|all| {
            let before = all.len();
            all.retain(|s| !(s.id == id && Self::theirs(s, (session, name))));
            let gone = all.len() != before;
            (if gone { vec![id.to_owned()] } else { vec![] }, gone)
        })
    }
}

/// Run a check's command, as its owner, with no model: their login shell
/// (`$SHELL -lc`, so their PATH as a terminal has it), in their home, for
/// [`CHECK_TIMEOUT`] at most. Its output and its errors' last line.
pub async fn run_check(command: &str) -> Ran {
    #[cfg(unix)]
    let mut c = {
        let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into());
        let mut c = tokio::process::Command::new(shell);
        c.arg("-lc").arg(command);
        c
    };
    #[cfg(windows)]
    let mut c = {
        let mut c = tokio::process::Command::new("cmd");
        c.arg("/C").arg(command);
        c
    };
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        c.current_dir(home);
    }
    c.stdin(std::process::Stdio::null()).kill_on_drop(true);
    let out = match tokio::time::timeout(CHECK_TIMEOUT, c.output()).await {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => return Ran { exit: None, out: format!("didn't start: {e}") },
        Err(_) => return Ran { exit: None, out: format!("timed out after {}s", CHECK_TIMEOUT.as_secs()) },
    };
    let mut text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if !out.status.success()
        && let Some(err) = String::from_utf8_lossy(&out.stderr).lines().rev().find(|l| !l.trim().is_empty())
    {
        text = match text.is_empty() {
            true => err.trim().to_owned(),
            false => format!("{text}\n{}", err.trim()),
        };
    }
    if text.chars().count() > CHECK_OUT_MAX {
        text = text.chars().take(CHECK_OUT_MAX).collect::<String>() + "…";
    }
    Ran { exit: out.status.code(), out: text }
}

/// Run the checks that are due, one at a time.
async fn run_checks(app: &App) {
    for (id, command, slot) in app.schedules.checks_due() {
        let ran = run_check(&command).await;
        app.schedules.checked(&id, slot, ran);
    }
}

/// Send the fires no session took yet, each to the live session of its
/// name.
async fn deliver_all(app: &App) {
    for u in app.schedules.untaken() {
        if let Some(conversation) = agent_mentions::scheduled(app, &u.name, &u.session, &u.id, u.headline, u.text).await
        {
            app.schedules.delivered(&u.id, conversation, now());
        }
    }
}

/// Keeps the schedules: fires each slot as it comes (and what came while
/// the daemon was down, once), and sends each fire until its session takes
/// it.
pub async fn keep(app: Arc<App>) {
    loop {
        let at = now();
        app.schedules.tick(at);
        run_checks(&app).await;
        deliver_all(&app).await;
        let mut wait = RETRY;
        if let Some(due) = app.schedules.next_due() {
            wait = wait.min(Duration::from_millis(u64::try_from(due.saturating_sub(now())).unwrap_or(0)));
        }
        tokio::select! {
            _ = app.schedules.changed.notified() => {}
            _ = tokio::time::sleep(wait) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ny() -> TimeZone {
        TimeZone::get("America/New_York").unwrap()
    }

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn next(cron: &str, after: &str) -> String {
        Cron::parse(cron).unwrap().next(&ny(), ts(after)).unwrap().to_string()
    }

    #[test]
    fn a_cron_reads_lists_ranges_steps_and_names() {
        // 8:47 ET daily: EST in December, EDT in June.
        assert_eq!(next("47 8 * * *", "2026-12-02T14:00:00Z"), "2026-12-03T13:47:00Z");
        assert_eq!(next("47 8 * * *", "2026-06-02T11:00:00Z"), "2026-06-02T12:47:00Z");
        // Mondays at 7:23: 2026-12-02 is a Wednesday.
        assert_eq!(next("23 7 * * mon", "2026-12-02T14:00:00Z"), "2026-12-07T12:23:00Z");
        assert_eq!(next("23 7 * * 1", "2026-12-02T14:00:00Z"), "2026-12-07T12:23:00Z");
        // Every 3 hours from 10 AM to 10 PM: 10, 13, 16, 19, 22.
        assert_eq!(next("0 10-22/3 * * *", "2026-12-02T18:30:00Z"), "2026-12-02T21:00:00Z");
        assert_eq!(next("0 10-22/3 * * *", "2026-12-03T03:00:00Z"), "2026-12-03T15:00:00Z");
        // A day of the month or a weekday, either one, when both are given.
        assert_eq!(next("0 9 1 * fri", "2026-12-02T00:00:00Z"), "2026-12-04T14:00:00Z");
        assert_eq!(next("0 0 29 2 *", "2026-12-02T00:00:00Z"), "2028-02-29T05:00:00Z");
        for bad in ["47 8 * *", "60 8 * * *", "0 25 * * *", "0 8 * * funday", "0 8 5-1 * *", "*/0 * * * *"] {
            assert!(Cron::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn daylight_saving_skips_forward_and_fires_once_on_a_repeated_hour() {
        // 2027-03-14, 2:30 doesn't happen in New York: it fires at 3:30 EDT.
        assert_eq!(next("30 2 * * *", "2027-03-14T05:00:00Z"), "2027-03-14T07:30:00Z");
        // 2026-11-01, 1:30 happens twice: the first, EDT, and not again.
        let first = next("30 1 * * *", "2026-11-01T04:00:00Z");
        assert_eq!(first, "2026-11-01T05:30:00Z");
        assert_eq!(next("30 1 * * *", &first), "2026-11-02T06:30:00Z");
    }

    #[test]
    fn at_takes_a_while_or_a_time_in_the_zone() {
        let now = ms("2026-12-02T14:00:00Z");
        assert_eq!(at("in 1h", &ny(), now).unwrap(), ms("2026-12-02T15:00:00Z"));
        assert_eq!(at("2026-12-03 09:15", &ny(), now).unwrap(), ms("2026-12-03T14:15:00Z"));
        assert_eq!(at("2026-12-03T09:15", &ny(), now).unwrap(), ms("2026-12-03T14:15:00Z"));
        assert_eq!(at("2026-12-03T09:15Z", &ny(), now).unwrap(), ms("2026-12-03T09:15:00Z"));
        assert!(at("2026-12-01 09:15", &ny(), now).unwrap_err().contains("past"));
        assert!(at("tomorrow", &ny(), now).is_err());
    }

    fn store() -> Store {
        Store::default()
    }

    fn ask(cron: &str) -> Ask {
        Ask {
            session: "c-1".into(),
            session_name: "Feedback intake".into(),
            cron: Some(cron.into()),
            at_ms: None,
            tz: "America/New_York".into(),
            prompt: "Sweep the feedback.".into(),
            check: None,
            board: None,
        }
    }

    fn ms(s: &str) -> i64 {
        ts(s).as_millisecond()
    }

    #[test]
    fn a_slot_fires_once_and_is_sent_until_taken() {
        let s = store();
        let (id, next) = s.make(ask("47 8 * * *"), ms("2026-12-02T14:00:00Z")).unwrap();
        assert_eq!(next, ms("2026-12-03T13:47:00Z"));
        assert!(!s.tick(ms("2026-12-03T13:46:00Z")));
        assert!(s.untaken().is_empty());
        assert!(s.tick(ms("2026-12-03T13:47:00Z")));
        let u = s.untaken();
        assert_eq!(u.len(), 1);
        assert!(u[0].text.starts_with(&format!("Scheduled: your schedule {id} (`47 8 * * *` in America/New_York) fired for Thu 3 Dec 8:47 AM EST (2026-12-03T13:47Z).")), "{}", u[0].text);
        assert!(u[0].text.contains("```text\nSweep the feedback.\n```"));
        assert!(u[0].text.contains("its next fire is Fri 4 Dec 8:47 AM EST"), "{}", u[0].text);
        // Ticking again in the same slot sends nothing new.
        assert!(!s.tick(ms("2026-12-03T13:48:00Z")));
        s.delivered(&id, Some("c-2".into()), ms("2026-12-03T13:48:00Z"));
        assert!(s.untaken().is_empty());
        // Dropped before it was read: sent again.
        s.untold(&id);
        assert_eq!(s.untaken().len(), 1);
    }

    /// Arugula #1829: a board's new lead takes its old lead's live
    /// schedules for that board, by name, and no one else's.
    #[test]
    fn a_hand_over_moves_one_sessions_schedules_to_another() {
        let s = store();
        let board = |b: &str, a: Ask| Ask { board: Some(b.into()), ..a };
        let (mine, _) = s.make(board("brd_feedback", ask("47 8 * * *")), ms("2026-12-02T14:00:00Z")).unwrap();
        let other = Ask { session_name: "Docs".into(), ..ask("0 9 * * *") };
        s.make(board("brd_feedback", other), ms("2026-12-02T14:00:00Z")).unwrap();
        assert_eq!(s.hand_over("brd_feedback", "feedback-intake", "Lead · Feedback", Some("c-9")), 1);
        let theirs = s.list(Some(("", Some("Lead · Feedback"))));
        assert_eq!(theirs.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), [mine.as_str()]);
        assert!(s.list(Some(("", Some("Feedback intake")))).is_empty());
        assert_eq!(s.list(Some(("", Some("Docs")))).len(), 1);
        assert_eq!(s.hand_over("brd_feedback", "Feedback intake", "Anyone", None), 0);
    }

    /// Arugula #2073: a chief of staff makes a board, which makes it the
    /// lead, then hands it to a new lead. Its digests, stand-ups and disk
    /// check were never the board's: they stay its own. Only the one it made
    /// for the board moves.
    #[test]
    fn a_hand_over_leaves_a_sessions_other_schedules() {
        let s = store();
        let cos = |cron: &str, board: Option<&str>| Ask {
            session_name: "Chief of staff".into(),
            board: board.map(Into::into),
            ..ask(cron)
        };
        let now = ms("2026-12-09T14:00:00Z");
        let digest = s.make(cos("0 10-22/3 * * *", None), now).unwrap().0;
        let daily = s.make(cos("0 9 * * mon-fri", None), now).unwrap().0;
        let weekly = s.make(cos("0 9 * * mon", None), now).unwrap().0;
        let elsewhere = s.make(cos("0 8 * * *", Some("brd_other")), now).unwrap().0;
        let sweep = s.make(cos("30 9 * * *", Some("brd_new")), now).unwrap().0;
        assert_eq!(s.hand_over("brd_new", "Chief of staff", "Lead · New", Some("c-7")), 1);
        let kept: Vec<String> = s.list(Some(("", Some("Chief of staff")))).into_iter().map(|r| r.id).collect();
        assert_eq!(kept.len(), 4, "{kept:?}");
        for id in [&digest, &daily, &weekly, &elsewhere] {
            assert!(kept.contains(id), "{id} moved: {kept:?}");
        }
        let lead: Vec<String> = s.list(Some(("c-7", Some("Lead · New")))).into_iter().map(|r| r.id).collect();
        assert_eq!(lead, [sweep]);
    }

    #[test]
    fn slots_missed_while_away_are_one_message() {
        let s = store();
        let (id, _) = s.make(ask("47 8 * * *"), ms("2026-12-02T14:00:00Z")).unwrap();
        // Down for three days: one fire, for the newest slot.
        assert!(s.tick(ms("2026-12-05T20:00:00Z")));
        let u = s.untaken();
        assert_eq!(u.len(), 1);
        assert!(u[0].text.contains("fired for Sat 5 Dec 8:47 AM EST"), "{}", u[0].text);
        assert!(u[0].text.contains("It missed 2 earlier fires since Thu 3 Dec 8:47 AM EST"), "{}", u[0].text);
        let row = &s.list(None)[0].targets[0];
        assert!(row.contains("; held: no session named \"Feedback intake\" is running here to take its fire for Sat 5 Dec 8:47 AM EST"), "{row}");
        // Still no session by the next slot: folded in, not sent twice.
        assert!(s.tick(ms("2026-12-06T14:00:00Z")));
        let u = s.untaken();
        assert_eq!(u.len(), 1);
        assert!(u[0].text.contains("It missed 3 earlier fires since Thu 3 Dec"), "{}", u[0].text);
        s.delivered(&id, None, ms("2026-12-06T14:00:00Z"));
        assert!(!s.list(None)[0].targets[0].contains("held"));
        assert!(s.tick(ms("2026-12-07T14:00:00Z")));
        assert!(!s.untaken()[0].text.contains("missed"));
    }

    #[test]
    fn one_time_is_done_once_taken() {
        let s = store();
        let made = ask("");
        let (id, next) = s
            .make(Ask { cron: None, at_ms: Some(ms("2026-12-02T15:00:00Z")), ..made }, ms("2026-12-02T14:00:00Z"))
            .unwrap();
        assert_eq!(next, ms("2026-12-02T15:00:00Z"));
        assert_eq!(s.list(None).len(), 1);
        assert!(s.tick(ms("2026-12-02T15:00:30Z")));
        assert!(s.untaken()[0].text.contains("That was its only fire"));
        s.delivered(&id, None, ms("2026-12-02T15:01:00Z"));
        assert!(s.list(None).is_empty());
        assert!(!s.tick(ms("2026-12-02T16:00:00Z")));
        assert!(s.has(&id));
        assert!(s.tick(ms("2026-12-03T15:02:00Z")));
        assert!(!s.has(&id));
    }

    #[test]
    fn a_schedule_is_its_sessions_by_name() {
        let s = store();
        let (id, _) = s.make(ask("47 8 * * *"), 0).unwrap();
        // A new conversation of the same name lists and cancels it.
        assert_eq!(s.list(Some(("c-9", Some("feedback intake")))).len(), 1);
        assert!(s.list(Some(("c-9", Some("Someone else")))).is_empty());
        assert!(s.cancel("c-9", Some("Other"), &id).is_empty());
        assert_eq!(s.cancel("c-9", Some("Feedback Intake"), &id), vec![id.clone()]);
        assert!(!s.has(&id));
        for _ in 0..PER_SESSION {
            s.make(ask("0 9 * * *"), 0).unwrap();
        }
        assert!(s.make(ask("0 9 * * *"), 0).unwrap_err().contains("the most it may"));
    }

    fn ran(exit: i32, out: &str) -> Ran {
        Ran { exit: Some(exit), out: out.into() }
    }

    #[test]
    fn a_check_fires_only_when_its_result_changes() {
        let s = store();
        let (id, _) = s
            .make(
                Ask { check: Some("df".into()), prompt: "Free some disk.".into(), ..ask("*/10 * * * *") },
                ms("2026-12-02T14:00:00Z"),
            )
            .unwrap();
        assert!(s.list(None)[0].targets[0].contains("checking `df`"));
        // Slots run it; none fire on their own.
        assert!(s.tick(ms("2026-12-02T14:25:00Z")));
        assert!(s.untaken().is_empty());
        let due = s.checks_due();
        assert_eq!(due, vec![(id.clone(), "df".into(), ms("2026-12-02T14:20:00Z"))]);
        // The first run is the baseline.
        assert!(!s.checked(&id, ms("2026-12-02T14:20:00Z"), ran(0, "ok")));
        assert!(s.checks_due().is_empty());
        s.tick(ms("2026-12-02T14:30:00Z"));
        assert!(!s.checked(&id, ms("2026-12-02T14:30:00Z"), ran(0, "ok")));
        assert!(s.untaken().is_empty());
        s.tick(ms("2026-12-02T14:40:00Z"));
        assert!(s.checked(&id, ms("2026-12-02T14:40:00Z"), ran(0, "low")));
        let u = s.untaken();
        assert_eq!(u.len(), 1);
        let t = &u[0].text;
        assert!(t.starts_with(&format!("Scheduled check: your schedule {id} (`*/10 * * * *` in America/New_York, checking `df`) changed at Wed 2 Dec 9:40 AM EST")), "{t}");
        assert!(t.contains("It was exit 0:\n```text\nok\n```\nIt is now exit 0:\n```text\nlow\n```"), "{t}");
        assert!(t.contains("```text\nFree some disk.\n```"), "{t}");
        // It changes again before the session took it: one fire, from the first state.
        s.tick(ms("2026-12-02T14:50:00Z"));
        assert!(s.checked(&id, ms("2026-12-02T14:50:00Z"), ran(1, "")));
        let t = &s.untaken()[0].text;
        assert!(t.contains("It was exit 0:\n```text\nok\n```\nIt is now exit 1, no output"), "{t}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_check_runs_in_a_shell_with_no_model() {
        let r = run_check("echo hello; echo oops >&2; exit 3").await;
        assert_eq!(r, ran(3, "hello\noops"));
        assert_eq!(run_check("printf ' ok \\n'").await, ran(0, "ok"));
    }

    #[test]
    fn schedules_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("schedules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Store::open(&dir);
        let (id, _) = s.make(ask("47 8 * * *"), ms("2026-12-02T14:00:00Z")).unwrap();
        s.tick(ms("2026-12-03T13:47:00Z"));
        s.delivered(&id, None, ms("2026-12-03T13:48:00Z"));
        let again = Store::open(&dir);
        // The slot it fired for isn't fired again.
        assert!(!again.tick(ms("2026-12-03T14:00:00Z")));
        assert!(again.untaken().is_empty());
        assert_eq!(again.list(None)[0].expires_ms, ms("2026-12-04T13:47:00Z"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
