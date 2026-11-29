//! This machine's named ACP agents (Arugula #1598): `{name, command}`, set
//! up in Settings, which an approval card may start by name. A card never
//! carries a command line: the name is looked up here when the tool is
//! called and again when the person approves, so what runs is only what
//! this machine's owner set up, as it stands then.
//!
//! They live in one file in the state dir, `acp-agents.json`, owner only
//! (the ops are the owner's).

use std::{io, path::Path, sync::Mutex};

use arugula_proto::api::{AcpAgent, AcpAgents};
use serde::{Deserialize, Serialize};

use crate::agent::defs::split_command;

pub const FILE: &str = "acp-agents.json";

/// The longest a name is.
pub const NAME_MAX: usize = 32;

/// The agents a card names without Settings.
const BUILT_IN: [&str; 2] = ["claude", "codex"];

/// The file as it's kept: so a field added later doesn't drop on a write.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    agents: Vec<AcpAgent>,
}

/// Held across a read-modify-write, so two adds don't lose one.
static WRITING: Mutex<()> = Mutex::new(());

/// Why a name or a command isn't one, or `None`.
pub fn name_problem(name: &str) -> Option<String> {
    let n = name.chars().count();
    if n == 0 || n > NAME_MAX {
        return Some(format!("name: 1 to {NAME_MAX} characters"));
    }
    if !name.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-')) {
        return Some("name: lowercase letters, digits and - only".into());
    }
    if BUILT_IN.contains(&name) {
        return Some(format!("name: {name} is already an agent here: pick another"));
    }
    None
}

/// Why `command` isn't a command line, or `None`.
pub fn command_problem(command: &str) -> Option<String> {
    split_command(command).is_empty().then(|| "command: what to run, such as gemini --acp".to_owned())
}

/// Whether a card's `agent` looks like a command line, not a name: a space
/// or a `/`.
pub fn looks_like_command(agent: &str) -> bool {
    agent.chars().any(|c| c.is_whitespace() || c == '/')
}

/// The named agents kept in `state_dir`, as they were saved. A missing or
/// unreadable file is no agents.
pub fn load(state_dir: &Path) -> Vec<AcpAgent> {
    std::fs::read(state_dir.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Saved>(&b).ok())
        .map(|s| s.agents)
        .unwrap_or_default()
}

/// The agent named `name`, as it is set up now.
pub fn named(state_dir: &Path, name: &str) -> Option<AcpAgent> {
    load(state_dir).into_iter().find(|a| a.name == name)
}

fn save(state_dir: &Path, agents: Vec<AcpAgent>) -> io::Result<AcpAgents> {
    let mut text = serde_json::to_string_pretty(&Saved { agents: agents.clone() }).expect("agents serialize");
    text.push('\n');
    arugula_mux::store::write_atomic(&state_dir.join(FILE), text.as_bytes())?;
    Ok(AcpAgents { agents })
}

/// What went wrong with an add or a remove.
#[derive(Debug)]
pub enum Refused {
    /// The caller's to fix (400 or 404).
    Said(String),
    NoSuch(String),
    Io(io::Error),
}

/// Sets up `agent`: a short slug name nobody has, and a command.
pub fn add(state_dir: &Path, agent: AcpAgent) -> Result<AcpAgents, Refused> {
    let agent = AcpAgent { name: agent.name.trim().to_owned(), command: agent.command.trim().to_owned() };
    if let Some(why) = name_problem(&agent.name).or_else(|| command_problem(&agent.command)) {
        return Err(Refused::Said(why));
    }
    let _held = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut agents = load(state_dir);
    if agents.iter().any(|a| a.name == agent.name) {
        return Err(Refused::Said(format!(
            "name: {} is already set up: remove it first to change its command",
            agent.name
        )));
    }
    agents.push(agent);
    save(state_dir, agents).map_err(Refused::Io)
}

/// Takes the agent named `name` away.
pub fn remove(state_dir: &Path, name: &str) -> Result<AcpAgents, Refused> {
    let _held = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut agents = load(state_dir);
    let before = agents.len();
    agents.retain(|a| a.name != name);
    if agents.len() == before {
        return Err(Refused::NoSuch(format!("no ACP agent named {name}")));
    }
    save(state_dir, agents).map_err(Refused::Io)
}

/// The names set up, for a sentence.
pub fn names_said(known: &[AcpAgent]) -> String {
    match known.is_empty() {
        true => "none are set up (Settings, under the machine's agents)".to_owned(),
        false => known.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "),
    }
}

/// A card's `agent` that isn't claude or codex, checked: a name among
/// `known`, in the form it's kept. A command line is refused as one, and an
/// unknown name with the names `machine` has.
pub fn card_name(agent: &str, known: &[AcpAgent], machine: &str) -> Result<String, String> {
    if looks_like_command(agent) {
        return Err(format!(
            "agent {agent:?} looks like a command line: a card takes claude, codex or the name of an ACP agent set up in this machine's Settings, never a command"
        ));
    }
    let name = agent.to_ascii_lowercase();
    match known.iter().any(|a| a.name == name) {
        true => Ok(name),
        false => Err(format!(
            "no ACP agent named {agent:?} on {machine}: claude, codex or one set up in its Settings ({})",
            names_said(known)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(name: &str, command: &str) -> AcpAgent {
        AcpAgent { name: name.into(), command: command.into() }
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("arugula-acp-agents-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_name_is_a_short_slug_that_is_neither_claude_nor_codex() {
        for ok in ["gemini", "my-agent-2", "a", &"a".repeat(32)] {
            assert_eq!(name_problem(ok), None, "{ok}");
        }
        for bad in ["", "Gemini", "my agent", "a/b", "a_b", "é", &"a".repeat(33)] {
            assert!(name_problem(bad).is_some(), "{bad:?}");
        }
        assert!(name_problem("claude").unwrap().contains("already an agent"));
        assert!(name_problem("codex").unwrap().contains("already an agent"));
    }

    #[test]
    fn a_command_is_not_blank() {
        assert_eq!(command_problem("gemini --acp"), None);
        assert!(command_problem("   ").is_some());
        assert!(command_problem("''").is_none(), "an empty quoted word is still a word");
    }

    #[test]
    fn they_are_added_listed_refused_twice_and_removed() {
        let d = dir("crud");
        assert!(load(&d).is_empty());
        let got = add(&d, agent(" gemini ", " gemini --acp ")).unwrap();
        assert_eq!(got.agents, vec![agent("gemini", "gemini --acp")]);
        assert_eq!(load(&d), got.agents);
        assert_eq!(named(&d, "gemini").unwrap().command, "gemini --acp");
        assert!(matches!(add(&d, agent("gemini", "other")), Err(Refused::Said(w)) if w.contains("already set up")));
        assert!(matches!(add(&d, agent("codex", "x")), Err(Refused::Said(_))));
        assert!(matches!(add(&d, agent("ok", " ")), Err(Refused::Said(_))));
        assert!(matches!(remove(&d, "nope"), Err(Refused::NoSuch(_))));
        assert!(remove(&d, "gemini").unwrap().agents.is_empty());
        assert!(named(&d, "gemini").is_none());
    }

    #[test]
    fn a_card_names_an_agent_that_is_set_up_and_never_a_command() {
        let known = [agent("gemini", "gemini --acp"), agent("goose", "goose acp")];
        assert_eq!(card_name("Gemini", &known, "dust"), Ok("gemini".into()));
        for cmd in ["gemini --acp", "/usr/bin/gemini", "./x", "a b"] {
            let e = card_name(cmd, &known, "dust").unwrap_err();
            assert!(e.contains("never a command") && e.contains("Settings"), "{e}");
        }
        let e = card_name("llama", &known, "dust").unwrap_err();
        assert!(e.contains("no ACP agent named \"llama\" on dust") && e.contains("gemini, goose"), "{e}");
        let e = card_name("llama", &[], "dust").unwrap_err();
        assert!(e.contains("none are set up"), "{e}");
    }

    /// An `acp-agents.json` a release wrote reads the same.
    #[test]
    fn release_acp_agents_load() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../proto/fixtures/stored/acp-agents.json");
        let bytes = std::fs::read(fixture).unwrap();
        let saved: Saved = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved.agents.len(), 2);
        let was: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(serde_json::to_value(&saved).unwrap(), was);
    }
}
