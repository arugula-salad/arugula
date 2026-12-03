//! Federation (M4): the home daemon's list of other daemons ("hosts").
//! Clients fetch it from the daemon they were loaded from and then connect
//! to each host directly; nothing is relayed. Routes are in [`crate::api`].

use serde::{Deserialize, Serialize};

/// How a client reaches a host. A loopback URL works for `tailnet` too,
/// which is what the tests use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// Straight to its URLs.
    #[default]
    Tailnet,
    /// From before dial-in hosts were removed (M4c): one that dialed the home daemon
    /// and was reached through it at `/h/<name>/…`. Still read, so an old
    /// `hosts.json` parses; the daemon drops such entries as it starts and
    /// keeps the rest.
    DialOut,
    /// From before 0.67: a daemon made resident in a provider's sandbox,
    /// reached through the home daemon's tunnel (M4b, removed). Still read,
    /// so an old `hosts.json` parses; the daemon drops such entries as it
    /// starts and keeps the rest.
    Provider,
    /// Over ssh, from each client (M51): `arugula --host NAME` runs the
    /// system `ssh` to [`Host::ssh`]. No URLs; the web and the phone can't
    /// reach it, only a terminal can.
    Ssh,
}

/// Another daemon, in the home daemon's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Host {
    #[serde(default)]
    pub name: String,
    /// Where its page, API and WebSocket are (`https://box.tailnet.ts.net`),
    /// best first.
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub transport: Transport,
    /// For [`Transport::Ssh`]: ssh's destination (`user@box`, or a Host
    /// from the client's `~/.ssh/config`). Nothing else is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh: Option<String>,
    #[serde(default)]
    pub added_ms: u64,
    /// When the home daemon last reached it.
    #[serde(default)]
    pub last_seen_ms: Option<u64>,
}

/// `GET /api/hosts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostList {
    /// The name of the daemon answering, which isn't in `hosts`.
    #[serde(default)]
    pub this: String,
    #[serde(default)]
    pub hosts: Vec<Host>,
}

/// `POST /api/hosts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddHost {
    pub name: String,
    pub urls: Vec<String>,
    #[serde(default)]
    pub transport: Transport,
    /// For [`Transport::Ssh`]: its destination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh: Option<String>,
}

/// `GET /api/host`: who this daemon is. Someone other than the owner gets
/// the name, version, protocol and features; the rest is left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(optional_fields))]
pub struct HostInfo {
    pub name: String,
    pub version: String,
    /// The app↔daemon protocol it speaks ([`crate::PROTOCOL`], #390).
    /// Absent from daemons older than the number, which speak
    /// [`crate::PROTOCOL_BASELINE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<u32>,
    /// Where `tailscale serve` puts the app, when tailscaled told us this
    /// node's name (#109): `https://NAME.TAILNET.ts.net`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailnet_url: Option<String>,
    /// The owner has come in over the tailnet since the daemon started:
    /// serve works (#110).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>"))]
    pub tailnet_seen: bool,
    /// The control this daemon joined, if any (#110).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    /// The team it joined as, if one (#110).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    /// What this machine is set up for (#171, #180): the menus offer only
    /// these, or say how to turn them on. Absent from older daemons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<HostFeatures>,
}

/// `GET /api/host`'s answer: [`HostInfo`], and for the owner this machine's
/// standing with control (#325), beside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostAnswer {
    #[serde(flatten)]
    pub info: HostInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_state: Option<ControlState>,
}

/// The `control_state` key of `GET /api/host`, sent beside [`HostInfo`]'s
/// keys to the machine's owner only (#325). Read it from the answer's JSON:
/// older daemons, and anyone else, leave it out.
pub const CONTROL_STATE_KEY: &str = "control_state";

/// A machine's standing with Arugula control (#325): whether and where
/// it's joined, whether control is reachable, or that control dropped it.
/// The page, the tray and `arugula status` all show this.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ControlState {
    /// `not_joined`, `joined` or `dropped`.
    #[cfg_attr(feature = "ts", ts(type = r#""not_joined" | "joined" | "dropped""#))]
    pub state: String,
    /// The control it's (or was) joined to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub url: Option<String>,
    /// Joined: this machine's id in control, its directory's. The desktop
    /// app tells control's page which machine is its own, whose channel
    /// the app carries as one of the machine's own windows (Arugula #1861).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub id: Option<String>,
    /// `account` or `team`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional, type = r#""account" | "team""#))]
    pub kind: Option<String>,
    /// The team's name, or the account's login (empty until control says).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub name: Option<String>,
    /// Joined: reachable through control now (its relay socket is up; for a
    /// sandbox behind a provider's proxy, the last refresh worked).
    #[serde(default)]
    pub connected: bool,
    /// When control last answered (ms since the epoch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub seen_ms: Option<u64>,
    /// Joined: what last went wrong talking to control, until it works again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub error: Option<String>,
    /// Dropped: what control said ("not an enrolled daemon (left, or
    /// revoked?)", or that its key was removed, #330).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub said: Option<String>,
    /// Dropped: when this machine first heard it (ms since the epoch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub dropped_ms: Option<u64>,
    /// Dropped: a join waiting for approval, its code (a machine whose key
    /// was removed asks to join again with a new key by itself, #330; or
    /// someone started one), and where a signed-in device approves it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub approve: Option<String>,
}

impl ControlState {
    pub fn is_dropped(&self) -> bool {
        self.state == "dropped"
    }

    pub fn is_joined(&self) -> bool {
        self.state == "joined"
    }

    /// Where it is, in words: "the team arugula on control.example",
    /// "lex00's account on …", or "an account on …".
    pub fn place(&self) -> String {
        let host = self.url.as_deref().map(|u| u.trim_start_matches("https://").trim_start_matches("http://"));
        let host = host.unwrap_or("control").trim_end_matches('/');
        let name = self.name.as_deref().unwrap_or_default();
        match (self.kind.as_deref(), name) {
            (Some("team"), n) if !n.is_empty() => format!("the team {n} on {host}"),
            (Some("team"), _) => format!("a team on {host}"),
            (_, "") => format!("an account on {host}"),
            (_, n) => format!("{n}'s account on {host}"),
        }
    }

    /// One line: "In the team arugula on control.example: connected",
    /// "Not joined to Arugula cloud", "Dropped by control: …". What the
    /// tray's control line and `arugula status` say.
    pub fn line(&self) -> String {
        match self.state.as_str() {
            "joined" if self.connected => format!("In {}: connected", self.place()),
            "joined" => match &self.error {
                Some(e) => format!("In {}: not connected ({e})", self.place()),
                None => format!("In {}: connecting", self.place()),
            },
            "dropped" => format!(
                "Dropped by control: no longer in {} (control says: {})",
                self.place(),
                self.said.as_deref().unwrap_or("it doesn't know this machine")
            ),
            _ => "Not joined to Arugula cloud".into(),
        }
    }

    /// From a `GET /api/host` answer: `None` from an older daemon, or for
    /// someone who isn't the owner.
    pub fn of_host(v: &serde_json::Value) -> Option<Self> {
        serde_json::from_value(v.get(CONTROL_STATE_KEY)?.clone()).ok()
    }
}

#[cfg(test)]
mod control_state_tests {
    use super::*;

    #[test]
    fn the_line_says_where_and_how() {
        let mut s = ControlState {
            state: "joined".into(),
            url: Some("https://control.example/".into()),
            kind: Some("team".into()),
            name: Some("arugula".into()),
            connected: true,
            ..Default::default()
        };
        assert_eq!(s.line(), "In the team arugula on control.example: connected");
        s.connected = false;
        assert_eq!(s.line(), "In the team arugula on control.example: connecting");
        s.error = Some("can't reach control's relay".into());
        assert_eq!(s.line(), "In the team arugula on control.example: not connected (can't reach control's relay)");
        s.kind = Some("account".into());
        s.name = Some(String::new());
        assert_eq!(s.place(), "an account on control.example");
        let d = ControlState { state: "dropped".into(), said: Some("left".into()), ..s };
        assert_eq!(d.line(), "Dropped by control: no longer in an account on control.example (control says: left)");
        assert_eq!(ControlState::default().line(), "Not joined to Arugula cloud");
        let v = serde_json::json!({ "name": "a", "version": "1", CONTROL_STATE_KEY: d });
        assert_eq!(ControlState::of_host(&v), Some(d));
        assert_eq!(ControlState::of_host(&serde_json::json!({ "name": "a" })), None);
    }
}

/// The optional parts of a machine, as `GET /api/host` reports them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HostFeatures {
    /// Some Labs flag is on here (see [`crate::flags`]). Absent from older
    /// daemons, and pages treat that as off. Daemons from before each
    /// feature had a flag (#665) say only this, so a page reads it for
    /// every flag where `flags` is missing.
    #[serde(default)]
    pub labs: bool,
    /// The owner has asked for Developer settings here
    /// ([`crate::flags::unlocked`]), so the page offers them.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub dev: bool,
    /// Browser blocks on ports and editor blocks, on the daemon's own block
    /// sites (`--block-listen`): what the daemon's own page can show.
    pub blocks: bool,
    /// The same blocks through Arugula control's block origins (M50): the
    /// daemon is joined to a control with a block domain. Control's page
    /// offers blocks when either is on; the daemon's own page only with
    /// `blocks`. Older daemons leave it out.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub block_channels: bool,
    /// A block's frame may open its channel with a block grant the hub
    /// signs (#1001), not only one a device signed: a page with no device
    /// key can show blocks. Older daemons leave it out, and a page then
    /// signs with its device key if it has one.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub block_grants: bool,
    /// VM tabs and panes and *Sandboxes…*: a sandbox provider (loam).
    pub vms: bool,
    /// A studio is linked (`arugula studio login`).
    pub studio: bool,
    /// Guest SSH access is on here (a sharing setting, native #205), in a
    /// build that has it: the owner may invite a guest over ssh. Absent
    /// from a daemon before it, where the `guest-ssh` flag in `flags`
    /// says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub guest_ssh: Option<bool>,
    /// Whether people who reach this machine through control may type here
    /// ([`crate::sharing::remote_input`]), which the machine menu shows.
    /// Set only on the machine. Absent from a daemon before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub remote_input: Option<bool>,
    /// `start_agent` starts a chief of staff here (`recipe: chief-of-staff`,
    /// Arugula #1338), through `POST /api/mcp/call`: the Overview's Start
    /// offers this machine (Arugula #1341). Absent from a daemon before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub chief_of_staff: Option<bool>,
    /// The names of the Labs flags that are on, whatever else each needs
    /// (a login, a provider). `None` from a daemon before #665: see `labs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub flags: Option<Vec<String>>,
}

/// A sandbox provider's capabilities, as far as a client cares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderInfo {
    #[serde(default)]
    pub name: String,
    /// Output a detached shell keeps for reattaching, in bytes: a shell
    /// opened without a daemon has no more history than this while
    /// nothing follows it.
    #[serde(default)]
    pub exec_replay: u64,
}

/// `GET /api/sandboxes`: the provider's sandboxes, on the home daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxList {
    pub provider: ProviderInfo,
    #[serde(default)]
    pub sandboxes: Vec<SandboxInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
}
