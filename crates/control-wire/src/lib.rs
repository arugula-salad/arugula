//! What daemons and Arugula control say to each other to enrol and to
//! route: joining, the account's and team's certificates, who gets in, how
//! the relay is dialled, and what `/control.json` says about control.
//!
//! One type per message, used by both sides, so a field renamed on one side
//! doesn't compile on the other. It isn't `arugula-proto`: that is what
//! browsers and clients speak with a daemon (and generates the web client's
//! types), and control shouldn't depend on it. This crate holds only these
//! messages and the certificates in them (`arugula-e2e`).
//!
//! Two rules for every type here:
//! - **The bytes on the wire don't change.** A field that was `null` stays
//!   `null` (no `skip_serializing_if`); one that was left out when empty
//!   still is. The tests round-trip messages recorded from both sides.
//! - **Be as lenient as either side was.** Deployed daemons and control
//!   don't upgrade together, so a field either one read with
//!   `#[serde(default)]` keeps it. A field neither side needs to find is not
//!   made required.
//!
//! Strictness is for what control parses from a daemon, and only there. A
//! type control sends, or that a daemon reads in an answer, never has
//! `#[serde(deny_unknown_fields)]`: a field control adds later must not break
//! a released daemon. Where control must refuse a daemon's body with a field
//! it doesn't list (a block state can't carry prompt text), the body holds a
//! request-only twin with the attribute (`boards::BlockStateReport`), which
//! converts into the lenient type the rest reads. A type that is only ever a
//! request body may carry the attribute itself.

use serde::{Deserialize, Serialize};

/// A `t` tag's schema: always the one string (`forge`'s tags, `activity`'s).
#[cfg(feature = "schema")]
macro_rules! const_schema {
    ($name:ident = $s:literal) => {
        impl schemars::JsonSchema for $name {
            fn inline_schema() -> bool {
                true
            }

            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({ "type": "string", "const": $s })
            }
        }
    };
}
#[cfg(feature = "schema")]
pub(crate) use const_schema;

/// The schema of an enum with a `#[serde(other)]` variant: a reader takes
/// any string (as that variant), so beside the known ones any string goes.
/// Its JSON Schema `transform`, on each such enum.
#[cfg(feature = "schema")]
pub(crate) fn open_enum(schema: &mut schemars::Schema) {
    let Some(o) = schema.as_object_mut() else { return };
    let description = o.remove("description");
    let known = serde_json::Value::Object(std::mem::take(o));
    o.insert("anyOf".into(), serde_json::json!([known, { "type": "string" }]));
    if let Some(d) = description {
        o.insert("description".into(), d);
    }
}

pub mod activity;
pub mod agent_mcp;
pub mod boards;
pub mod chat;
pub mod chat_sidebar;
pub mod deploys;
pub mod events;
#[cfg(test)]
mod examples;
pub mod feedback;
pub mod forge;
pub mod forge_ops;
pub mod guided;
pub mod guided_card;
pub mod hosted;
pub mod issues;
pub mod join;
pub mod ladder;
pub mod layout;
pub mod machine;
pub mod machine_token;
pub mod maintenance;
pub mod overview_seen;
pub mod project_docs;
pub mod projects;
pub mod push;
pub mod quote;
pub mod run_logs;
pub mod runs;
#[cfg(all(test, feature = "schema"))]
mod schema;
pub mod session_pins;
pub mod sessions;
pub mod team;
pub mod telemetry;
pub mod transcripts;
pub mod watch;
pub mod work;

pub use join::{
    CliJoinRequest, JoinPoll, JoinProof, JoinRequest, JoinStarted, JoinTeam, JoinTokenMade, JoinTokenRequest, Joined,
    JoinedTeam, PollQuery, TokenJoinRequest,
};
pub use push::{PushAnswer, PushRequest, PushSubs};
pub use team::{
    AccessList, CHAT_HEARD, DEV_SETTINGS, FLAG_ALIASES, Features, Flags, LEAD_TALKER, LOCAL_ONLY_FLAGS, PeerCerts,
    PeersQuery, SharedTeamAnswer, TeamAnswer, TeamNone, TeamQuery, TeamsQuery, TrustAnswer,
};

/// What control says about itself, to browsers, the CLI and daemons.
pub const CONTROL_JSON: &str = "/control.json";
/// A daemon asks to join (`POST`), [`JoinRequest`], answered [`JoinStarted`].
pub const JOIN: &str = "/api/join";
/// The route a daemon polls for its approval (`GET /api/join/{code}`),
/// answered [`JoinPoll`].
pub const JOIN_POLL: &str = "/api/join/{code}";
/// A daemon joins with a join token (`POST`, no session, aru-141),
/// [`TokenJoinRequest`], answered [`Joined`].
pub const JOIN_TOKEN: &str = "/api/join/token";
/// A signed-in person makes a join token (`POST`), [`JoinTokenRequest`],
/// answered [`JoinTokenMade`].
pub const JOIN_TOKENS: &str = "/api/join-tokens";
/// The account's certificates (`GET`), [`TrustAnswer`].
pub const TRUST: &str = "/api/daemon/trust";
/// A daemon leaves (`POST`, no body).
pub const LEAVE: &str = "/api/daemon/leave";
/// A team machine's team (`GET`), [`TeamAnswer`].
pub const TEAM: &str = "/api/daemon/team";
/// People sessions were shared with (`GET`), [`PeerCerts`] by account.
pub const PEERS: &str = "/api/daemon/peers";
/// Teams sessions were shared with (`GET`), [`SharedTeamAnswer`] by team.
pub const TEAMS: &str = "/api/daemon/teams";
/// Who gets in (`POST`), [`AccessList`].
pub const ACCESS: &str = "/api/daemon/access";
/// The subscriptions of the people a daemon serves (`GET`), [`PushSubs`].
pub const PUSH_SUBS: &str = "/api/daemon/push-subs";
/// A daemon has control relay an encrypted notification (`POST`),
/// [`PushRequest`], answered [`PushAnswer`].
pub const PUSH: &str = "/api/daemon/push";
/// The daemon's WebSocket to the relay (`GET`), [`DialQuery`].
pub const RELAY_DIAL: &str = "/api/relay/dial";

/// The header a daemon or the CLI names what it reads in, comma-separated.
pub const FEATURES_HEADER: &str = "x-arugula-features";
/// It reads `app` certificates (the desktop app's devices): control leaves
/// them out of lists for a client that doesn't say so.
pub const APP_DEVICES: &str = "app-devices";

/// `GET /control.json`. Read leniently: a daemon needs only `daemon_auth`
/// and `guest_ssh` of it, and an older control is without some of the rest.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ControlInfo {
    #[serde(default)]
    pub control: bool,
    /// The URL this answer was asked at.
    #[serde(default)]
    pub url: String,
    /// Where control is now (#507), when it answers at more than one URL:
    /// a daemon on another of them may move here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub primary: String,
    /// Every URL control answers at, `primary` first (#507).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub urls: Vec<String>,
    #[serde(default)]
    pub github: bool,
    /// Passkeys need a domain name: WebAuthn refuses IP addresses.
    #[serde(default)]
    pub passkeys: bool,
    /// The Web Push application server key.
    #[serde(default)]
    pub vapid: String,
    #[serde(default)]
    pub github_app: Option<String>,
    /// How daemons sign their requests here: 2 takes body hashes and nonces.
    #[serde(default)]
    pub daemon_auth: u64,
    /// The CLI joins with a code and signs its requests (M49).
    #[serde(default)]
    pub cli_join: u64,
    /// Control passes a join secret's MAC from the approving device to the
    /// machine (#760), so a machine's link may carry a secret. From 2, a
    /// one-click Add's MAC too (aru-141, [`JOIN_SECRET_ONE_CLICK`]).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub join_secret: u64,
    /// Control passes an approving device's MAC under a waiting device's
    /// code to it (#761), so a waiting browser shows a code to scan or type
    /// rather than a fingerprint to compare.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub device_secret: u64,
    /// The ssh jump host for guests of daemons behind NAT (M65).
    #[serde(default)]
    pub guest_ssh: Option<GuestJump>,
    /// Blocks get origins of their own under this domain (M50):
    /// `https://b-<site key>.<block_domain>`. `None`: control doesn't serve
    /// blocks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_domain: Option<String>,
    /// Control keeps encrypted Doc snapshots and serves them to anyone with
    /// the link (#1064): the version of that API. `None`: it doesn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_links: Option<u8>,
    /// Where those are opened, without a trailing slash: a link is
    /// `<doc_viewer>/<id>#k=<key>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_viewer: Option<String>,
    /// Where a Doc's prototypes run (#506, `https://proto.<block_domain>`),
    /// which the page frames; `None` without a block domain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proto: Option<String>,
    /// The platform page's origin (M151, `https://app.arugula.io`), where
    /// projects, chat and Cloud workspaces are. `None`: control doesn't
    /// serve it.
    #[serde(default)]
    pub platform: Option<String>,
    /// Control's hosted key (M178, Ed25519 hex): what a project delegation
    /// names, and what signs the hosted machines enrolled under it. `None`:
    /// control enrolls none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosted_key: Option<String>,
    /// The oldest native app API control still serves (#603): an iPhone or
    /// Android app built for an older one says to update the app instead of
    /// failing on what it can't read. 0, or not said: every one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub native_api_min: u64,
}

/// Just the signature version from `/control.json`, for a daemon deciding
/// how to sign. Read apart from [`ControlInfo`] so that a field it can't
/// take never quietly drops the daemon back to v1 signatures.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ControlAuth {
    #[serde(default)]
    pub daemon_auth: u64,
}

/// Just whether control takes the CLI as a device, from `/control.json`
/// (M49), read apart from [`ControlInfo`] so a field the CLI never needs
/// can't make it think control is older than it is. `None`: control doesn't
/// say (it is older than the CLI).
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ControlCliJoin {
    #[serde(default)]
    pub cli_join: Option<u64>,
}

/// Just the oldest native app API control serves, from `/control.json`
/// (#603), read apart from [`ControlInfo`] like the others: a native app
/// reads nothing else of it before it signs in.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ControlNative {
    #[serde(default)]
    pub native_api_min: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// `/control.json`'s `join_secret` from which a one-click Add (aru-141)
/// carries a MAC under the link's secret too, and control refuses one
/// without it for a machine that made a secret: then the machine takes no
/// one-click Add without it either.
pub const JOIN_SECRET_ONE_CLICK: u64 = 2;

/// Just whether control passes a join secret's MAC on (#760), from
/// `/control.json`, read apart from [`ControlInfo`] like the others. A
/// machine or the CLI puts a secret in its link only when it does; from
/// [`JOIN_SECRET_ONE_CLICK`], a one-click Add's too.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ControlJoinSecret {
    #[serde(default)]
    pub join_secret: u64,
}

/// Just where control is from `/control.json` (#507), read apart from
/// [`ControlInfo`] like the others.
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ControlWhere {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub primary: String,
    #[serde(default)]
    pub urls: Vec<String>,
    /// Control serves block origins (M50): blocks show in its page.
    #[serde(default)]
    pub block_domain: Option<String>,
}

/// Just what shared Docs need from `/control.json` (#1064), read apart from
/// [`ControlInfo`] like the others.
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ControlDocs {
    #[serde(default)]
    pub doc_links: Option<u8>,
    #[serde(default)]
    pub doc_viewer: Option<String>,
}

/// Just the jump host from `/control.json`, read apart from
/// [`ControlInfo`] so an unrelated malformed field doesn't lose it.
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ControlJump {
    #[serde(default)]
    pub guest_ssh: Option<GuestJump>,
}

/// Control's ssh jump host, for daemons making invites.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GuestJump {
    pub host: String,
    pub port: u16,
    pub known_hosts: String,
    #[serde(default)]
    pub fingerprint: String,
}

/// An answer with nothing in it: `{}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Ack {}

/// Control's 410 Gone (#330): this key was removed from its account.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RemovedAnswer {
    /// Control's words.
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub removed: Option<RemovedAt>,
}

/// When a key was removed and, to the key's own holder only, by which
/// device.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RemovedAt {
    /// When it was removed (ms since the epoch).
    pub at: u64,
    /// The removing device's name; left out when control isn't telling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// `GET /api/relay/dial?urls=`: the daemon's direct URLs, for the directory.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DialQuery {
    /// JSON list of the daemon's direct URLs.
    #[serde(default)]
    pub urls: Option<String>,
}

impl DialQuery {
    /// What a daemon sends for its direct URLs.
    pub fn new(urls: &[String]) -> Self {
        // A list of strings always serializes.
        Self { urls: serde_json::to_string(urls).ok() }
    }

    /// The URLs, if it sent a list control can read.
    pub fn direct_urls(&self) -> Option<Vec<String>> {
        self.urls.as_deref().and_then(|u| serde_json::from_str(u).ok())
    }
}

#[cfg(test)]
mod tests;
