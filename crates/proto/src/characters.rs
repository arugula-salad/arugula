//! What each character template is, said once (Arugula #1902): one
//! Markdown file per template in `crates/arugulad-control-tools/src/characters/`,
//! its frontmatter the facts every surface reads and its body the recipe,
//! which is the character's first prompt. The daemon starts one from it,
//! and the web client reads `CHARACTERS` in `web/src/shared/proto.gen.ts`
//! (written by `just proto-ts`), as block types' `KINDS` (#1794).
//!
//! A template is a kind of character, not one: who owns a character, and
//! the projects it's a member of, are its grants' (aru-145), so a template
//! has no span. The chief of staff is the first (`cos`).

use std::sync::OnceLock;

use serde::Deserialize;

/// Each built-in template's file, frontmatter and body. Adding one adds
/// its file here; the tests below and the binary's `whole_tests` check it.
const SOURCES: &[&str] = &[include_str!("../../arugulad-control-tools/src/characters/cos.md")];

/// The chief of staff's template word.
pub const COS: &str = "cos";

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
        Ok(t)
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

    /// The CoS's facts, as the code that reads them today has them.
    #[test]
    fn the_chief_of_staff_is_the_first_template() {
        let c = cos();
        assert_eq!((c.title.as_str(), c.handle.as_str()), ("Chief of staff", "cos"));
        assert_eq!(by_recipe(" chief-of-staff "), Some(c));
        assert_eq!(by_recipe("cos"), None, "`recipe: cos` isn't a start's yet");
        assert_eq!(c.owner, [Owner::Person]);
        assert!(c.speaks_for_owner);
        assert_eq!(c.alone.actions, ["close_own", "read_panes", "rerun_checks"]);
        assert_eq!(c.features, ["chief_of_staff"]);
        assert!(c.body.starts_with("You are this project's chief of staff"), "{}", &c.body[..80]);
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
        let ok = "---\nword: scribe\ntitle: Scribe\nabout: Keeps the decisions log.\ntools: [doc]\n---\nYou keep it.\n";
        let t = Template::parse(ok).unwrap();
        assert_eq!((t.handle.as_str(), t.agent.as_str(), t.body), ("scribe", "claude", "You keep it.\n"));
        assert_eq!(t.owner, [Owner::Person]);
        let spans = "---\nword: s\ntitle: S\nabout: a\ntools: [doc]\nspans: everywhere\n---\nx\n";
        assert!(Template::parse(spans).unwrap_err().contains("spans"), "a character's reach is its grants'");
        assert!(Template::parse("word: s\n").is_err());
        assert!(Template::parse("---\nword: s\ntitle: S\n").is_err());
    }
}
