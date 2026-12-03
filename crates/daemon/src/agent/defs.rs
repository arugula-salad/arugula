//! Agent definitions: which ACP agent server a block runs, as a command line
//! plus a few defaults.
//!
//! - **claude**: Claude Code through `claude-agent-acp` (pinned 0.85.0:
//!   0.81.2, Managoat's pin, asks AskUserQuestion and MCP forms too, but its
//!   Claude Code refuses MCP servers' sign-in links), with no settings
//!   sources so your own hooks don't fire inside the block.
//! - **codex**: `codex-acp` against the installed `codex`.
//! - **managoat** (`fountain` before the rename, still read): a Managoat
//!   conversation from before daemon-side Managoat was removed. Only
//!   restored, archived: never started. To run `managoat acp` by hand, use
//!   `acp` with that command.
//! - **acp**: any other ACP agent server, by its command line.
//!
//! The npm adapters are looked for in `~/.local/share/arugula/agents/`
//! (`npm install --prefix …/claude` the pin below: see `adapters.rs`), then
//! on `PATH`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The adapters' npm pins. docs.arugula.io's quickstart shows the install
/// commands with these; arugula-salad/site checks them daily.
pub const CLAUDE_ACP: &str = "@agentclientprotocol/claude-agent-acp@0.85.0";
pub const CODEX_ACP: &str = "@agentclientprotocol/codex-acp@2.1.0";

pub use crate::agentenv::CLAUDE_CONFIG_DIR;

/// #379: which login a Claude Code with this environment uses, said when a
/// turn fails on authentication, with how to log in to that one. Names
/// only: never a credential's value.
pub fn login_hint(env: &[(String, String)]) -> String {
    let get = |k: &str| env.iter().rev().find(|(e, _)| e == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
    let key =
        ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"].into_iter().find(|k| get(k).is_some());
    let mut out = match get(CLAUDE_CONFIG_DIR) {
        Some(dir) => format!(
            "It used the login in CLAUDE_CONFIG_DIR={dir}: to log in to that one, run `CLAUDE_CONFIG_DIR={dir} claude`, then /login."
        ),
        // #520: a stranger never set CLAUDE_CONFIG_DIR, so the plain command.
        None => "It used Claude Code's default login: to log in, run `claude`, then /login.".into(),
    };
    if let Some(k) = key {
        out.push_str(&format!(" Its environment also has {k}, which Claude Code may use instead."));
    }
    out
}

/// #1821: the credential a local Claude Code agent signs in with, said
/// where its block starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Credential {
    /// Its Claude login (`/login`, or `CLAUDE_CODE_OAUTH_TOKEN`).
    Login,
    /// `ANTHROPIC_API_KEY` (or a gateway's `ANTHROPIC_AUTH_TOKEN`).
    ApiKey,
}

impl Credential {
    pub fn as_str(self) -> &'static str {
        match self {
            Credential::Login => "Claude login",
            Credential::ApiKey => "API key",
        }
    }
}

/// #1821: what Claude Code keeps of its login in its config directory.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ClaudeLogin {
    /// Logged in: `/login`'s account, its `.credentials.json`, or a
    /// `CLAUDE_CODE_OAUTH_TOKEN`.
    pub logged_in: bool,
    /// API keys a person chose over the login in interactive Claude Code
    /// ("Do you want to use this API key?"), as it keeps them: their last
    /// 20 characters.
    pub approved: Vec<String>,
}

impl ClaudeLogin {
    /// Read from `config_dir` (`CLAUDE_CONFIG_DIR`) or `~/.claude` and
    /// `~/.claude.json`, as Claude Code does. The macOS keychain isn't
    /// asked: `/login` also writes its account to the config file.
    pub fn read(home: &Path, config_dir: Option<&str>, oauth_token: bool) -> Self {
        let (dir, config) = match config_dir.filter(|d| !d.is_empty()) {
            Some(d) => (PathBuf::from(d), PathBuf::from(d).join(".claude.json")),
            None => (home.join(".claude"), home.join(".claude.json")),
        };
        let config: Value =
            std::fs::read(&config).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        let credentials = std::fs::metadata(dir.join(".credentials.json")).is_ok_and(|m| m.len() > 0);
        Self {
            logged_in: oauth_token || credentials || config["oauthAccount"].is_object(),
            approved: config["customApiKeyResponses"]["approved"]
                .as_array()
                .map(|a| a.iter().filter_map(|k| k.as_str().map(str::to_owned)).collect())
                .unwrap_or_default(),
        }
    }
}

/// #1821: which credential a local Claude Code agent uses, and whether its
/// `ANTHROPIC_API_KEY` is taken out of its environment. As interactive
/// Claude Code picks: a key in the environment is used without asking only
/// where there's no login, or where the person chose that key over their
/// login there. An agent can't ask, and in its SDK mode Claude Code takes
/// any key it's given, so a key exported for something else (in `.zshrc`)
/// would bill the API instead of the login. `ANTHROPIC_AUTH_TOKEN` (a
/// gateway's) is kept: Claude Code uses it over a login without asking.
pub fn claude_credential(api_key: Option<&str>, auth_token: bool, login: &ClaudeLogin) -> (Credential, bool) {
    let key = api_key.filter(|k| !k.is_empty());
    let chosen = |k: &str| {
        let tail = k.char_indices().rev().nth(19).map_or(k, |(i, _)| &k[i..]);
        login.approved.iter().any(|a| a == tail)
    };
    let drop = key.is_some_and(|k| login.logged_in && !chosen(k));
    let keyed = (key.is_some() && !drop) || auth_token;
    (if keyed { Credential::ApiKey } else { Credential::Login }, drop)
}

/// The parent Claude Code session's variables, which would make the
/// adapter's Claude Code think it is nested inside another one.
pub const CLAUDE_ENV_REMOVE: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_PID",
    "CLAUDE_EFFORT",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SSE_PORT",
    "AI_AGENT",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Claude,
    Codex,
    /// A Managoat conversation, removed with daemon-side Managoat: a saved
    /// one (`managoat`, or `fountain` before the rename) restores archived,
    /// and a new one is refused ([`CLOUD_MIGRATION`]).
    #[serde(rename = "managoat", alias = "fountain")]
    Managoat,
    /// Any ACP agent server, by `command`.
    Acp,
}

/// What a block runs and how it starts a session: everything here is in
/// `layout.json`, so nothing secret goes in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Def {
    #[serde(default)]
    pub agent: Kind,
    /// The command line, for `acp` (and to override the others').
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub command: Vec<String>,
    /// Managoat: the agent's name, for an archived block's title. Saved as
    /// `managoat_agent`; `fountain_agent` is still read.
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "managoat_agent", alias = "fountain_agent")]
    pub managoat_agent: Option<String>,
    /// A model to switch to after the session starts (`haiku`, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// M44's Managoat agent worn here, retired on 2026-10-15 (#942): only
    /// read, and kept, so a block saved wearing one comes back saying why it
    /// won't start ([`AS_MANAGOAT_GONE`]) and never starts as a plain
    /// Claude Code. A new block with it is refused.
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "as_fountain")]
    pub as_managoat: Option<String>,
    /// M76: Claude Code as a recipe, a Claude Code subagent file by its name
    /// (in the block's project's `.claude/agents/`, then the user's). Read
    /// again each time it's put on: the file is the recipe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<String>,
    /// #163: the permission mode to put the session in once it's open
    /// (`acceptEdits`, `auto`, …), by the agent's `session/set_mode`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<String>,
    /// #163: Claude Code with your settings (allow and deny lists, default
    /// mode, `CLAUDE.md`) but none of their hooks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub user_settings: bool,
    /// Arugula #1854: Claude Code with Claude in Chrome (`--chrome`), its
    /// `mcp__claude-in-chrome__*` tools working in the person's own Chrome
    /// here. A session started by the SDK never turns it on by itself,
    /// whatever the person's "enabled by default" says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chrome: bool,
    /// #379: the `CLAUDE_CONFIG_DIR` of whoever started it (the CLI's, the
    /// MCP bridge's, the pane's), so its Claude Code uses their login, not
    /// the daemon's default one. A path, not a credential: it's kept, and
    /// a restarted daemon starts the adapter with it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_config_dir: Option<String>,
    /// A chat block's session ([`chat_meta`]): no tools, no MCP, no
    /// settings, and a system prompt for a conversation. Set by the chat
    /// kind only; an agent block refuses it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chat: bool,
}

/// How to start the agent server.
#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub argv: Vec<String>,
    /// Added to the environment.
    pub env: Vec<(String, String)>,
    /// Taken out of it.
    pub remove: Vec<String>,
    /// `session/new`'s `_meta`.
    pub meta: Value,
    /// In a VM: the npm package to install there first, if any.
    pub npm: Option<&'static str>,
}

/// Where Arugula keeps agent adapters on this host: under
/// `~/.local/share/arugula`, moved there from `~/.local/share/illogical` on
/// a machine that installed them before the rename.
pub fn agents_dir(home: &Path) -> PathBuf {
    std::env::var_os("ARUGULA_AGENTS_DIR").map(PathBuf::from).unwrap_or_else(|| {
        arugula_proto::dirs::named_in(&home.join(".local/share"), "arugula", "illogical").join("agents")
    })
}

/// `name` from our agents directory if it's installed there, else `name`
/// (found on PATH). Windows: npm's `.cmd` shim (#1175).
fn adapter(home: &Path, dir: &str, name: &str) -> String {
    let bin = agents_dir(home).join(dir).join("node_modules").join(".bin");
    arugula_proto::exe::Exe::here().in_dir(&bin, name).map_or_else(|| name.to_owned(), |p| p.display().to_string())
}

/// The `codex` this machine has, for the adapter's `CODEX_PATH`: ours in
/// `~/.local/bin`, else the first on `path`. None when there isn't one: a
/// bare `CODEX_PATH=codex` that finds nothing kills the adapter with Node's
/// unhandled `spawn codex ENOENT` (#1447), where unset it runs the copy it
/// installed with.
fn installed(home: &Path, name: &str, path: &str) -> Option<String> {
    let x = arugula_proto::exe::Exe::here();
    x.in_dir(&home.join(".local").join("bin"), name).or_else(|| x.find(name, path)).map(|p| p.display().to_string())
}

/// Why a Managoat block doesn't start: daemon-side Managoat was removed.
/// Agents here drive Cloud workspaces with the MCP cloud tools (#1094).
pub const CLOUD_MIGRATION: &str = "Direct Managoat execution is retired. Agents in the cloud run on Cloud workspaces in your Arugula projects: open them on your machines page, or, as an agent, with Arugula's cloud tools (list kind cloud_workspaces, then cloud kind open_tab). Saved local transcripts remain readable.";

/// Why a block can't wear a Managoat agent here (M44's `as_fountain`).
pub const AS_MANAGOAT_GONE: &str = "wearing a Managoat agent here (as_fountain) was retired on 2026-10-15: \
run a recipe (.claude/agents/NAME.md) here, or a cloud agent from your Arugula account";

impl Def {
    /// Whether it wears something before it starts: a recipe (M76), or a
    /// Managoat agent (M44, retired: putting it on fails, saying so).
    pub fn wears(&self) -> bool {
        self.as_managoat.is_some() || self.recipe.is_some()
    }

    pub fn label(&self) -> String {
        match self.agent {
            Kind::Claude if self.chat => "Claude".into(),
            Kind::Claude => match self.as_managoat.as_ref().or(self.recipe.as_ref()) {
                Some(a) => format!("Claude Code as {a}"),
                None => "Claude Code".into(),
            },
            Kind::Codex => "Codex".into(),
            Kind::Managoat => format!("Managoat {}", self.managoat_agent.as_deref().unwrap_or("agent")),
            Kind::Acp => self.command.first().map(|c| c.rsplit('/').next().unwrap_or(c).to_owned()).unwrap_or_default(),
        }
    }

    pub fn check(&self) -> Result<(), String> {
        match self.agent {
            Kind::Managoat => Err(CLOUD_MIGRATION.into()),
            Kind::Acp if self.command.is_empty() => Err("an ACP agent block needs a command".into()),
            _ if !crate::lab_flags::BUILT && self.recipe.is_some() => Err(crate::lab_flags::not_built("Agent recipes")),
            _ if self.recipe.is_some() && self.agent != Kind::Claude => {
                Err("only Claude Code runs a recipe (agent: claude)".into())
            }
            _ if self.recipe.as_deref().is_some_and(|a| a.trim().is_empty()) => {
                Err("recipe needs the agent's name (its .claude/agents file)".into())
            }
            _ if self.user_settings && self.agent != Kind::Claude => {
                Err("user_settings is Claude Code's (agent: claude)".into())
            }
            _ if self.chrome && self.agent != Kind::Claude => Err(CHROME_CLAUDE_ONLY.into()),
            // Codex has no switch that turns every tool off: its shell
            // goes with `features.shell_tool`, but apply_patch, code mode's
            // exec and its subagents stay (codex-acp 2.1.0, codex 0.155).
            _ if self.chat && self.agent != Kind::Claude => Err(CHAT_CLAUDE_ONLY.into()),
            _ if self.chat
                && (self.recipe.is_some() || self.user_settings || self.chrome || !self.command.is_empty()) =>
            {
                Err("a chat runs plain Claude Code: no recipe, settings, browser or command".into())
            }
            Kind::Codex if self.claude_config_dir.is_some() => {
                Err("claude_config_dir is Claude Code's (agent: claude, or acp running its adapter)".into())
            }
            _ => Ok(()),
        }
    }

    /// The command and environment, on this host (`vm` false) or in a VM.
    pub fn launch(&self, home: &Path, vm: bool) -> Result<Launch, String> {
        self.check()?;
        let mut l = Launch { argv: vec![], env: vec![], remove: vec![], meta: json!({}), npm: None };
        match self.agent {
            Kind::Claude => {
                l.argv = if vm {
                    vec!["claude-agent-acp".into()]
                } else {
                    vec![adapter(home, "claude", "claude-agent-acp")]
                };
                l.remove = CLAUDE_ENV_REMOVE.iter().map(|s| s.to_string()).collect();
                // Without this, your Claude Code settings and hooks (M3's
                // attention hooks too) fire inside the block.
                l.meta = if self.chat {
                    chat_meta()
                } else if self.user_settings {
                    user_settings_meta()
                } else {
                    json!({ "claudeCode": { "options": { "settingSources": [] } } })
                };
                if self.chrome {
                    if vm {
                        return Err(CHROME_NOT_IN_VM.into());
                    }
                    // A bare `--chrome` (the SDK passes a null value as a
                    // flag on its own).
                    l.meta["claudeCode"]["options"]["extraArgs"]["chrome"] = Value::Null;
                }
                l.npm = Some(CLAUDE_ACP);
            }
            Kind::Codex => {
                l.argv = if vm { vec!["codex-acp".into()] } else { vec![adapter(home, "codex", "codex-acp")] };
                if !vm && let Some(codex) = installed(home, "codex", &std::env::var("PATH").unwrap_or_default()) {
                    l.env.push(("CODEX_PATH".into(), codex));
                }
                l.npm = Some(CODEX_ACP);
            }
            // `check` refused it.
            Kind::Managoat => return Err(CLOUD_MIGRATION.into()),
            Kind::Acp => l.argv = self.command.clone(),
        }
        if !self.command.is_empty() {
            l.argv = self.command.clone();
        }
        // #379: a VM's Claude Code logs in with the token it's given, not
        // with a directory of this host's.
        if let Some(dir) = self.claude_config_dir.as_ref().filter(|d| !vm && !d.is_empty()) {
            l.env.push((CLAUDE_CONFIG_DIR.into(), dir.clone()));
        }
        Ok(l)
    }
}

/// Why only Claude Code gets a browser (Arugula #1854).
pub const CHROME_CLAUDE_ONLY: &str = "chrome is Claude Code's Claude in Chrome (agent: claude)";

/// Why an agent on a VM gets no browser: Claude in Chrome drives the Chrome
/// of the machine it runs on, and a VM has none of the person's.
pub const CHROME_NOT_IN_VM: &str = "chrome drives this machine's Chrome: an agent on a VM has no browser";

/// Why a chat isn't Codex (or another ACP agent): only Claude Code's
/// adapter runs a session with every tool off.
pub const CHAT_CLAUDE_ONLY: &str =
    "a chat runs Claude Code (agent: claude): Codex has no way to turn all of its tools off";

/// What a chat's model is told it is: a conversation, not a coding agent.
pub const CHAT_SYSTEM: &str = "You are Claude, a helpful assistant, in a conversation with a person. \
You have no tools, files or shell here: answer from what you know and what they share with you \
(text, images and files they attach). Use Markdown where it helps.";

/// A chat's `_meta`: Claude Code with no tools at all (`tools: []`, which
/// takes AskUserQuestion and its subagents too), no settings sources (so no
/// hooks, `CLAUDE.md` or permission rules), only the MCP servers the
/// session names, which for a chat is none (`--strict-mcp-config`: not the
/// account's claude.ai connectors either), and a system prompt of its own
/// in place of Claude Code's.
pub fn chat_meta() -> Value {
    json!({
        "systemPrompt": CHAT_SYSTEM,
        "claudeCode": { "options": {
            "settingSources": [],
            "tools": [],
            "extraArgs": { "strict-mcp-config": "" },
        } },
    })
}

/// Claude's `_meta` with your settings, skills and `CLAUDE.md` but every
/// hook off (S20 Q3: `project` is what loads `CLAUDE.md`, and it brings the
/// project's hooks): an opened conversation's (M33), or a block's that asked
/// for them (#163).
pub fn user_settings_meta() -> Value {
    json!({ "claudeCode": { "options": {
        "settingSources": ["user", "project", "local"],
        "settings": { "disableAllHooks": true },
    } } })
}

/// A worn recipe (M76; M44 wore Managoat agents this way) on Claude's
/// `session/new` `_meta`: its system prompt appended, its skills as a local
/// plugin, its model. The
/// rest stays, `settingSources: []` above all (without it the user's own
/// hooks fire inside the block, S24).
#[cfg(feature = "labs")]
pub fn wear_meta(meta: &mut Value, system: &str, plugin: &Path, model: Option<&str>) {
    if !meta.is_object() {
        *meta = json!({});
    }
    meta["systemPrompt"] = json!({ "append": system });
    if !meta["claudeCode"].is_object() {
        meta["claudeCode"] = json!({});
    }
    if !meta["claudeCode"]["options"].is_object() {
        meta["claudeCode"]["options"] = json!({});
    }
    let o = &mut meta["claudeCode"]["options"];
    o["plugins"] = json!([{ "type": "local", "path": plugin.display().to_string() }]);
    if let Some(m) = model {
        o["model"] = json!(m);
    }
    if o.get("settingSources").is_none() {
        o["settingSources"] = json!([]);
    }
}

/// Split a command line on whitespace, honouring simple quotes.
pub fn split_command(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Adapters installed before the rename are used where they are.
    #[test]
    fn adapters_from_before_the_rename_are_moved() {
        if std::env::var_os("ARUGULA_AGENTS_DIR").is_some() {
            return;
        }
        let home = std::env::temp_dir().join(format!("arugula-agents-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(agents_dir(&home), home.join(".local/share/arugula/agents"));
        std::fs::create_dir_all(home.join(".local/share/illogical/agents/claude")).unwrap();
        assert_eq!(agents_dir(&home), home.join(".local/share/arugula/agents"));
        assert!(home.join(".local/share/arugula/agents/claude").is_dir());
        // Still found through the old path, where that's a link (Unix).
        #[cfg(unix)]
        assert!(home.join(".local/share/illogical/agents/claude").is_dir());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn launches() {
        let home = Path::new("/nonexistent-home");
        let claude = Def::default().launch(home, false).unwrap();
        assert_eq!(claude.argv, vec!["claude-agent-acp"]);
        assert_eq!(claude.meta["claudeCode"]["options"]["settingSources"], json!([]));
        assert!(claude.remove.iter().any(|r| r == "CLAUDECODE"));
        // #163: your settings, never your hooks.
        let mine = Def { user_settings: true, ..Default::default() }.launch(home, false).unwrap();
        assert_eq!(mine.meta["claudeCode"]["options"]["settingSources"], json!(["user", "project", "local"]));
        assert_eq!(mine.meta["claudeCode"]["options"]["settings"]["disableAllHooks"], json!(true));
        assert!(Def { agent: Kind::Codex, user_settings: true, ..Default::default() }.launch(home, false).is_err());
        // Arugula #1854: a browser only when asked, as a bare `--chrome`,
        // with or without your settings; never on a VM, Codex or a chat.
        assert!(claude.meta["claudeCode"]["options"].get("extraArgs").is_none());
        let chrome = Def { chrome: true, ..Default::default() }.launch(home, false).unwrap();
        assert_eq!(chrome.meta["claudeCode"]["options"]["extraArgs"], json!({ "chrome": null }));
        assert_eq!(chrome.meta["claudeCode"]["options"]["settingSources"], json!([]));
        let both = Def { chrome: true, user_settings: true, ..Default::default() }.launch(home, false).unwrap();
        assert_eq!(both.meta["claudeCode"]["options"]["extraArgs"], json!({ "chrome": null }));
        assert_eq!(both.meta["claudeCode"]["options"]["settings"]["disableAllHooks"], json!(true));
        assert_eq!(Def { chrome: true, ..Default::default() }.launch(home, true).unwrap_err(), CHROME_NOT_IN_VM);
        assert_eq!(
            Def { agent: Kind::Codex, chrome: true, ..Default::default() }.launch(home, false).unwrap_err(),
            CHROME_CLAUDE_ONLY
        );
        assert!(Def { chat: true, chrome: true, ..Default::default() }.check().is_err());

        // Daemon-side Managoat was removed: a Managoat block never starts.
        // Running `managoat acp` by hand is an `acp` block like any other.
        let f = Def { agent: Kind::Managoat, managoat_agent: Some("arena".into()), ..Default::default() };
        assert_eq!(f.launch(home, false).unwrap_err(), CLOUD_MIGRATION);
        assert_eq!(f.check().unwrap_err(), CLOUD_MIGRATION);
        let acp = Def { agent: Kind::Acp, command: split_command("managoat acp --agent arena"), ..Default::default() };
        assert_eq!(acp.launch(home, false).unwrap().argv, split_command("managoat acp --agent arena"));
    }

    /// #1447: `CODEX_PATH` names a `codex` that's there, or isn't set (the
    /// adapter then runs the one it installed with). A name that finds
    /// nothing killed it with `spawn codex ENOENT`.
    #[cfg(unix)]
    #[test]
    fn codex_path_is_a_codex_that_exists() {
        use std::os::unix::fs::PermissionsExt;

        let d = std::env::temp_dir().join(format!("arugula-codex-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (home, onpath) = (d.join("home"), d.join("onpath"));
        std::fs::create_dir_all(home.join(".local/bin")).unwrap();
        std::fs::create_dir_all(&onpath).unwrap();
        let make = |p: PathBuf| {
            std::fs::write(&p, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let path = format!("{}:{}", d.join("nothing").display(), onpath.display());
        assert_eq!(installed(&home, "codex", &path), None);
        make(onpath.join("codex"));
        assert_eq!(installed(&home, "codex", &path), Some(onpath.join("codex").display().to_string()));
        make(home.join(".local/bin/codex"));
        assert_eq!(installed(&home, "codex", &path), Some(home.join(".local/bin/codex").display().to_string()));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A block saved as `agent: fountain` (its name before the rename to
    /// Managoat) with `fountain_agent` still parses, so it comes back
    /// archived, and is saved again under the newer names.
    #[test]
    fn a_block_saved_as_fountain_restores() {
        let old: Def = serde_json::from_value(json!({ "agent": "fountain", "fountain_agent": "arena" })).unwrap();
        assert_eq!((old.agent, old.managoat_agent.as_deref()), (Kind::Managoat, Some("arena")));
        let saved = serde_json::to_value(&old).unwrap();
        assert_eq!(saved, json!({ "agent": "managoat", "managoat_agent": "arena" }));
        assert_eq!(serde_json::from_value::<Def>(saved).unwrap(), old);
    }

    #[cfg(feature = "labs")]
    #[test]
    fn a_worn_agent_on_the_meta() {
        let home = Path::new("/nonexistent-home");
        let def = Def { recipe: Some("games".into()), ..Default::default() };
        assert_eq!(def.label(), "Claude Code as games");
        let mut meta = def.launch(home, false).unwrap().meta;
        wear_meta(&mut meta, "be games", Path::new("/c/plugin"), Some("claude-opus-5"));
        assert_eq!(
            meta,
            json!({
                "systemPrompt": { "append": "be games" },
                "claudeCode": { "options": {
                    "settingSources": [],
                    "plugins": [{ "type": "local", "path": "/c/plugin" }],
                    "model": "claude-opus-5",
                } },
            })
        );
        // Even from nothing, the user's settings stay out.
        let mut bare = Value::Null;
        wear_meta(&mut bare, "x", Path::new("/p"), None);
        assert_eq!(bare["claudeCode"]["options"]["settingSources"], json!([]));
        assert!(bare["claudeCode"]["options"].get("model").is_none());
        assert!(Def { agent: Kind::Codex, recipe: Some("x".into()), ..Default::default() }.check().is_err());
        assert!(Def { recipe: Some(" ".into()), ..Default::default() }.check().is_err());
    }

    #[test]
    fn a_callers_login_goes_to_a_local_claude_only() {
        // #379.
        let home = Path::new("/nonexistent-home");
        let def = Def { claude_config_dir: Some("/u/.claude-two".into()), ..Default::default() };
        let env = vec![(CLAUDE_CONFIG_DIR.to_owned(), "/u/.claude-two".to_owned())];
        assert_eq!(def.launch(home, false).unwrap().env, env);
        assert!(def.launch(home, true).unwrap().env.is_empty(), "a VM logs in with its token");
        let acp = Def { agent: Kind::Acp, command: vec!["claude-agent-acp".into()], ..def.clone() };
        assert_eq!(acp.launch(home, false).unwrap().env, env);
        assert!(Def { agent: Kind::Codex, ..def.clone() }.check().is_err());
        assert!(Def::default().launch(home, false).unwrap().env.is_empty());
    }

    #[test]
    fn a_login_hint_names_the_login_and_never_a_secret() {
        let e = |kv: &[(&str, &str)]| kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        let h = login_hint(&e(&[("CLAUDE_CONFIG_DIR", "/u/two")]));
        assert_eq!(
            h,
            "It used the login in CLAUDE_CONFIG_DIR=/u/two: to log in to that one, run `CLAUDE_CONFIG_DIR=/u/two claude`, then /login."
        );
        let h = login_hint(&e(&[("CLAUDE_CONFIG_DIR", ""), ("ANTHROPIC_API_KEY", "sk-secret")]));
        assert!(h.starts_with("It used Claude Code's default login"), "{h}");
        assert!(h.contains("run `claude`, then /login.") && h.contains("ANTHROPIC_API_KEY"), "{h}");
        assert!(!h.contains("sk-secret"), "{h}");
    }

    /// #1821: a key exported in `.zshrc` doesn't beat the Claude login, as
    /// it doesn't in interactive Claude Code; without a login it's how the
    /// agent signs in.
    #[test]
    fn the_login_beats_an_exported_key_unless_it_was_chosen() {
        let (none, key) = (ClaudeLogin::default(), Some("sk-ant-api03-abcdefghijklmnopqrstuvwxyz"));
        let login = ClaudeLogin { logged_in: true, approved: vec![] };
        assert_eq!(claude_credential(key, false, &login), (Credential::Login, true), "dropped");
        assert_eq!(claude_credential(key, false, &none), (Credential::ApiKey, false), "API-key users");
        assert_eq!(claude_credential(None, false, &login), (Credential::Login, false));
        assert_eq!(claude_credential(None, false, &none), (Credential::Login, false), "Claude Code says to /login");
        assert_eq!(claude_credential(Some(""), false, &login), (Credential::Login, false), "an empty one is none");
        // Chosen over the login in interactive Claude Code: its last 20.
        let chose = ClaudeLogin { logged_in: true, approved: vec!["ghijklmnopqrstuvwxyz".into()] };
        assert_eq!(claude_credential(key, false, &chose), (Credential::ApiKey, false));
        let other = ClaudeLogin { logged_in: true, approved: vec!["another-key-entirely".into()] };
        assert_eq!(claude_credential(key, false, &other), (Credential::Login, true));
        let short = ClaudeLogin { approved: vec!["short".into()], ..login.clone() };
        assert_eq!(claude_credential(Some("short"), false, &short), (Credential::ApiKey, false), "shorter than 20");
        // A gateway's token is used over the login, key or not.
        assert_eq!(claude_credential(key, true, &login), (Credential::ApiKey, true));
        assert_eq!(claude_credential(None, true, &none), (Credential::ApiKey, false));
        assert_eq!(Credential::Login.as_str(), "Claude login");
        assert_eq!(Credential::ApiKey.as_str(), "API key");
    }

    /// #1821: what's a login, read as Claude Code keeps it.
    #[test]
    fn a_claude_login_is_read_from_its_config() {
        let home = std::env::temp_dir().join(format!("arugula-claude-login-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        let read = |dir: Option<&str>, token| ClaudeLogin::read(&home, dir, token);
        assert_eq!(read(None, false), ClaudeLogin::default(), "nothing there");
        assert!(read(None, true).logged_in, "CLAUDE_CODE_OAUTH_TOKEN");
        // macOS: the token is in the keychain, the account in ~/.claude.json.
        std::fs::write(
            home.join(".claude.json"),
            r#"{"oauthAccount":{"emailAddress":"a@b.c"},"customApiKeyResponses":{"approved":["k1"],"rejected":["k2"]}}"#,
        )
        .unwrap();
        assert_eq!(read(None, false), ClaudeLogin { logged_in: true, approved: vec!["k1".into()] });
        // Logged out: the account is gone.
        std::fs::write(home.join(".claude.json"), r#"{"oauthAccount":null}"#).unwrap();
        assert!(!read(None, false).logged_in);
        // Linux: the token's file.
        std::fs::write(home.join(".claude/.credentials.json"), "{}").unwrap();
        assert!(read(None, false).logged_in);
        // CLAUDE_CONFIG_DIR keeps both inside it.
        let two = home.join("two");
        std::fs::create_dir_all(&two).unwrap();
        let two_s = two.display().to_string();
        assert!(!read(Some(&two_s), false).logged_in, "not the default's");
        std::fs::write(two.join(".claude.json"), r#"{"oauthAccount":{}}"#).unwrap();
        assert!(read(Some(&two_s), false).logged_in);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A chat is Claude Code with every tool off, and nothing else.
    #[test]
    fn a_chat_has_no_tools() {
        let home = Path::new("/nonexistent-home");
        let chat = Def { chat: true, ..Default::default() };
        let meta = chat.launch(home, false).unwrap().meta;
        assert_eq!(meta["claudeCode"]["options"]["tools"], json!([]));
        assert_eq!(meta["claudeCode"]["options"]["settingSources"], json!([]));
        assert_eq!(meta["claudeCode"]["options"]["extraArgs"]["strict-mcp-config"], json!(""));
        assert_eq!(meta["systemPrompt"], json!(CHAT_SYSTEM));
        assert_eq!(Def { chat: true, agent: Kind::Codex, ..Default::default() }.check().unwrap_err(), CHAT_CLAUDE_ONLY);
        assert!(Def { chat: true, recipe: Some("x".into()), ..Default::default() }.check().is_err());
        assert!(Def { chat: true, user_settings: true, ..Default::default() }.check().is_err());
    }

    #[test]
    fn splits_commands() {
        assert_eq!(split_command("a  'b c' \"d\" ''"), vec!["a", "b c", "d", ""]);
        assert_eq!(split_command("  x "), vec!["x"]);
    }
}
