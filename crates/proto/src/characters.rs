//! What each character template is, said once (Arugula #1902): one
//! Markdown file per template in `crates/arugulad-control-tools/src/characters/`,
//! its frontmatter the facts every surface reads and its body the recipe,
//! which is the character's first prompt. The daemon starts one from it,
//! and the web client reads `CHARACTERS` in `web/src/shared/proto.gen.ts`
//! (written by `just proto-ts`), as block types' `KINDS` (#1794).
//!
//! A template is a kind of character, not one: who owns a character, and
//! the projects it's a member of, are its grants' (aru-145), so a template
//! has no span. The chief of staff is the first (`cos`); a board's lead
//! on a call is the second (`lead`, Arugula #2140).

use std::sync::OnceLock;

use serde::Deserialize;

/// Each built-in template's file, frontmatter and body. Adding one adds
/// its file here; the tests below and the binary's `whole_tests` check it.
const SOURCES: &[&str] = &[
    include_str!("../../arugulad-control-tools/src/characters/cos.md"),
    include_str!("../../arugulad-control-tools/src/characters/lead.md"),
];

/// The chief of staff's template word.
pub const COS: &str = "cos";

/// A board lead's template word (Arugula #2140): no `start_agent` starts
/// one; a board's lead in an agent block becomes a room of its owner's
/// `lead` character when it takes the lead.
pub const LEAD: &str = "lead";

/// Handles no template may take: words a tag already means in a room
/// (`@channel`, `@here`, the `agents` room).
pub const RESERVED: &[&str] = &["channel", "here", "agents"];

/// One character template: its frontmatter, and its recipe.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    /// Its key: `start_agent`, telemetry and the registry name it by it.
    pub word: String,
    /// What its tab, its home room and its session's label call it.
    pub title: String,
    /// The word `@handle` reaches it by in a room. Its `word` when left
    /// out.
    #[serde(default)]
    pub handle: String,
    /// The name people call a character of it by on a call ("Chief"):
    /// its talker hears it as well as its title (Arugula #2054, spike
    /// #1900). Its title when left out.
    #[serde(default)]
    pub spoken: String,
    /// What it does, in a line: the Overview's empty tab says it.
    pub about: String,
    /// The name `start_agent {recipe}` starts it by, from before
    /// templates: `chief-of-staff` for the CoS.
    #[serde(default)]
    pub recipe: Option<String>,
    /// Who may own one.
    #[serde(default = "Template::people")]
    pub owner: Vec<Owner>,
    /// The harness it runs in.
    #[serde(default = "Template::claude")]
    pub agent: String,
    /// The tools its recipe works with: each is one an agent block has,
    /// and the recipe names it (the binary's `whole_tests`).
    pub tools: Vec<String>,
    /// The grants it needs to work (Arugula #2189): what its owner's
    /// machine is given, on one card, when the owner starts one. Each
    /// tool its recipe uses needs one of them (the MCP server's tests).
    #[serde(default)]
    pub grants: Grants,
    /// What it may do with no card (the machine's Alone switch).
    #[serde(default)]
    pub alone: Alone,
    /// Its post in #agents reaches every lead, as its person's does.
    #[serde(default)]
    pub speaks_for_owner: bool,
    /// Its notes Doc's title, pinned in its home: `{title}` and `{owner}`
    /// are filled in.
    #[serde(default)]
    pub notes: Option<String>,
    /// Its rituals: schedules its owner turns on, off or to another time.
    #[serde(default)]
    pub schedules: Vec<Schedule>,
    /// The daemon features a machine needs to run it (`HostFeatures`).
    #[serde(default)]
    pub features: Vec<String>,
    /// The voice a character of it speaks with on a call until its owner
    /// picks another (Arugula #2008): a [`voice`] id.
    pub voice: String,
    /// Its recipe: the file after its frontmatter.
    #[serde(skip)]
    pub body: &'static str,
}

/// Who may own a character of a template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    /// A person: their account.
    Person,
    /// A team, run on a member's machine.
    Team,
}

/// A template's Alone tier: what a character of it does with no card.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alone {
    /// Each one's name: `close_own`, `read_panes`, `rerun_checks`.
    #[serde(default)]
    pub actions: Vec<String>,
    /// How many it may do a day.
    #[serde(default)]
    pub budget: u32,
}

/// The powers a template's character needs (Arugula #2189), as `POST
/// /api/grants` names them: over the project it's started in, and over
/// its owner's DMs, where its home room is. A character holds the powers
/// its owner gives their machines (control, #1929), so these are given to
/// the machine it runs on; its owner switches any of them off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grants {
    #[serde(default)]
    pub project: Vec<String>,
    #[serde(default)]
    pub dms: Vec<String>,
}

/// The powers a machine's agents may hold over a project (M197, M216,
/// M218, aru-121, #293, #359), as `arugula grants` lists them.
pub const PROJECT_POWERS: &[&str] = &[
    "threads.read",
    "threads.post",
    "issues.write",
    "docs.write",
    "deploys.plan",
    "runs.read",
    "runs.start",
    "runs.command",
    "boards.read",
    "boards.write",
    "trackers.write",
    "sessions.start",
    "sessions.reply",
];

/// Those over the owner's DMs.
pub const DM_POWERS: &[&str] = &["threads.read", "threads.post"];

/// One of a template's rituals.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    /// What its prompt names it: `stand-up`.
    pub name: String,
    /// When, five cron fields in its owner's zone.
    pub cron: String,
    /// Whether it's on at the first wake, or offered.
    pub starts: Starts,
}

/// Whether a ritual is on at the first wake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Starts {
    /// On.
    On,
    /// Off, and offered to the owner.
    Offered,
}

impl Template {
    fn people() -> Vec<Owner> {
        vec![Owner::Person]
    }

    fn claude() -> String {
        "claude".into()
    }

    /// Reads a template's file: `---`, its frontmatter, `---`, its recipe.
    pub fn parse(source: &'static str) -> Result<Template, String> {
        let rest = source.strip_prefix("---\n").ok_or("a template starts with a `---` line")?;
        let end = rest.find("\n---\n").ok_or("a template's frontmatter ends with a `---` line")?;
        let mut t: Template = serde_norway::from_str(&rest[..end]).map_err(|e| format!("its frontmatter: {e}"))?;
        t.body = &rest[end + "\n---\n".len()..];
        if t.handle.is_empty() {
            t.handle = t.word.clone();
        }
        if t.spoken.is_empty() {
            t.spoken = t.title.clone();
        }
        t.voice = voice(&t.voice).map_err(|e| format!("its voice: {e}"))?;
        Ok(t)
    }

    /// The voice a character of it speaks with: its owner's `pick`, else
    /// its own. A pick this build doesn't know (an engine added later) is
    /// passed over for its own, so the character still speaks.
    pub fn voice_of(&self, pick: Option<&str>) -> String {
        pick.and_then(|p| voice(p).ok()).unwrap_or_else(|| self.voice.clone())
    }
}

/// The engine a voice id names first: Kokoro-82M, run on the machine of the
/// character's session (aru-146). A hosted engine is one more word here,
/// with its own ids.
pub const KOKORO: &str = "kokoro";

/// Kokoro-82M's English presets (its `voices/`), each with its name as
/// people read it: `a` American and `b` British English, `f` a woman's
/// voice and `m` a man's. Its other languages' presets aren't offered: a
/// character speaks English on a call.
pub const KOKORO_VOICES: &[(&str, &str)] = &[
    ("af_alloy", "Alloy"),
    ("af_aoede", "Aoede"),
    ("af_bella", "Bella"),
    ("af_heart", "Heart"),
    ("af_jessica", "Jessica"),
    ("af_kore", "Kore"),
    ("af_nicole", "Nicole"),
    ("af_nova", "Nova"),
    ("af_river", "River"),
    ("af_sarah", "Sarah"),
    ("af_sky", "Sky"),
    ("am_adam", "Adam"),
    ("am_echo", "Echo"),
    ("am_eric", "Eric"),
    ("am_fenrir", "Fenrir"),
    ("am_liam", "Liam"),
    ("am_michael", "Michael"),
    ("am_onyx", "Onyx"),
    ("am_puck", "Puck"),
    ("am_santa", "Santa"),
    ("bf_alice", "Alice"),
    ("bf_emma", "Emma"),
    ("bf_isabella", "Isabella"),
    ("bf_lily", "Lily"),
    ("bm_daniel", "Daniel"),
    ("bm_fable", "Fable"),
    ("bm_george", "George"),
    ("bm_lewis", "Lewis"),
];

/// The most presets a Kokoro blend mixes.
pub const BLEND_MAX: usize = 4;

/// The longest voice id, in bytes.
pub const VOICE_MAX: usize = 120;

/// A voice id (Arugula #2008), checked: `<engine>:<id>`, so the field is
/// the engine's to read and a hosted engine's ids fit it later. Today the
/// engine is [`KOKORO`], and its id is one of [`KOKORO_VOICES`]
/// (`kokoro:af_heart`) or a blend of 2 to [`BLEND_MAX`] of them, by commas
/// (`kokoro:af_heart,bf_emma`), as Kokoro reads a blend. Answers it
/// trimmed, or what's wrong with it.
pub fn voice(id: &str) -> Result<String, String> {
    let id = id.trim();
    if id.len() > VOICE_MAX {
        return Err(format!("at most {VOICE_MAX} characters"));
    }
    let Some((engine, rest)) = id.split_once(':') else {
        return Err(format!("{id:?} isn't engine:voice, such as {KOKORO}:af_heart"));
    };
    if engine != KOKORO {
        return Err(format!("{engine:?} isn't a voice engine: the only one is {KOKORO}"));
    }
    let parts: Vec<&str> = rest.split(',').collect();
    if parts.len() > BLEND_MAX {
        return Err(format!("a blend mixes at most {BLEND_MAX} voices"));
    }
    for (i, p) in parts.iter().enumerate() {
        if !KOKORO_VOICES.iter().any(|(v, _)| v == p) {
            return Err(format!("{p:?} isn't one of {KOKORO}'s English voices, such as af_heart or bm_george"));
        }
        if parts[..i].contains(p) {
            return Err(format!("{p} is in the blend twice"));
        }
    }
    Ok(id.to_owned())
}

/// A voice as people read it: a preset's name, its accent and whether it's
/// a woman's or a man's voice ("Heart · American, female"); a blend's
/// names, joined ("Heart + Emma"); else the id itself.
pub fn voice_label(id: &str) -> String {
    let Some(rest) = id.strip_prefix("kokoro:") else { return id.to_owned() };
    let name = |p: &str| KOKORO_VOICES.iter().find(|(v, _)| *v == p).map(|(_, n)| *n);
    let parts: Vec<&str> = rest.split(',').collect();
    match parts.as_slice() {
        [one] => match (name(one), one.as_bytes()) {
            (Some(n), [accent, sex, ..]) => {
                let accent = if *accent == b'a' { "American" } else { "British" };
                let sex = if *sex == b'f' { "female" } else { "male" };
                format!("{n} · {accent}, {sex}")
            }
            _ => id.to_owned(),
        },
        many => many.iter().map(|p| name(p).unwrap_or(p).to_owned()).collect::<Vec<_>>().join(" + "),
    }
}

/// Every built-in template, in [`SOURCES`]' order.
pub fn templates() -> &'static [Template] {
    static ALL: OnceLock<Vec<Template>> = OnceLock::new();
    ALL.get_or_init(|| {
        SOURCES.iter().map(|s| Template::parse(s).unwrap_or_else(|e| panic!("a built-in template: {e}"))).collect()
    })
}

/// The template `word` names.
pub fn template(word: &str) -> Option<&'static Template> {
    templates().iter().find(|t| t.word == word.trim())
}

/// The template `start_agent {recipe}` starts by `name`, its old recipe
/// name (`chief-of-staff`).
pub fn by_recipe(name: &str) -> Option<&'static Template> {
    templates().iter().find(|t| t.recipe.as_deref() == Some(name.trim()))
}

/// The chief of staff's template.
pub fn cos() -> &'static Template {
    template(COS).expect("the chief of staff is a built-in template")
}

/// A board lead's template.
pub fn lead() -> &'static Template {
    template(LEAD).expect("a board lead is a built-in template")
}

/// What a board's lead is called on a call (Arugula #2140): its board's
/// title, then "lead" ("Voice calls lead"). Its template's `spoken`,
/// "Lead", is heard too.
pub fn lead_name(board: &str) -> String {
    match board.trim() {
        "" => lead().title.clone(),
        b => format!("{b} lead"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_parses() {
        assert_eq!(templates().len(), SOURCES.len());
        for t in templates() {
            assert!(!t.title.is_empty() && !t.about.is_empty(), "{}", t.word);
            assert!(!t.tools.is_empty(), "{} names its tools", t.word);
            assert!(!t.owner.is_empty(), "{} has an owner", t.word);
            assert!(!t.body.starts_with('\n') && !t.body.trim().is_empty(), "{}'s recipe", t.word);
            assert!(!t.body.contains("\n---\n"), "{}'s recipe has no second frontmatter", t.word);
        }
    }

    #[test]
    fn words_and_handles_are_unique_and_none_reserved() {
        let mut words: Vec<&str> = templates().iter().map(|t| t.word.as_str()).collect();
        let mut handles: Vec<&str> = templates().iter().map(|t| t.handle.as_str()).collect();
        for h in &handles {
            assert!(!RESERVED.contains(h), "{h} is reserved");
            let ok = h.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            assert!(ok && !h.is_empty(), "{h} is a tag's word");
        }
        let n = templates().len();
        words.sort();
        words.dedup();
        handles.sort();
        handles.dedup();
        assert_eq!((words.len(), handles.len()), (n, n), "a word or a handle is taken twice");
        let mut recipes: Vec<&str> = templates().iter().filter_map(|t| t.recipe.as_deref()).collect();
        let named = recipes.len();
        recipes.sort();
        recipes.dedup();
        assert_eq!(recipes.len(), named, "a recipe name is taken twice");
    }

    /// A template's talker is called by its title unless it names a
    /// shorter `spoken`: no rule takes a title's first word (#2054).
    #[test]
    fn a_template_is_called_by_its_title_unless_it_says() {
        let t = Template::parse(
            "---\nword: scout\ntitle: Research lead\nabout: Reads.\ntools: []\nvoice: kokoro:af_heart\n---\nRead.",
        )
        .unwrap();
        assert_eq!(t.spoken, "Research lead");
    }

    /// The CoS's facts, as the code that reads them today has them.
    #[test]
    fn the_chief_of_staff_is_the_first_template() {
        let c = cos();
        assert_eq!((c.title.as_str(), c.handle.as_str()), ("Chief of staff", "cos"));
        assert_eq!(c.spoken, "Chief", "what people call it on a call (#1900)");
        assert_eq!(by_recipe(" chief-of-staff "), Some(c));
        assert_eq!(by_recipe("cos"), None, "`recipe: cos` isn't a start's yet");
        assert_eq!(c.owner, [Owner::Person]);
        assert!(c.speaks_for_owner);
        assert_eq!(c.alone.actions, ["close_own", "read_panes", "rerun_checks"]);
        assert_eq!(c.features, ["chief_of_staff"]);
        // Everything it works with, on from its start (Arugula #2189).
        assert_eq!(
            c.grants.project,
            ["threads.read", "threads.post", "issues.write", "docs.write", "boards.read", "boards.write"]
        );
        assert_eq!(c.grants.dms, ["threads.read", "threads.post"]);
        assert!(c.body.starts_with("You are this project's chief of staff"), "{}", &c.body[..80]);
    }

    /// A board's lead (Arugula #2140): called for its board, "lead" heard
    /// too, in a voice that isn't Chief's, and started by no recipe.
    #[test]
    fn a_board_lead_is_the_second_template() {
        let l = lead();
        assert_eq!((l.title.as_str(), l.handle.as_str(), l.spoken.as_str()), ("Board lead", "lead", "Lead"));
        assert_eq!(l.voice, "kokoro:am_michael");
        assert_ne!(l.voice, cos().voice, "a lead doesn't sound like Chief");
        assert_eq!(l.recipe, None, "its session keeps the board-lead recipe");
        assert!(!l.speaks_for_owner && l.schedules.is_empty() && l.notes.is_none());
        assert_eq!(lead_name(" Voice calls "), "Voice calls lead");
        assert_eq!(lead_name(""), "Board lead");
    }

    /// Its rituals are the ones its recipe's table lists, at its defaults.
    #[test]
    fn the_chief_of_staffs_schedules_are_its_recipes_rituals() {
        let c = cos();
        let names: Vec<&str> = c.schedules.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["stand-up", "weekly", "digest"]);
        for s in &c.schedules {
            let on = match s.starts {
                Starts::On => "yes",
                Starts::Offered => "no: offer it",
            };
            let row = c.body.lines().find(|l| l.starts_with(&format!("| `{}` | `{}`", s.name, s.cron)));
            let row = row.unwrap_or_else(|| panic!("{} at {} is in the rituals table", s.name, s.cron));
            assert!(row.contains(&format!("| {on} |")), "{row}");
        }
    }

    /// Each grant a template asks for is a power over its scope.
    #[test]
    fn every_grant_is_a_power() {
        for t in templates() {
            for p in &t.grants.project {
                assert!(PROJECT_POWERS.contains(&p.as_str()), "{}: {p} isn't a power over a project", t.word);
            }
            for p in &t.grants.dms {
                assert!(DM_POWERS.contains(&p.as_str()), "{}: {p} isn't a power over your DMs", t.word);
            }
        }
    }

    /// Each feature a template needs is one a machine reports.
    #[test]
    fn every_feature_is_a_machines() {
        for t in templates() {
            for f in &t.features {
                let mut on = serde_json::to_value(crate::hosts::HostFeatures::default()).unwrap();
                on[f] = serde_json::json!(true);
                let read: crate::hosts::HostFeatures = serde_json::from_value(on).unwrap();
                let kept = serde_json::to_value(read).unwrap();
                assert_eq!(kept.get(f), Some(&serde_json::json!(true)), "{}'s {f} is a HostFeatures field", t.word);
            }
        }
    }

    #[test]
    fn a_template_says_what_it_is_or_is_refused() {
        let ok = "---\nword: scribe\ntitle: Scribe\nabout: Keeps the decisions log.\ntools: [doc]\nvoice: kokoro:bf_emma\n---\nYou keep it.\n";
        let t = Template::parse(ok).unwrap();
        assert_eq!((t.handle.as_str(), t.agent.as_str(), t.body), ("scribe", "claude", "You keep it.\n"));
        assert_eq!(t.owner, [Owner::Person]);
        let spans =
            "---\nword: s\ntitle: S\nabout: a\ntools: [doc]\nvoice: kokoro:af_heart\nspans: everywhere\n---\nx\n";
        assert!(Template::parse(spans).unwrap_err().contains("spans"), "a character's reach is its grants'");
        let mute = "---\nword: s\ntitle: S\nabout: a\ntools: [doc]\n---\nx\n";
        assert!(Template::parse(mute).unwrap_err().contains("voice"), "a template ships a voice");
        let wrong = "---\nword: s\ntitle: S\nabout: a\ntools: [doc]\nvoice: kokoro:jf_alpha\n---\nx\n";
        assert!(Template::parse(wrong).unwrap_err().starts_with("its voice: "), "and one that's checked");
        assert!(Template::parse("word: s\n").is_err());
        assert!(Template::parse("---\nword: s\ntitle: S\n").is_err());
    }

    #[test]
    fn a_voice_is_an_engine_and_its_id() {
        assert_eq!(voice(" kokoro:af_heart ").unwrap(), "kokoro:af_heart");
        assert_eq!(voice("kokoro:af_heart,bf_emma").unwrap(), "kokoro:af_heart,bf_emma");
        assert!(voice("kokoro:af_heart,bf_emma,bm_george,am_adam").is_ok());
        for (bad, says) in [
            ("af_heart", "engine:voice"),
            ("inworld:ashley", "isn't a voice engine"),
            ("kokoro:", "English voices"),
            ("kokoro:jf_alpha", "English voices"),
            ("kokoro:AF_HEART", "English voices"),
            ("kokoro:af_heart, bf_emma", "English voices"),
            ("kokoro:af_heart,af_heart", "twice"),
            ("kokoro:af_heart,bf_emma,bm_george,am_adam,af_sky", "at most 4"),
        ] {
            let e = voice(bad).unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
        assert!(voice(&format!("kokoro:{}", "a".repeat(VOICE_MAX))).unwrap_err().contains("at most"));
    }

    #[test]
    fn every_template_has_a_voice_and_an_owners_pick_wins() {
        for t in templates() {
            assert_eq!(voice(&t.voice).as_ref(), Ok(&t.voice), "{}", t.word);
        }
        let c = cos();
        assert_eq!(c.voice_of(None), c.voice);
        assert_eq!(c.voice_of(Some("kokoro:bm_lewis")), "kokoro:bm_lewis");
        assert_eq!(c.voice_of(Some("hosted:someday")), c.voice, "a pick this build can't speak falls back");
    }

    #[test]
    fn a_voice_reads_as_its_names() {
        assert_eq!(voice_label("kokoro:af_heart"), "Heart · American, female");
        assert_eq!(voice_label("kokoro:bm_george"), "George · British, male");
        assert_eq!(voice_label("kokoro:af_heart,bf_emma"), "Heart + Emma");
        assert_eq!(voice_label("hosted:someday"), "hosted:someday");
        let mut names: Vec<&str> = KOKORO_VOICES.iter().map(|(v, _)| *v).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), KOKORO_VOICES.len());
        assert!(KOKORO_VOICES.iter().all(|(v, _)| matches!(&v[..2], "af" | "am" | "bf" | "bm")));
    }
}
