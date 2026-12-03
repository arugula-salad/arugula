//! `arugula agent`: an agent block with a prompt, a chat (`--chat`), or a
//! Claude Code conversation continued.

use super::Ctx;
use crate::http::{call, call_raw, request, request_as};
use crate::util::{Pane, REMOTE, absolute, env_pane, print_json};
use anyhow::Context;
use arugula_proto::{
    Attention, BlockType,
    api::{Empty, OpenConversationRequest, OpenRequest, OpenResponse, WaitResult},
    op::ops::{AdaptersList, ConversationOpen},
};
use serde_json::{Value, json};

/// `--wait`: whether the agent stopped to ask (exit code 2), once it's idle
/// or needs you.
fn needs_input(sock: &crate::http::Target, block: u32) -> anyhow::Result<bool> {
    let w: WaitResult = request(sock, "GET", &format!("/api/panes/{block}/wait?until=idle"), None)?.parse()?;
    Ok(matches!(w, WaitResult::Attention { state: Attention::NeedsInput, .. }))
}

#[derive(clap::Args)]
pub struct Args {
    /// Any ACP agent server, by its command line.
    #[arg(long, conflicts_with = "codex")]
    acp: Option<String>,
    /// Claude Code as a recipe, a Claude Code subagent (its `name`, from
    /// `.claude/agents/` here or `~/.claude/agents/`): its prompt, model,
    /// tools, permission mode, skills and MCP servers.
    #[arg(long = "as", value_name = "AGENT", hide = true, conflicts_with_all = ["acp", "codex", "vm", "machine"])]
    recipe: Option<String>,
    /// Codex instead of Claude Code.
    #[arg(long)]
    codex: bool,
    /// A chat block instead: a plain conversation with Claude, with no
    /// tools, files, shell or MCP servers, in a folder of its own.
    #[arg(long, conflicts_with_all = ["acp", "codex", "recipe", "mcp", "allow", "permission_mode", "user_settings", "chrome", "vm", "machine", "cwd", "resume", "fork"])]
    chat: bool,
    /// A model to switch to (e.g. `haiku`).
    #[arg(long)]
    model: Option<String>,
    /// A short name for the block, shown instead of the agent's name.
    #[arg(long)]
    title: Option<String>,
    /// The issue it works on (`#N`, `owner/repo#N` or `IDENT-N`): the block
    /// is attached to that issue's row on the boards of its project (with this
    /// machine's boards.write grant) and says it in its
    /// header.
    #[arg(long, value_name = "ISSUE", conflicts_with_all = ["chat", "resume", "fork"])]
    issue: Option<String>,
    /// With --issue: take the row over when another machine's agent holds
    /// it (that agent is folded under "earlier agents"). Without it the
    /// start is refused, naming who holds the row.
    #[arg(long, requires = "issue")]
    take: bool,
    /// An MCP server for the session, `NAME=COMMAND LINE` (stdio; may be
    /// repeated). Its forms and sign-in links show as cards.
    #[arg(long = "mcp", value_name = "NAME=COMMAND")]
    mcp: Vec<String>,
    /// Approve this tool's requests without asking (`Read`, `Edit`,
    /// `Bash`, …; may be repeated), as "always" on its card does.
    #[arg(long, value_name = "TOOL")]
    allow: Vec<String>,
    /// The permission mode its session starts in: `default`,
    /// `acceptEdits`, `plan`, `auto` (Claude Code's), or the agent's own.
    #[arg(long, value_name = "MODE")]
    permission_mode: Option<String>,
    /// Claude Code with your settings (allow and deny lists, default
    /// mode, `CLAUDE.md`), but none of their hooks.
    #[arg(long, conflicts_with_all = ["acp", "codex"])]
    user_settings: bool,
    /// Claude Code with Claude in Chrome: its tools work in your Chrome
    /// on the machine it runs on. Without it, it has no browser.
    #[arg(long, conflicts_with_all = ["acp", "codex", "vm"])]
    chrome: bool,
    /// On a new throwaway VM of its own.
    #[arg(long, hide = true, conflicts_with = "machine")]
    vm: bool,
    /// On this existing machine (`m3` or `3`). (`--host` is another
    /// daemon.)
    #[arg(long, hide = true)]
    pub machine: Option<String>,
    /// Where it works [default: here, or the VM's home].
    #[arg(long)]
    cwd: Option<String>,
    /// Continue a Claude Code conversation from a terminal or the
    /// desktop app (its id, or the start of it; `arugula claude ls`).
    #[arg(long, value_name = "ID", conflicts_with_all = ["acp", "codex", "vm", "machine", "fork", "recipe"])]
    resume: Option<String>,
    /// Fork a Claude Code conversation and go on in the fork (for one
    /// that's still open somewhere else).
    #[arg(long, value_name = "ID", conflicts_with_all = ["acp", "codex", "vm", "machine", "recipe"])]
    fork: Option<String>,
    #[arg(long)]
    session: Option<String>,
    /// Split this block instead of opening a tab.
    #[arg(long)]
    split: Option<Pane>,
    /// Wait for the turn to end (or to need you); prints the transcript.
    #[arg(long)]
    wait: bool,
    /// The first prompt.
    prompt: Vec<String>,
}

pub fn run(args: Args, ctx: Ctx) -> anyhow::Result<i32> {
    let Ctx { sock, json_out, .. } = ctx;
    match args {
        Args { resume, fork, session, split, wait, prompt, .. } if resume.is_some() || fork.is_some() => {
            let (id, then) = match (resume, fork) {
                (Some(id), _) => (id, "continue"),
                (_, Some(id)) => (id, "fork"),
                _ => unreachable!(),
            };
            let prompt = prompt.join(" ");
            // With a prompt, sending it is what continues it.
            let then = if prompt.is_empty() || then == "fork" { Some(then) } else { None };
            let body = OpenConversationRequest {
                id,
                then: then.map(str::to_owned),
                session,
                split: split.map(|p| p.0),
                from_pane: env_pane(),
                prompt: None,
            };
            let (opened, v) = call_raw::<ConversationOpen>(&sock, &(), &body)?;
            let block = opened.block;
            if let Some(e) = &opened.error {
                eprintln!("%{block}: {e}");
                return Ok(1);
            }
            if !prompt.is_empty() {
                let r = request(
                    &sock,
                    "POST",
                    &format!("/api/blocks/{block}/call/send"),
                    Some(&json!({ "text": prompt })),
                )?;
                if let Err(e) = r.json() {
                    eprintln!("%{block}: {e}");
                    return Ok(1);
                }
            }
            if json_out {
                print_json(&v);
            } else {
                println!("%{block}");
            }
            if wait && !prompt.is_empty() {
                let needs_input = needs_input(&sock, block)?;
                let text = request(&sock, "GET", &format!("/api/panes/{block}/capture"), None)?.ok()?.text()?;
                print!("{text}");
                return Ok(if needs_input { 2 } else { 0 });
            }
        }
        Args { chat: true, model, title, session, split, wait, prompt, .. } => {
            let mut config = json!({ "agent": "claude", "model": model, "title": title });
            if !REMOTE.load(std::sync::atomic::Ordering::Relaxed) {
                let dir = std::env::var("CLAUDE_CONFIG_DIR").ok().filter(|d| !d.is_empty());
                config["claude_config_dir"] = json!(dir.map(|d| absolute(&d)).transpose()?.unwrap_or_default());
            }
            let prompt = prompt.join(" ");
            if !prompt.is_empty() {
                config["prompt"] = json!(prompt);
            }
            if let Some(why) = adapter_missing(&sock, "claude") {
                eprintln!("{why}");
                return Ok(1);
            }
            let body = OpenRequest {
                kind: BlockType::Chat,
                config,
                split: split.map(|p| p.0),
                session,
                from_pane: std::env::var("ARUGULA_PANE").ok().and_then(|v| v.parse::<u32>().ok()),
                ..Default::default()
            };
            let (OpenResponse { block }, v) = request_as(&sock, "POST", "/api/blocks", &body)?.parse_raw()?;
            if json_out {
                print_json(&v);
            } else {
                println!("%{block}");
            }
            if wait && !prompt.is_empty() {
                needs_input(&sock, block)?;
                let text = request(&sock, "GET", &format!("/api/panes/{block}/capture"), None)?.ok()?.text()?;
                print!("{text}");
            }
        }
        Args {
            acp,
            recipe,
            codex,
            model,
            title,
            issue,
            take,
            mcp,
            allow,
            permission_mode,
            user_settings,
            chrome,
            vm,
            machine,
            cwd,
            session,
            split,
            wait,
            prompt,
            ..
        } => {
            let mut config = match &acp {
                Some(cmd) => json!({ "agent": "acp", "command": cmd }),
                _ if codex => json!({ "agent": "codex" }),
                _ => match &recipe {
                    Some(name) => json!({ "agent": "claude", "recipe": name }),
                    None => json!({ "agent": "claude" }),
                },
            };
            // A VM, or another daemon's machine, has none of this host's
            // directories.
            let here = !(vm || machine.is_some() || REMOTE.load(std::sync::atomic::Ordering::Relaxed));
            let cwd =
                if here { cwd.or_else(|| std::env::current_dir().ok().map(|d| d.display().to_string())) } else { cwd };
            config["cwd"] = json!(cwd);
            // #379: Claude Code logs in as whoever ran this, not as the
            // daemon's default login ("" says this has none).
            if here && !codex {
                let dir = std::env::var("CLAUDE_CONFIG_DIR").ok().filter(|d| !d.is_empty());
                config["claude_config_dir"] = json!(dir.map(|d| absolute(&d)).transpose()?.unwrap_or_default());
            }
            config["model"] = json!(model);
            config["title"] = json!(title);
            if let Some(issue) = issue {
                config["work"] = json!({ "issue": issue, "take": take });
            }
            if !mcp.is_empty() {
                config["mcp_servers"] = json!(mcp);
            }
            // #163: what it may do without a card.
            if !allow.is_empty() {
                config["allow"] = allow.iter().map(|t| json!({ "tool": t })).collect();
            }
            config["permission_mode"] = json!(permission_mode);
            if user_settings {
                config["user_settings"] = json!(true);
            }
            if chrome {
                config["chrome"] = json!(true);
            }
            let prompt = prompt.join(" ");
            if !prompt.is_empty() {
                config["prompt"] = json!(prompt);
            }
            // #335: Claude Code's or Codex's adapter isn't installed here:
            // say how, rather than make a block that can't start.
            if acp.is_none()
                && !vm
                && machine.is_none()
                && let Some(why) = adapter_missing(&sock, config["agent"].as_str().unwrap_or_default())
            {
                eprintln!("{why}");
                return Ok(1);
            }
            let host =
                machine.map(|h| h.trim_start_matches('m').parse::<u32>()).transpose().context("--machine: m<N>")?;
            let body = OpenRequest {
                kind: BlockType::Agent,
                config,
                vm,
                host,
                split: split.map(|p| p.0),
                session,
                from_pane: std::env::var("ARUGULA_PANE").ok().and_then(|v| v.parse::<u32>().ok()),
                ..Default::default()
            };
            let (OpenResponse { block }, v) = request_as(&sock, "POST", "/api/blocks", &body)?.parse_raw()?;
            if json_out {
                print_json(&v);
            } else {
                println!("%{block}");
            }
            if wait && !prompt.is_empty() {
                let needs_input = needs_input(&sock, block)?;
                let text = request(&sock, "GET", &format!("/api/panes/{block}/capture"), None)?.ok()?.text()?;
                print!("{text}");
                return Ok(if needs_input { 2 } else { 0 });
            }
        }
    }
    Ok(0)
}

/// Why an agent of `kind` can't start on this daemon, and how to fix it
/// (#335); `None` when it can, or the daemon doesn't say.
fn adapter_missing(sock: &crate::http::Target, kind: &str) -> Option<String> {
    let v = call::<AdaptersList>(sock, &(), &Empty {}).ok()?;
    let a = v.adapters.iter().find(|a| a["kind"] == kind)?;
    adapter_fix(a)
}

fn adapter_fix(a: &Value) -> Option<String> {
    let kind = a["kind"].as_str()?;
    let why = a["why"].as_str().map(str::to_owned).unwrap_or_else(|| format!("{kind}'s adapter can't start"));
    let npm = a["npm"].as_str().unwrap_or_default();
    match a["state"].as_str()? {
        "missing" => Some(format!(
            "{why}: agent blocks run it through it.\n`arugula setup {kind}` installs it (or: {npm}); then run this again."
        )),
        "no_node" => Some(format!(
            "{why}.\nInstall Node (`mise use -g node@22`, or nodejs.org), then `arugula setup {kind}` (or: {npm})."
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn a_missing_adapter_says_how() {
        let a = json!({
            "kind": "claude",
            "state": "missing",
            "why": "Claude Code's adapter isn't installed",
            "npm": "npm install --prefix ~/.local/share/arugula/agents/claude p@1",
        });
        let said = super::adapter_fix(&a).unwrap();
        assert!(said.starts_with("Claude Code's adapter isn't installed"), "{said}");
        assert!(said.contains("`arugula setup claude`") && said.contains("npm install --prefix"), "{said}");
        let node =
            json!({ "kind": "codex", "state": "no_node", "why": "Codex's adapter needs Node 20+", "npm": "npm i" });
        assert!(super::adapter_fix(&node).unwrap().contains("mise use -g node@22"));
        assert!(super::adapter_fix(&json!({ "kind": "claude", "state": "installed" })).is_none());
    }
}
