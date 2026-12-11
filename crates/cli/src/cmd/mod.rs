//! The subcommands: one file for each command or family, holding its arguments and what it does.
//! `main.rs` has the command tree and dispatches here.

pub mod access;
pub mod agent;
pub mod agent_tokens;
pub mod agents;
pub mod app;
pub mod attention;
pub mod call;
pub mod call_summary;
pub mod capture;
pub mod chant;
pub mod chat;
pub mod claude;
pub mod close;
pub mod cloud;
pub mod deploys;
pub mod describe;
pub mod diff;
pub mod doc;
pub mod edit;
pub mod editors;
pub mod events;
pub mod export;
pub mod feedback;
pub mod forge_ops;
pub mod grants;
pub mod history;
pub mod ide;
pub mod install;
pub mod invite;
pub mod issue;
pub mod issue_native;
pub mod join;
pub mod join_token;
pub mod keys;
pub mod log;
pub mod login;
pub mod ls;
pub mod machine;
pub mod machines;
pub mod mcp;
pub mod mentions;
pub mod mouse;
pub mod open;
pub mod pr;
pub mod process;
pub mod project;
pub mod rerun;
pub mod rules;
pub mod run;
pub mod runs;
pub mod runs_grant;
pub mod search;
pub mod send;
pub mod setup;
pub mod share;
pub mod shell_env;
pub mod status;
pub mod studio;
pub mod tail;
pub mod upload;
pub mod view;
pub mod wait;
pub mod web;
pub mod workspace;

use crate::http::Target;

/// What a command that talks to a daemon has: the daemon it reaches, whether to print JSON, and where
/// the local daemon is, for the few commands that need it.
pub struct Ctx {
    pub sock: Target,
    pub json_out: bool,
}
