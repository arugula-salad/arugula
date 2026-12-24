//! MCP servers that want a sign-in (Arugula #2392). An agent block runs
//! Claude Code over ACP, which has no `/mcp` screen, so a server that needs
//! OAuth couldn't be signed in to from the block.
//!
//! **What it needs.** Claude Code says each server's status in its
//! `system/init` message, at the start of every turn (the first turn's list
//! is empty: its servers are still connecting). claude-agent-acp forwards
//! that message as a `_claude/sdkMessage` notification when the session's
//! `_meta.claudeCode.emitRawSDKMessages` asks for it ([`ask_for_init`]);
//! nothing else in ACP says it. Only the servers' list is kept
//! ([`trimmed`]), in the log too.
//!
//! **Signing in.** claude-agent-acp runs Claude Code's MCP OAuth for the
//! servers a session is opened with (`mcpServers`): for one that needs it,
//! it sends a URL elicitation ("Authenticate with MCP server NAME",
//! `elicitationId` `mcp-oauth-…`) and completes it once the server
//! connects. It has no call to start that for a server from your own
//! settings. So Sign in reopens the session (`session/resume`, between
//! turns) with that server's config, read from Claude Code's
//! ([`config`]), added: the adapter rebuilds its query on the same
//! conversation and starts the server's OAuth. Claude Code's callback
//! listens on localhost on this machine, so the page has to be finished in
//! a browser here. A claude.ai connector (`source` `claudeai`) signs in on
//! claude.ai, which the block links to.
//!
//! **Hidden, and needed (Arugula #2414).** A person hides servers they
//! won't sign in to: by name, for every block on this machine, kept across
//! restarts ([`hidden`]). One the agent asks to sign in to (it calls the
//! stub tool Claude Code gives it for each server that needs a sign-in,
//! [`stub_server`]) shows anyway.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::{Value, json};

/// The extension notification claude-agent-acp forwards SDK messages in.
pub const SDK_MESSAGE: &str = "_claude/sdkMessage";

/// Where a claude.ai connector is signed in to.
pub const CLAUDE_AI_CONNECTORS: &str = "https://claude.ai/settings/connectors";

/// The `elicitationId` prefix of claude-agent-acp's MCP OAuth links.
const OAUTH_ELICITATION: &str = "mcp-oauth-";
/// Its message, before the server's name.
const OAUTH_MESSAGE: &str = "Authenticate with MCP server ";

/// One MCP server as Claude Code's `system/init` lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Server {
    pub name: String,
    /// `connected`, `failed`, `needs-auth`, `pending` or `disabled`.
    pub status: String,
    /// Where it's configured: `user`, `project`, `local`, `claudeai`,
    /// `dynamic` (the session's own) … Absent from older Claude Codes.
    pub source: Option<String>,
}

/// Ask claude-agent-acp for Claude Code's `system/init` messages, on a
/// session's `_meta`.
pub fn ask_for_init(meta: &mut Value) {
    if !meta.is_object() {
        *meta = json!({});
    }
    if !meta["claudeCode"].is_object() {
        meta["claudeCode"] = json!({});
    }
    meta["claudeCode"]["emitRawSDKMessages"] = json!([{ "type": "system", "subtype": "init" }]);
}

/// A forwarded SDK message with only what the block reads of it: an
/// init's servers. The rest (its tools, commands, plugins) is large, and
/// comes every turn.
pub fn trimmed(m: &Value) -> Option<Value> {
    if m["method"] != SDK_MESSAGE {
        return None;
    }
    let msg = &m["params"]["message"];
    let keep = if msg["type"] == "system" && msg["subtype"] == "init" {
        json!({ "type": "system", "subtype": "init", "mcp_servers": msg["mcp_servers"] })
    } else {
        json!({ "type": msg["type"], "subtype": msg["subtype"] })
    };
    Some(json!({
        "jsonrpc": "2.0",
        "method": SDK_MESSAGE,
        "params": { "sessionId": m["params"]["sessionId"], "message": keep },
    }))
}

/// The servers an init lists, if it's one with any (the first turn's says
/// none while they connect).
pub fn servers_of(m: &Value) -> Option<Vec<Server>> {
    let msg = &m["params"]["message"];
    if msg["type"] != "system" || msg["subtype"] != "init" {
        return None;
    }
    let list: Vec<Server> = msg["mcp_servers"]
        .as_array()?
        .iter()
        .filter_map(|s| {
            Some(Server {
                name: s["name"].as_str()?.to_owned(),
                status: s["status"].as_str().unwrap_or_default().to_owned(),
                source: s["source"].as_str().map(str::to_owned),
            })
        })
        .collect();
    (!list.is_empty()).then_some(list)
}

/// The server a URL elicitation signs in to, if it's claude-agent-acp's
/// MCP OAuth.
pub fn oauth_server<'a>(elicitation_id: Option<&str>, message: &'a str) -> Option<&'a str> {
    elicitation_id.filter(|id| id.starts_with(OAUTH_ELICITATION))?;
    message.strip_prefix(OAUTH_MESSAGE).map(str::trim).filter(|n| !n.is_empty())
}

/// The name Claude Code gives a server in its tools' names, `mcp__NAME__…`.
pub fn tool_name(server: &str) -> String {
    let t: String =
        server.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    if !server.starts_with("claude.ai ") {
        return t;
    }
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    out.trim_matches('_').to_owned()
}

/// The server (as [`tool_name`] has it) a tool call is Claude Code's
/// sign-in stub for: `mcp__NAME__authenticate`, or its
/// `complete_authentication`. It gives the agent one for each server that
/// needs a sign-in, so a call to it is the agent needing that server.
pub fn stub_server(tool: &str) -> Option<&str> {
    let rest = tool.strip_prefix("mcp__")?;
    rest.strip_suffix("__authenticate")
        .or_else(|| rest.strip_suffix("__complete_authentication"))
        .filter(|n| !n.is_empty())
}

/// Where the hidden servers are kept, in the daemon's state dir.
const HIDDEN_FILE: &str = "mcp-hidden.json";

/// The hidden servers as last read or written, by their file: every block
/// reads them each time it says its state.
static HIDDEN: Mutex<Option<(PathBuf, BTreeSet<String>)>> = Mutex::new(None);

/// The servers hidden from the blocks' strips on this machine, by name.
pub fn hidden(state_dir: &Path) -> BTreeSet<String> {
    let file = state_dir.join(HIDDEN_FILE);
    let mut g = HIDDEN.lock().unwrap();
    if let Some((f, set)) = g.as_ref()
        && *f == file
    {
        return set.clone();
    }
    let set: BTreeSet<String> =
        std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    *g = Some((file, set.clone()));
    set
}

/// Keep `set` as the hidden servers.
pub fn set_hidden(state_dir: &Path, set: BTreeSet<String>) -> Result<(), String> {
    let file = state_dir.join(HIDDEN_FILE);
    let tmp = state_dir.join(format!("{HIDDEN_FILE}.tmp"));
    let body = serde_json::to_vec(&set).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, body)
        .and_then(|()| std::fs::rename(&tmp, &file))
        .map_err(|e| format!("couldn't keep the hidden servers: {e}"))?;
    *HIDDEN.lock().unwrap() = Some((file, set));
    Ok(())
}

/// Claude Code's `.claude.json`: in `CLAUDE_CONFIG_DIR` when the agent has
/// one, else in the home directory.
pub fn config_file(home: &Path, config_dir: Option<&str>) -> PathBuf {
    match config_dir.filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d).join(".claude.json"),
        None => home.join(".claude.json"),
    }
}

/// `name`'s config from Claude Code's settings, as ACP's `McpServer`: the
/// scope `source` names (`user`, `local`, `project`), else the first that
/// has it, as Claude Code looks them up (local, project, user). Only a
/// server over HTTP or SSE signs in with OAuth.
pub fn config(file: &Path, cwd: Option<&str>, name: &str, source: Option<&str>) -> Result<Value, String> {
    let read = |p: &Path| -> Value {
        std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
    };
    let user = read(file);
    let project = cwd.map(|c| project_file(Path::new(c))).map(|p| read(&p)).unwrap_or(Value::Null);
    let local = cwd.map(|c| user["projects"][c]["mcpServers"][name].clone()).unwrap_or(Value::Null);
    let scopes = [
        ("local", local),
        ("project", project["mcpServers"][name].clone()),
        ("user", user["mcpServers"][name].clone()),
    ];
    let found = scopes
        .iter()
        .find(|(scope, c)| c.is_object() && source == Some(*scope))
        .or_else(|| scopes.iter().find(|(_, c)| c.is_object()))
        .map(|(_, c)| c);
    let Some(c) = found else {
        return Err(format!("{name} isn't in Claude Code's settings here (.claude.json or .mcp.json)"));
    };
    let kind = c["type"].as_str().unwrap_or(if c["url"].is_string() { "http" } else { "stdio" });
    let Some(url) = c["url"].as_str().filter(|_| matches!(kind, "http" | "sse")) else {
        return Err(format!("{name} isn't a server over HTTP, so it has no sign-in"));
    };
    let headers: Vec<Value> = c["headers"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| json!({ "name": k, "value": v.as_str().unwrap_or_default() }))
        .collect();
    Ok(json!({ "type": kind, "name": name, "url": url, "headers": headers }))
}

/// The nearest `.mcp.json` from `dir` up, as Claude Code finds a project's.
fn project_file(dir: &Path) -> PathBuf {
    dir.ancestors().map(|d| d.join(".mcp.json")).find(|p| p.is_file()).unwrap_or_else(|| dir.join(".mcp.json"))
}

/// The values a server's config carries (its headers'), kept out of the
/// block's log.
pub fn secrets_of(server: &Value) -> impl Iterator<Item = String> + '_ {
    server["headers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| h["value"].as_str())
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_init_is_trimmed_to_its_servers() {
        let m = json!({ "jsonrpc": "2.0", "method": SDK_MESSAGE, "params": { "sessionId": "s", "message": {
            "type": "system", "subtype": "init", "tools": ["Bash"], "slash_commands": ["x"],
            "mcp_servers": [{ "name": "vanta", "status": "needs-auth", "source": "user" }],
        } } });
        let t = trimmed(&m).unwrap();
        assert!(t["params"]["message"].get("tools").is_none());
        let s = servers_of(&t).unwrap();
        assert_eq!(s, vec![Server { name: "vanta".into(), status: "needs-auth".into(), source: Some("user".into()) }]);
        // The first turn's, before its servers have connected, says nothing.
        let empty = json!({ "params": { "message": { "type": "system", "subtype": "init", "mcp_servers": [] } } });
        assert_eq!(servers_of(&empty), None);
    }

    #[test]
    fn the_oauth_link_names_its_server() {
        let m = "Authenticate with MCP server vanta";
        assert_eq!(oauth_server(Some("mcp-oauth-1f"), m), Some("vanta"));
        assert_eq!(oauth_server(Some("signin-1"), m), None);
        assert_eq!(oauth_server(None, m), None);
    }

    #[test]
    fn the_sign_in_stub_names_its_server_as_its_tools_do() {
        assert_eq!(tool_name("vanta"), "vanta");
        assert_eq!(tool_name("my server.v2"), "my_server_v2");
        assert_eq!(tool_name("claude.ai Google Docs and Sheets"), "claude_ai_Google_Docs_and_Sheets");
        assert_eq!(tool_name("claude.ai monday.com"), "claude_ai_monday_com");
        assert_eq!(stub_server("mcp__claude_ai_Gmail__authenticate"), Some("claude_ai_Gmail"));
        assert_eq!(stub_server("mcp__vanta__complete_authentication"), Some("vanta"));
        assert_eq!(stub_server("mcp__vanta__list_tests"), None);
        assert_eq!(stub_server("Bash"), None);
    }

    #[test]
    fn hidden_servers_are_kept() {
        let d = std::env::temp_dir().join(format!("arugula-mcp-hidden-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(hidden(&d).is_empty());
        set_hidden(&d, ["vanta".to_owned()].into()).unwrap();
        assert_eq!(hidden(&d), ["vanta".to_owned()].into());
        // Read again from the file, as after a restart.
        *HIDDEN.lock().unwrap() = None;
        assert_eq!(hidden(&d), ["vanta".to_owned()].into());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_server_is_found_in_the_scope_it_came_from() {
        let d = std::env::temp_dir().join(format!("arugula-mcp-auth-{}", std::process::id()));
        let cwd = d.join("repo");
        std::fs::create_dir_all(&cwd).unwrap();
        let file = d.join(".claude.json");
        let cwd_s = cwd.display().to_string();
        std::fs::write(
            &file,
            json!({
                "mcpServers": { "vanta": { "type": "http", "url": "https://user.example/mcp", "headers": { "X-K": "v" } } },
                "projects": { cwd_s.clone(): { "mcpServers": { "vanta": { "type": "http", "url": "https://local.example/mcp" } } } },
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(cwd.join(".mcp.json"), json!({ "mcpServers": { "tool": { "command": "x" } } }).to_string())
            .unwrap();
        let user = config(&file, Some(&cwd_s), "vanta", Some("user")).unwrap();
        assert_eq!(
            user,
            json!({ "type": "http", "name": "vanta", "url": "https://user.example/mcp", "headers": [{ "name": "X-K", "value": "v" }] })
        );
        assert_eq!(secrets_of(&user).collect::<Vec<_>>(), vec!["v".to_owned()]);
        let local = config(&file, Some(&cwd_s), "vanta", None).unwrap();
        assert_eq!(local["url"], "https://local.example/mcp");
        assert!(config(&file, Some(&cwd_s), "tool", None).unwrap_err().contains("isn't a server over HTTP"));
        assert!(config(&file, Some(&cwd_s), "nope", None).unwrap_err().contains("isn't in Claude Code's settings"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
