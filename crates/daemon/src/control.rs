//! Enrolled in Arugula control (M17, M18): who may connect, and the way
//! in through control's relay.
//!
//! `arugulad join URL` makes this daemon's keys (`<state>/daemon.key`),
//! asks control for a code, and waits until a signed-in person adds it,
//! then saves what control said in `<state>/control.json`. Control decides
//! who reaches the machine (aru-141): it's joined on control's word
//! ([`Root::Control`]), pinning no account root.
//!
//! - **With a join secret** (#760, when control passes one on): the link
//!   it prints carries a secret after the code (`#join=CODE.SECRET`), in
//!   the fragment, which control never sees. The Add answers it with a MAC
//!   ([`arugula_e2e::cert::one_click_mac`], or a device approval's
//!   [`arugula_e2e::cert::join_mac`]), so the code alone doesn't add the
//!   machine, the whole link does. A wrong one ends the join and drops the
//!   key.
//! - **`--account`** names the account it must be, by its id or its root
//!   device's.
//! - **`arugulad join --token`** joins with no person at all.
//!
//! Before device keys went (Arugula #2308) a code join a device approved
//! pinned the account's root, and the account's devices got in by their
//! certificates. Such a file loads joined on control's word now, and an
//! approval by a device is saved so too: no device's key lets anyone in.
//!
//! The running daemon notices the file (within a few seconds), and from
//! then on:
//!
//! - it lets in channels with control's machine tokens (`e2e.rs`'s
//!   `serve_token`: people, and other machines, M184 and #1002) and
//!   read-only links, and refreshes from control what it says: Labs flags
//!   (#1016), moves, the teams sessions are shared with, and push
//!   subscriptions;
//! - it keeps a socket open to control's relay and serves channels over
//!   it, for clients that can't reach it directly;
//! - `/e2e` serves the same channels directly (tailnet, LAN).
//!
//! `arugulad leave` tells control and removes the file.
//!
//! A hosted machine (M178) is enrolled into one project under its
//! delegation instead (`crate::hosted::trust::saved_from`), on control's
//! word too.
//!
//! While running, the daemon keeps its standing with control ([`State`],
//! `/api/host`'s `control_state`, #325): not joined, joined (connected or
//! not, and the last thing that went wrong), or dropped. Dropped is control
//! saying it has no such machine: a 401 that [`forgotten`] confirms (it
//! left, or its account was deleted), or a 410 for a key removed from a
//! browser (#330). The daemon says so in its log once and keeps what control
//! said, and when, in `<state>/control-dropped.json` until a new join or
//! control knowing it again. After a 401 it keeps `control.json`, stops
//! redialling the relay and asks again only every [`DROPPED_RETRY`]; after
//! a 410 it sets the key aside and asks to join again with a new one by
//! itself ([`Control::start`]). When `control.json` goes away the log says
//! whether `arugulad leave`, a join again or setting a removed key aside
//! took it, from the note each leaves in `<state>/control-left.json`, or
//! something else did.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::Duration,
};

use anyhow::{Context, bail};
use arugula_control_wire::{
    self as wire,
    machine_token::{CLOCK_SKEW_SECS, MAX_LIFETIME_SECS, TokensEnded},
    maintenance::{self, Patience},
};
use arugula_core::Role;
use arugula_e2e::{
    Cert, DeviceKeys, Kind, Revocation, Trust,
    cert::{self, join_code},
    keys::fingerprint,
    now_ms,
    push::PushSub,
    team::{AccountCerts, Move, Roster, TeamLock, TeamPin, TeamRole},
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tracing::{error, info, warn};

use crate::{
    acl::{Acl, Principal},
    acting::Acting,
    server::App,
};

pub const FILE: &str = "control.json";
const PINS_FILE: &str = "team-pins.json";
/// The invites waiting for their person (#233). Before native #677 they
/// were in [`OLD_INVITES_FILE`], the host list's file (`hosts.rs`), whose
/// own format the list's saves replaced them with.
const INVITES_FILE: &str = "person-invites.json";
const OLD_INVITES_FILE: &str = "invites.json";
pub const KEY_FILE: &str = "daemon.key";
const REFRESH: Duration = Duration::from_secs(60);
/// How long [`Control::refresh_now`] waits by default (#232).
pub const REFRESH_WAIT: Duration = Duration::from_secs(10);
/// What this daemon tells control it understands, so control offers only
/// what every daemon checking a team can take (presigned invites' rosters,
/// an owner the desktop app made, DK7; a move on control's word, aru-141,
/// Arugula #1004: `controls-moves`; a board lead's talker on a call,
/// Arugula #2140: `lead-talker`).
/// `ARUGULA_FEATURES` says otherwise (tests play an older daemon with "").
/// (`chat-import`, M124, went with the import, native #203.)
fn features() -> String {
    std::env::var("ARUGULA_FEATURES").unwrap_or_else(|_| {
        format!(
            "presigned-invites,owner-moves,join-secret,owner-passkeys,controls-moves,{}",
            arugula_control_wire::LEAD_TALKER
        )
    })
}

/// Whether `features` names `feature`.
fn has_feature(features: &str, feature: &str) -> bool {
    features.split(',').any(|f| f == feature)
}
const WATCH: Duration = Duration::from_secs(3);
/// Dropped by control: what it said, and when (#325).
pub const DROPPED_FILE: &str = "control-dropped.json";
/// Two control URLs that are the same one, trailing slash aside.
fn same(a: &str, b: &str) -> bool {
    a.trim_end_matches('/').eq_ignore_ascii_case(b.trim_end_matches('/'))
}

/// Where control says it is now: `primary`, else the URL it was asked at.
fn follow_target(w: &wire::ControlWhere) -> String {
    if w.primary.is_empty() { w.url.clone() } else { w.primary.clone() }
}

/// The URL to move to (#507): control's `primary`, when it isn't `url`,
/// and control lists `url` as one of its own.
fn follow(url: &str, here: &wire::ControlWhere) -> Option<String> {
    let to = follow_target(here);
    (!to.is_empty() && !same(&to, url) && here.urls.iter().any(|u| same(u, url))).then_some(to)
}

/// Who removed `control.json` on purpose, for the running daemon's log.
pub const LEFT_FILE: &str = "control-left.json";
/// How often a dropped daemon asks control again (control may have been
/// wrong, or restored).
const DROPPED_RETRY: Duration = Duration::from_secs(600);

/// `<state>/control.json`: what this machine pinned of control, and
/// what it is ([`MachineKind`]). On disk it keeps the shape every release
/// has written ([`OnDisk`]): the kind spread over `team`, `roster`, the
/// team's fields and `hosted` with its `deploy` and `builder` flags, so a
/// daemon from before #672 reads a file this one saved. A file that says
/// something no kind can be (a roster with no team pinned, a hosted
/// machine that's both a deploy's and a snapshot's box, a team that isn't
/// the delegation's owner) doesn't load: the daemon logs it and runs as
/// not joined, letting nobody in.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "OnDisk", into = "OnDisk")]
pub struct Saved {
    pub url: String,
    /// Control's word (aru-141), or on a hosted box its delegation's owner.
    pub root: Root,
    /// This machine's own certificate: as its account approved it, or,
    /// joined on control's word, the unsigned one it joined with, with the
    /// account control put it in. Its `account` is the owner's either way,
    /// and its `device` this machine's key's id.
    pub cert: Cert,
    pub certs: Vec<Cert>,
    pub revocations: Vec<Revocation>,
    /// What this machine is: personal, a team's, or hosted (and for what).
    pub kind: MachineKind,
    /// People sessions were shared with (by account): their certificates,
    /// checked against the roots pinned in their grants.
    pub peers: BTreeMap<String, PeerCerts>,
    /// Teams sessions were shared with (M30), by id: the newest roster
    /// control sent of each (Arugula #2334).
    pub shared_teams: BTreeMap<String, SharedTeam>,
    /// Teams still pinned here that control left out of its last answer
    /// (it can withhold one): nobody gets in through them, but their
    /// rosters stay as last taken, so an answer that brings one back moves
    /// forward from there, never back.
    pub held_teams: BTreeMap<String, SharedTeam>,
    /// The same for people still granted here whom control left out:
    /// their certificates and removals as last checked.
    pub held_peers: BTreeMap<String, PeerCerts>,
    /// The account's login on control (M30), for what to call its owner.
    pub login: String,
    /// When the last move it took was made (#100): older ones are replays.
    pub moved_at: u64,
}

/// Whose word a machine joined on (aru-141).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Root {
    /// A hosted box's (M178): the account, or the team's founder, that its
    /// project's delegation names, as control sent it at enrollment. It
    /// names the project's account for the runs' grant check
    /// (`crate::hosted::runs::owners`) and lets nobody in. Before device
    /// keys went (Arugula #2308) a personal or team machine pinned its
    /// account's root here too; such a file loads as [`Root::Control`].
    Pinned(Trust),
    /// Joined on control's word, pinning no root (aru-141): `arugulad join
    /// --token`, a one-click Add, a code join, or a machine that pinned a
    /// root before (Arugula #2308). No device gets in; machine-token
    /// channels and read-only links do.
    Control(ByControl),
}

/// A join on control's word ([`Root::Control`]): what it said, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByControl {
    /// When it joined (ms since the epoch): with the key, this enrollment
    /// ([`Saved::enrollment`]).
    pub at: u64,
    /// The team control said it joined, for what to call it, and whose
    /// lock it asks about at each refresh; it lets nobody in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<wire::JoinedTeam>,
    /// That team's newest roster, as control's last refresh sent it
    /// (Arugula #2347): who its owners are while it's locked. It lets
    /// nobody in: people and machines come with control's tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roster: Option<Box<Roster>>,
    /// Control said that team is locked (Arugula #2347): only its owners
    /// get in here, whatever a token says ([`Enrolled::locked_out`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

impl ByControl {
    /// Joined on control's word at `at`, into `team` if it said one.
    pub fn new(at: u64, team: Option<wire::JoinedTeam>) -> Self {
        Self { at, team, roster: None, locked: false }
    }
}

/// What a machine is (#672, docs/data-model.md "Machines and compute"):
/// one of three kinds, each with the fields that belong to it, so nothing
/// else can be represented. One per daemon, behind an `Arc`: a personal
/// machine's small variant isn't worth boxing the others for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum MachineKind {
    /// Joined to an account: who gets in is the account's own devices,
    /// and whoever its sessions are shared with.
    Personal,
    /// A team's machine (M19): joined to a team, or moved into one by a
    /// signed [`Move`]; its members get in by their roles.
    Team(InTeam),
    /// A hosted machine (M178, M180): enrolled into one project under its
    /// delegation, not one of an account's devices. `cert` is made from
    /// its hosted certificate, and who gets in is the project's people
    /// (`crate::hosted::trust::saved_from`).
    Hosted(HostedPin),
}

/// A team this machine is in: the pin it joined with, and the roster and
/// lock as control last said them (Arugula #2308, #2334). A team machine's
/// own team, or the team whose project a hosted machine is enrolled under.
/// A team sessions were shared with is a [`SharedTeam`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InTeam {
    /// The team (and its founder, as pinned at join).
    pub pin: TeamPin,
    /// The team's roster as control last sent it; none until the first
    /// refresh after a join or move.
    pub roster: Option<Roster>,
    /// The team's members' names as they set them (#208); the roster has
    /// one word each ("Sam-Stranger").
    pub names: BTreeMap<String, String>,
    /// The team is locked: only its owners get in.
    pub locked: bool,
}

impl InTeam {
    /// Just joined or moved into `pin`'s team: nothing taken yet.
    pub fn new(pin: TeamPin) -> Self {
        Self { pin, roster: None, names: Default::default(), locked: false }
    }
}

/// What a hosted machine is for (control's enrollment says `purpose`).
/// A purpose only ever closes: a box that hears [`Purpose::Deploy`] or
/// [`Purpose::Snapshot`] never stops being one, and one that hears the
/// other too is [`Purpose::Both`] ([`Purpose::or`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// A workspace for its project's people.
    People,
    /// A box made for one deploy's run (M219): nobody gets in, and it
    /// takes that run only.
    Deploy,
    /// A box made to build a workspace's snapshot (M263): it takes no
    /// runs or sessions, and after its setup it wipes itself for the
    /// snapshot.
    Snapshot,
    /// Told both, as the file's `deploy` and `builder` flags both set:
    /// nobody gets in, as a deploy's box; it takes nothing and wipes
    /// itself after its setup, as a snapshot's. Written back with both
    /// flags, so a daemon from before decides the same.
    Both,
}

impl Purpose {
    /// From the file's flags.
    fn from_flags(deploy: bool, builder: bool) -> Self {
        match (deploy, builder) {
            (false, false) => Self::People,
            (true, false) => Self::Deploy,
            (false, true) => Self::Snapshot,
            (true, true) => Self::Both,
        }
    }

    /// The file's flags: `deploy`, `builder`.
    fn flags(self) -> (bool, bool) {
        (self.deploys(), self.builds_snapshot())
    }

    /// This purpose, told `told` by a refresh: each flag once set stays
    /// set, so a box only ever closes (a deploy's box told it's a
    /// snapshot's, or the other way round, is both).
    pub fn or(self, told: Self) -> Self {
        let (d, b) = (self.flags(), told.flags());
        Self::from_flags(d.0 || b.0, d.1 || b.1)
    }

    /// A deploy's box: nobody gets in, and it takes one deploy.
    pub fn deploys(self) -> bool {
        matches!(self, Self::Deploy | Self::Both)
    }

    /// A snapshot's builder: it takes no runs or sessions, and wipes
    /// itself after its setup.
    pub fn builds_snapshot(self) -> bool {
        matches!(self, Self::Snapshot | Self::Both)
    }
}

/// What a hosted machine pinned at enrollment (M178).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostedPin {
    pub cert: arugula_e2e::hosted::HostedCert,
    pub delegation: arugula_e2e::hosted::Delegation,
    /// Control's word that the delegation ended: the earliest it's heard. A
    /// refresh never takes it away.
    pub closed: Vec<arugula_e2e::hosted::DelegationClosed>,
    pub purpose: Purpose,
    /// The project's team, when the delegation's owner is a team: its pin
    /// and its roster as control last sent it (Arugula #2308). None when an
    /// account owns the project.
    pub team: Option<InTeam>,
    /// The passkey logs of its project's people, by account, as control
    /// sent them, each only ever extended by a refresh
    /// (`arugula_e2e::passkey::extends`): what a deploy's approval (DK4,
    /// `arugula_e2e::deploy::check_apply`) and the project's standing grant
    /// for runs and its revokes (DK6, `arugula_e2e::project_grant::check`)
    /// are checked against. Before DK6 only a deploy's box got them.
    pub passkey_logs: BTreeMap<String, arugula_e2e::passkey::Log>,
    /// With them: which origins may use each RP's passkeys, the first set
    /// control sent and since then only what every refresh also sent.
    /// `None` until control sends one: then no origin counts here.
    pub passkey_origins: Option<arugula_e2e::passkey::Origins>,
}

impl MachineKind {
    /// The team checked here, whichever kind holds one.
    pub fn team(&self) -> Option<&InTeam> {
        match self {
            Self::Personal => None,
            Self::Team(t) => Some(t),
            Self::Hosted(h) => h.team.as_ref(),
        }
    }

    pub fn team_mut(&mut self) -> Option<&mut InTeam> {
        match self {
            Self::Personal => None,
            Self::Team(t) => Some(t),
            Self::Hosted(h) => h.team.as_mut(),
        }
    }
}

impl Saved {
    /// The account root pinned at join; none when it joined on control's
    /// word (aru-141).
    pub fn trust(&self) -> Option<&Trust> {
        match &self.root {
            Root::Pinned(t) => Some(t),
            Root::Control(_) => None,
        }
    }

    pub fn trust_mut(&mut self) -> Option<&mut Trust> {
        match &mut self.root {
            Root::Pinned(t) => Some(t),
            Root::Control(_) => None,
        }
    }

    /// Joined on control's word (aru-141): no root, so no devices.
    pub fn by_control(&self) -> Option<&ByControl> {
        match &self.root {
            Root::Control(b) => Some(b),
            Root::Pinned(_) => None,
        }
    }

    /// What tells this enrollment from another, for what control said of
    /// it ([`Dropped::cert`]) and telemetry: the certificate's signature,
    /// or, joined on control's word, the key and when it joined.
    pub fn enrollment(&self) -> String {
        match &self.root {
            Root::Pinned(_) => self.cert.sig.clone(),
            Root::Control(b) => format!("control:{}:{}", self.cert.device, b.at),
        }
    }

    /// The team this machine checks: a team machine's own, or the team
    /// whose project a hosted machine is enrolled under. None for a
    /// personal machine, and for a hosted machine of an account's project.
    pub fn team(&self) -> Option<&InTeam> {
        self.kind.team()
    }

    pub fn team_mut(&mut self) -> Option<&mut InTeam> {
        self.kind.team_mut()
    }

    /// What to call the team it's in, if it's a team's: the roster's
    /// name, else the pinned id; or, joined on control's word, the name
    /// control gave.
    pub fn team_name(&self) -> Option<String> {
        let said = self.by_control().and_then(|b| b.team.as_ref());
        match (self.team(), said) {
            (Some(InTeam { roster: Some(r), .. }), _) => Some(r.name.clone()),
            (Some(t), Some(s)) if s.id == t.pin.team => Some(s.name.clone()),
            (Some(t), _) => Some(t.pin.team.clone()),
            (None, Some(s)) => Some(s.name.clone()),
            (None, None) => None,
        }
    }

    /// The team's id, if it's a team's: the pinned one, or, joined on
    /// control's word, the one control gave. Its projects' sessions are
    /// what the team's members watch here (Arugula #1162).
    pub fn team_id(&self) -> Option<String> {
        match (self.team(), self.by_control()) {
            (Some(t), _) => Some(t.pin.team.clone()),
            (None, Some(b)) => b.team.as_ref().map(|t| t.id.clone()),
            (None, None) => None,
        }
    }

    /// Whether its team is locked, and the roster held that says who the
    /// team's owners are (Arugula #2347): the team it checks
    /// ([`Self::team`]), or, joined into one on control's word with no pin,
    /// what control's last refresh said of it.
    pub fn team_lock(&self) -> (bool, Option<&Roster>) {
        match (self.team(), self.by_control()) {
            (Some(t), _) => (t.locked, t.roster.as_ref()),
            (None, Some(b)) if b.team.is_some() => (b.locked, b.roster.as_deref()),
            _ => (false, None),
        }
    }

    /// The team's pin, when there is a team.
    pub fn team_pin(&self) -> Option<&TeamPin> {
        self.team().map(|t| &t.pin)
    }

    /// The team's roster as control last sent it, when there is one.
    pub fn roster(&self) -> Option<&Roster> {
        self.team()?.roster.as_ref()
    }

    /// What a hosted machine pinned, on one.
    pub fn hosted(&self) -> Option<&HostedPin> {
        match &self.kind {
            MachineKind::Hosted(h) => Some(h),
            _ => None,
        }
    }

    pub fn hosted_mut(&mut self) -> Option<&mut HostedPin> {
        match &mut self.kind {
            MachineKind::Hosted(h) => Some(h),
            _ => None,
        }
    }

    pub fn is_hosted(&self) -> bool {
        matches!(self.kind, MachineKind::Hosted(_))
    }

    /// What a hosted machine is for; nothing on another kind.
    pub fn purpose(&self) -> Option<Purpose> {
        self.hosted().map(|h| h.purpose)
    }
}

/// `control.json` as every release has written it: [`Saved`] with the
/// kind spread over optional fields and flags. Reading maps it onto one
/// [`MachineKind`], refusing what no kind can be; writing spreads it back
/// out, so the file stays readable by a daemon from before #672.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct OnDisk {
    url: String,
    /// Required by every daemon from before aru-141: a file joined on
    /// control's word leaves it out, so they refuse it rather than read it
    /// as an account's with no devices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trust: Option<Trust>,
    cert: Cert,
    /// Joined on control's word (aru-141), with no `trust`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by_control: Option<ByControl>,
    #[serde(default)]
    certs: Vec<Cert>,
    #[serde(default)]
    revocations: Vec<Revocation>,
    /// A team's machine (M19): the team and its founder, pinned at join.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    team: Option<TeamPin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roster: Option<Roster>,
    /// Read, not kept: members' certificates, members taken out (with
    /// theirs) and an owner's signed lock, which a machine checked a team's
    /// roster and lock by until Arugula #2334. Since then it takes them on
    /// control's word, so these are written empty. (`seen`, the stamps of
    /// when it first saw each certificate, is passed over the same way.)
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    team_certs: AccountCerts,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    former_members: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    team_names: BTreeMap<String, String>,
    #[serde(default)]
    locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lock: Option<TeamLock>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    peers: BTreeMap<String, PeerCerts>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shared_teams: BTreeMap<String, SharedTeam>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    held_teams: BTreeMap<String, SharedTeam>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    held_peers: BTreeMap<String, PeerCerts>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    login: String,
    #[serde(default)]
    moved_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hosted: Option<OnDiskHosted>,
}

/// [`HostedPin`] as written: the purpose as the `deploy` and `builder`
/// flags, and the project's team in the file's team fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct OnDiskHosted {
    cert: arugula_e2e::hosted::HostedCert,
    delegation: arugula_e2e::hosted::Delegation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    closed: Vec<arugula_e2e::hosted::DelegationClosed>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    deploy: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    builder: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    passkey_logs: BTreeMap<String, arugula_e2e::passkey::Log>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passkey_origins: Option<arugula_e2e::passkey::Origins>,
}

/// What a file that doesn't load means, for the log: the daemon runs as
/// not joined, and how to get out of it.
const NOT_LOADED: &str = "this machine runs as not joined, letting nobody in through control; `arugulad leave` forgets the file, then `arugulad join` again";
const NOT_LOADED_HOSTED: &str =
    "this machine runs as not joined, letting nobody in and enrolling nothing; rebuild the workspace";

impl TryFrom<OnDisk> for Saved {
    type Error = anyhow::Error;

    fn try_from(d: OnDisk) -> anyhow::Result<Self> {
        use arugula_e2e::hosted::Owner;
        if let (Some(_), None, None) = (&d.trust, &d.by_control, &d.hosted) {
            return Ok(Self::from_pinned(d));
        }
        let root = match (d.trust, d.by_control) {
            // A hosted box: the account or team founder its delegation
            // names, which lets nobody in.
            (Some(t), None) => Root::Pinned(t),
            (None, Some(b)) => {
                // Control's word lets nobody in by certificate: a hosted
                // pin, or certificates or peers beside it, are a file
                // something else wrote. A team's pin, roster and names are
                // control's word too (a move pins one, Arugula #2308).
                anyhow::ensure!(
                    d.hosted.is_none()
                        && d.certs.is_empty()
                        && d.revocations.is_empty()
                        && d.peers.is_empty()
                        && d.team_certs.is_empty()
                        && d.former_members.is_empty(),
                    "control.json joined on control's word also holds a hosted pin or certificates; not loading it: {NOT_LOADED}"
                );
                Root::Control(b)
            }
            (Some(_), Some(_)) => {
                bail!("control.json both pins a root and joined on control's word; not loading it: {NOT_LOADED}")
            }
            (None, None) => {
                bail!("control.json pins no root and didn't join on control's word; not loading it: {NOT_LOADED}")
            }
        };
        let team = match d.team {
            Some(pin) => Some(InTeam { pin, roster: d.roster, names: d.team_names, locked: d.locked }),
            None => {
                // A roster with no pin was checked against nothing: it
                // lets nobody in. A lock or members' certificates
                // without one are as meaningless.
                anyhow::ensure!(
                    d.roster.is_none()
                        && d.team_certs.is_empty()
                        && d.former_members.is_empty()
                        && d.team_names.is_empty()
                        && !d.locked
                        && d.lock.is_none(),
                    "control.json holds a team's roster, certificates or lock with no team pinned; not loading it: {}",
                    if d.hosted.is_some() { NOT_LOADED_HOSTED } else { NOT_LOADED }
                );
                None
            }
        };
        let kind = match d.hosted {
            None => team.map_or(MachineKind::Personal, MachineKind::Team),
            Some(h) => {
                let purpose = Purpose::from_flags(h.deploy, h.builder);
                match (h.delegation.owner(), &team) {
                    (Some(Owner::Team(id)), Some(t)) if t.pin.team == id => {}
                    (Some(Owner::Account(_)), None) => {}
                    (None, _) => {
                        bail!("control.json's hosted delegation names no owner; not loading it: {NOT_LOADED_HOSTED}")
                    }
                    _ => bail!(
                        "control.json's team isn't the hosted delegation's owner; not loading it: {NOT_LOADED_HOSTED}"
                    ),
                }
                MachineKind::Hosted(HostedPin {
                    cert: h.cert,
                    delegation: h.delegation,
                    closed: h.closed,
                    purpose,
                    team,
                    passkey_logs: h.passkey_logs,
                    passkey_origins: h.passkey_origins,
                })
            }
        };
        Ok(Self {
            url: d.url,
            root,
            cert: d.cert,
            certs: d.certs,
            revocations: d.revocations,
            kind,
            peers: d.peers,
            shared_teams: d.shared_teams,
            held_teams: d.held_teams,
            held_peers: d.held_peers,
            login: d.login,
            moved_at: d.moved_at,
        })
    }
}

impl Saved {
    /// A machine that pinned its account's root at join (aru-055), as it
    /// loads since device keys went (Arugula #2308): joined on control's
    /// word, as `arugulad join --token` is. It keeps its control, key,
    /// account and login, the team it's in (its pin, roster, names and
    /// whether it's locked, which control's next answer replaces) and the
    /// teams sessions were shared with. Devices' certificates and removals,
    /// its own, its team's members' and people's, go: nobody gets in by them
    /// now. Written back as it now is, which a daemon from before can't
    /// read.
    fn from_pinned(d: OnDisk) -> Self {
        let team = d.team.as_ref().map(|pin| wire::JoinedTeam {
            id: pin.team.clone(),
            name: d.roster.as_ref().map_or_else(|| pin.team.clone(), |r| r.name.clone()),
        });
        Self {
            url: d.url,
            root: Root::Control(ByControl::new(d.cert.created, team)),
            cert: d.cert,
            certs: vec![],
            revocations: vec![],
            kind: d.team.map_or(MachineKind::Personal, |pin| {
                MachineKind::Team(InTeam {
                    roster: d.roster.filter(|r| r.team == pin.team),
                    names: d.team_names,
                    locked: d.locked,
                    ..InTeam::new(pin)
                })
            }),
            peers: Default::default(),
            shared_teams: d.shared_teams,
            held_teams: d.held_teams,
            held_peers: Default::default(),
            login: d.login,
            moved_at: d.moved_at,
        }
    }
}

impl From<Saved> for OnDisk {
    fn from(s: Saved) -> Self {
        let (team, hosted) = match s.kind {
            MachineKind::Personal => (None, None),
            MachineKind::Team(t) => (Some(t), None),
            MachineKind::Hosted(h) => (
                h.team,
                Some(OnDiskHosted {
                    cert: h.cert,
                    delegation: h.delegation,
                    closed: h.closed,
                    deploy: h.purpose.deploys(),
                    builder: h.purpose.builds_snapshot(),
                    passkey_logs: h.passkey_logs,
                    passkey_origins: h.passkey_origins,
                }),
            ),
        };
        let (team, roster, team_names, locked) = match team {
            Some(t) => (Some(t.pin), t.roster, t.names, t.locked),
            None => (None, None, Default::default(), false),
        };
        let (trust, by_control) = match s.root {
            Root::Pinned(t) => (Some(t), None),
            Root::Control(b) => (None, Some(b)),
        };
        Self {
            url: s.url,
            trust,
            cert: s.cert,
            by_control,
            certs: s.certs,
            revocations: s.revocations,
            team,
            roster,
            team_certs: Default::default(),
            former_members: Default::default(),
            team_names,
            locked,
            lock: None,
            peers: s.peers,
            shared_teams: s.shared_teams,
            held_teams: s.held_teams,
            held_peers: s.held_peers,
            login: s.login,
            moved_at: s.moved_at,
            hosted,
        }
    }
}

/// A team sessions here were shared with (M30), as control last said it
/// (Arugula #2334). A `control.json` from before also holds its members'
/// certificates, members taken out and an owner's signed lock (`certs`,
/// `former`, `lock`): they're read past, and not written again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedTeam {
    pub roster: Roster,
    /// Members' names as they set them (#208).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    #[serde(default)]
    pub locked: bool,
    /// The team's pin from the grant `roster` was taken for (none in a
    /// `control.json` from before it was kept): a later grant pinning
    /// another founder starts over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<TeamPin>,
}

/// Take a move (#100) on control's word ([`Move::on_controls_word`], aru-141,
/// Arugula #1004): into a team, between teams, or back to the account,
/// as control says, as a team's roster is: control decides who reaches a
/// machine. One a device signed isn't taken: since device keys went
/// (Arugula #2308) nothing here checks a device's signature. One no newer
/// than the last it took is a replay (or the same one again). True if it put
/// the machine into a team (from none, or from another): the caller turns
/// typing through control off before the move counts, unless the owner
/// said ([`remote_input_as_moved`]).
fn take_move(saved: &mut Saved, m: Move) -> bool {
    if m.at <= saved.moved_at {
        return false;
    }
    // A hosted machine is a project's, not an account's (its refresh
    // never asks for moves): one that reached it anyway changes nothing.
    if saved.is_hosted() {
        warn!(by = m.by, "a move from control reached a hosted machine; ignoring it");
        return false;
    }
    let by_control = m.on_controls_word();
    if !by_control {
        warn!(by = m.by, "a move from control is a device's, not control's word; ignoring it");
        return false;
    }
    let mut into_team = false;
    if saved.team_pin() != m.team.as_ref() {
        info!(team = m.team.as_ref().map(|p| p.team.as_str()), by_control, "moved");
        // Into a team: its roster is fetched from scratch. Out of one:
        // nothing of it stays.
        into_team = m.team.is_some();
        saved.kind = m.team.map_or(MachineKind::Personal, |pin| MachineKind::Team(InTeam::new(pin)));
    }
    saved.moved_at = m.at;
    into_team
}

/// A move into a team, as a refresh takes it (Arugula issue
/// iss_d8ce0c357cf0902c51dec39378ef7a1b): typing through control off,
/// unless the owner said, as a team join is
/// ([`arugula_proto::sharing::joined_sets`]). Written before the refresh
/// saves the move or builds on it, so the machine is never in a team with
/// typing on that nobody chose; if it can't be written, the refresh fails
/// and the move waits for the next.
fn remote_input_as_moved(state_dir: &Path) -> anyhow::Result<()> {
    use arugula_proto::sharing;
    if let Some(on) = sharing::joined_sets(sharing::remote_input_said(state_dir)) {
        sharing::set_remote_input(state_dir, on).with_context(|| format!("couldn't write {}", sharing::FILE))?;
        info!("moved into a team: typing through control is off until the owner turns it on here");
    }
    Ok(())
}

/// The team's roster, members' names and lock as a refresh takes control's
/// answer (Arugula #2308): control's word, as a hosted box takes its
/// project's (`crate::hosted::trust::saved_from`). The newest roster of its
/// team it sends, when it's newer than the one held, and locked or not as
/// it says (aru-141, Arugula #1005). Nothing in it is checked against a
/// device: a roster's signature and members' certificates aren't read.
fn take_team(saved: &mut Saved, t: wire::TeamAnswer) {
    let Some(team) = saved.kind.team_mut() else { return take_team_said(saved, t) };
    if t.team.as_ref().is_some_and(|p| p.team != team.pin.team) {
        warn!(team = team.pin.team, "control answered for another team; keeping the one held");
        return;
    }
    if let Some(r) = newer_roster(team.roster.as_ref(), t.rosters, &team.pin.team) {
        team.roster = Some(r);
    }
    let mut names = t.names;
    names.retain(|a, _| team.roster.as_ref().is_some_and(|r| r.member(a).is_some()));
    team.names = names;
    team.locked = t.locked;
}

/// [`take_team`] for a machine joined into a team on control's word, which
/// holds no pin (Arugula #2347): the newest roster of the team control said
/// it joined, and whether it's locked, so the machine keeps the team's lock
/// itself.
fn take_team_said(saved: &mut Saved, t: wire::TeamAnswer) {
    let Root::Control(ByControl { team: Some(joined), roster, locked, .. }) = &mut saved.root else { return };
    if t.team.as_ref().is_some_and(|p| p.team != joined.id) {
        warn!(team = joined.id, "control answered for another team; keeping the one held");
        return;
    }
    if let Some(r) = newer_roster(roster.as_deref(), t.rosters, &joined.id) {
        *roster = Some(Box::new(r));
    }
    *locked = t.locked;
}

/// The roster of `team` to take from control's answer (`got`) over the
/// one held, if any (Arugula #2308, #2334): control's newest well-formed
/// version of that team, when it's newer than `held`. Nothing in it is
/// checked against a device: a version's signer and signature, and the
/// versions before it, aren't read, so a first look takes the newest
/// directly. A roster never goes back: an older version, or another at the
/// version held, isn't taken.
fn newer_roster(held: Option<&Roster>, got: Vec<Roster>, team: &str) -> Option<Roster> {
    let newest = got.into_iter().filter(|r| r.team == team && r.well_formed()).max_by_key(|r| r.version)?;
    match held {
        Some(h) if newest.version < h.version || (newest.version == h.version && newest != *h) => {
            warn!(
                team,
                held = h.version,
                got = newest.version,
                "control's newest roster isn't newer than the one held; keeping it"
            );
            None
        }
        Some(h) if newest.version == h.version => None,
        _ => Some(newest),
    }
}

/// The members of each team a session here was shared with (M30), and
/// their role there: a viewer's as a viewer, anyone else's as an editor;
/// only owners while the team is locked, and never this machine's own
/// account (it's the owner).
fn shared_team_roles(saved: &Saved, acl: &Acl) -> HashMap<String, HashMap<String, Role>> {
    let grants = acl.list();
    let mut out: HashMap<String, HashMap<String, Role>> = HashMap::new();
    for (team, t) in &saved.shared_teams {
        if !grants.iter().any(|g| g.principal == format!("team:{team}")) {
            continue;
        }
        let roles = out.entry(team.clone()).or_default();
        for m in &t.roster.members {
            if m.account == saved.cert.account || (t.locked && m.role != TeamRole::Owner) {
                continue;
            }
            roles.insert(
                format!("account:{}", m.account),
                if m.role == TeamRole::Viewer { Role::Viewer } else { Role::Editor },
            );
        }
    }
    out
}

/// The accounts this machine lets in, for control to route (it routes
/// only those it would anyway): those whose devices get in, and, since
/// aru-141 (Arugula #1004), everyone a session here is shared with and
/// the members of the teams one is shared with, whose people reach it
/// with control's machine tokens rather than by a device certificate.
/// A deploy's box lets nobody in.
fn let_in(e: &Enrolled, acl: &Acl) -> Vec<String> {
    let mut a = e.accounts();
    if e.admits_links_and_guests() {
        a.extend(acl.list().iter().filter_map(|g| g.principal.strip_prefix("account:").map(str::to_owned)));
        a.extend(
            e.team_roles
                .keys()
                .chain(e.shared_roles.values().flat_map(|r| r.keys()))
                .filter_map(|id| id.strip_prefix("account:").map(str::to_owned)),
        );
    }
    a.sort();
    a.dedup();
    a
}

/// Teams sessions were shared with (M30), as a refresh takes control's
/// answer (`got`) for each team in `pins`, over what was in use (`prev`)
/// and held (`held`): each team's roster as [`newer_roster`] takes it, its
/// members' names, and locked or not as control says (aru-141). A team
/// control leaves out doesn't let anyone in, but is held as it was for when
/// control sends it again. In use, then held.
fn take_shared(
    prev: &BTreeMap<String, SharedTeam>,
    held: &BTreeMap<String, SharedTeam>,
    pins: &BTreeMap<String, TeamPin>,
    mut got: BTreeMap<String, wire::SharedTeamAnswer>,
) -> (BTreeMap<String, SharedTeam>, BTreeMap<String, SharedTeam>) {
    let (mut out, mut still_held) = (BTreeMap::new(), BTreeMap::new());
    for (team, pin) in pins {
        // What's held, unless it was taken for another founder's pin.
        let last = prev.get(team).or_else(|| held.get(team)).filter(|h| h.pin.as_ref().is_none_or(|p| p == pin));
        let Some(g) = got.remove(team) else {
            if let Some(h) = last {
                still_held.insert(team.clone(), h.clone());
            }
            continue;
        };
        let roster = match (newer_roster(last.map(|h| &h.roster), g.rosters, team), last) {
            (Some(r), _) => {
                info!(team, version = r.version, "took a shared team's roster on control's word");
                r
            }
            (None, Some(h)) => h.roster.clone(),
            (None, None) => continue,
        };
        let mut names = g.names;
        names.retain(|a, _| roster.member(a).is_some());
        out.insert(team.clone(), SharedTeam { roster, names, locked: g.locked, pin: Some(pin.clone()) });
    }
    (out, still_held)
}

/// A team grant's pin (`<founder device>.<founder's root>`).
fn team_pin(team: &str, root: &str) -> Option<TeamPin> {
    let (founder, founder_root) = root.split_once('.')?;
    Some(TeamPin { team: team.to_owned(), founder: founder.to_owned(), founder_root: founder_root.to_owned() })
}

pub use wire::PeerCerts;

/// Which push service an endpoint is at (its host), never the endpoint.
fn service(endpoint: &str) -> String {
    reqwest::Url::parse(endpoint).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

/// How a push through control went (#232), by subscription.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pushed {
    /// Subscriptions the push was for.
    pub matched: usize,
    /// Those control took to relay.
    pub relayed: usize,
    /// Those control refused: not someone it routes to this daemon.
    pub refused: usize,
}

pub struct Enrolled {
    pub saved: Saved,
    pub keys: Arc<DeviceKeys>,
    /// #399: this machine offers agents, so its teams' members' daemons get
    /// in to call them (and control is told to route those accounts).
    pub open_agents: bool,
    /// Team members' roles, which count on the sessions in the team's
    /// projects ([`Acl::role`]), as the roster control sent says (Arugula
    /// #2308): a team owner's too on a person's machine, where they're a
    /// teammate (Arugula #1180), not the owner. A member's machine token
    /// carries their role too, and holds it while its channel is open.
    pub team_roles: HashMap<String, Role>,
    /// Members of teams sessions were shared with, by team, and their role
    /// in it (M30).
    pub shared_roles: HashMap<String, HashMap<String, Role>>,
    /// Push subscriptions (M21) this daemon takes, and whose: those control
    /// vouches for (aru-141, [`Control::taken_subs`]).
    pub push: Vec<(Principal, PushSub)>,
    /// Control said at the last refresh that this is the team's box
    /// (Arugula #1182), so its team's owners own it.
    pub team_box: bool,
}

impl Enrolled {
    /// Who gets in, from what control said (aru-141, Arugula #2308): nobody
    /// by a device's certificate. People and other machines come with
    /// control's machine tokens (`e2e.rs`'s `serve_token`), and read-only
    /// links with their own keys ([`Control::link`]); this says which roles
    /// count for them here.
    fn build(saved: Saved, keys: Arc<DeviceKeys>, acl: &Acl, open_agents: bool, team_box: bool) -> Self {
        let team_box = Control::is_team_box_now(&saved, team_box);
        // A deploy's box (M219): nobody gets in, not even the project's
        // owners: it only takes its one deploy run, and goes after.
        if saved.purpose().is_some_and(Purpose::deploys) {
            return Self {
                saved,
                keys,
                open_agents: false,
                team_roles: HashMap::new(),
                shared_roles: HashMap::new(),
                push: Vec::new(),
                team_box,
            };
        }
        // Teams sessions were shared with: their members' roles, as
        // control's roster says (aru-141, Arugula #1004).
        let shared_roles = shared_team_roles(&saved, acl);
        // Its team's members by their roles in the roster control sent
        // (Arugula #2308), a locked team's owners alone. A hosted
        // workspace's editors have full use of it, as its owners do (Jake,
        // 2026-10-21); viewers watch. A team's owners own a machine that's
        // the team's; on a person's, they're teammates (Arugula #1180).
        let hosted = saved.is_hosted();
        let owns = |account: &str| account == saved.cert.account || hosted || team_box;
        let mut team_roles = HashMap::new();
        if let Some(t) = saved.team()
            && let Some(r) = &t.roster
        {
            for m in r.members.iter().filter(|m| !t.locked || m.role == TeamRole::Owner) {
                let role = match m.role {
                    TeamRole::Owner if owns(&m.account) => continue,
                    TeamRole::Editor if hosted => continue,
                    TeamRole::Owner => Role::Owner,
                    TeamRole::Editor => Role::Editor,
                    TeamRole::Viewer => Role::Viewer,
                };
                team_roles.insert(format!("account:{}", m.account), role);
            }
        }
        Self { saved, keys, open_agents, team_roles, shared_roles, push: Vec::new(), team_box }
    }

    /// Whether this machine is its team's own: a cloud workspace, or the
    /// team's box (Arugula #1182). There a team's owners own it; on a
    /// person's machine in a team they're teammates (Arugula #1180).
    pub(crate) fn the_teams(&self) -> bool {
        self.saved.is_hosted() || self.team_box
    }

    /// Whether an owner's role, the roster's or a machine token's, makes
    /// `account` this machine's owner: its own account always; anyone else
    /// on a machine that's the team's ([`Self::the_teams`]), or in no team,
    /// where control's word stands. A team owner on a teammate's machine
    /// sees it as a teammate does (Arugula #1180); managing the machine
    /// stays theirs in control.
    pub(crate) fn owner_role_owns(&self, account: &str) -> bool {
        account == self.saved.cert.account || self.the_teams() || self.saved.team_id().is_none()
    }

    /// Whether its team's lock keeps out `account`, come with a token of
    /// `role` (Arugula #2347): while it's locked only the team's owners get
    /// in here, whatever control minted. This machine's own account always
    /// does. A person's token must say owner, and so must the roster held,
    /// when there is one; another machine's token names no team role, so
    /// only the roster can let it in.
    pub(crate) fn locked_out(&self, account: &str, role: arugula_control_wire::machine_token::TokenRole) -> bool {
        use arugula_control_wire::machine_token::TokenRole;
        let (locked, roster) = self.saved.team_lock();
        if !locked || account == self.saved.cert.account {
            return false;
        }
        let says_owner = role.is_machine() || role == TokenRole::Owner;
        match roster {
            Some(r) => !says_owner || r.member(account).is_none_or(|m| m.role != TeamRole::Owner),
            None => role != TokenRole::Owner,
        }
    }

    /// A team's other owner (#386): an owner here as this machine's own
    /// account is, yet still someone to name, as `account:<id>`. Only
    /// someone [`Enrolled::build`] admits as the owner: the roster's other
    /// owners, on a team or hosted machine, locked or not; nobody on a
    /// deploy's box, where nobody gets in. What they may do is theirs:
    /// the Doc links' gate (`Cx::co_owner`, #1066) and the pushes by
    /// account ([`Control::to_push`]) read this, and a hosted workspace's
    /// editor isn't one ([`Self::as_owner`]).
    fn co_owner(&self, account: &str) -> Option<Principal> {
        if account == self.saved.cert.account || !self.the_teams() || self.saved.purpose().is_some_and(Purpose::deploys)
        {
            return None;
        }
        let t = self.saved.team()?;
        let m = t.roster.as_ref()?.member(account).filter(|m| m.role == TeamRole::Owner)?;
        let name = t.names.get(account).unwrap_or(&m.name).clone();
        Some(Principal::User { id: format!("account:{account}"), name, pic: None })
    }

    /// Someone [`Enrolled::build`] admits as the owner who isn't this
    /// machine's own account, named as themselves: a team's other owner
    /// ([`Self::co_owner`]), or a hosted workspace's editor, who has full
    /// use of it as its owners do, while its team isn't locked (native
    /// #705). For what's said about them (who reads a pane's thread,
    /// `crate::mux::People::as_owner`), not for what they may do, which
    /// stays [`Self::co_owner`]'s.
    fn as_owner(&self, account: &str) -> Option<Principal> {
        if let Some(p) = self.co_owner(account) {
            return Some(p);
        }
        if !self.saved.is_hosted()
            || account == self.saved.cert.account
            || self.saved.purpose().is_some_and(Purpose::deploys)
        {
            return None;
        }
        let t = self.saved.team().filter(|t| !t.locked)?;
        let m = t.roster.as_ref()?.member(account).filter(|m| m.role == TeamRole::Editor)?;
        let name = t.names.get(account).unwrap_or(&m.name).clone();
        Some(Principal::User { id: format!("account:{account}"), name, pic: None })
    }

    /// The accounts whose daemons get in for this machine's agents only
    /// (#399), while it offers some: the members of the teams sessions here
    /// are shared with, as control's rosters say (only owners of a locked
    /// one). Control mints their machines `agents` tokens for it, never
    /// their people's.
    fn agent_accounts(&self) -> Vec<String> {
        if !self.open_agents {
            return Vec::new();
        }
        let mut a: Vec<String> = self
            .saved
            .shared_teams
            .values()
            .flat_map(|t| t.roster.members.iter().filter(|m| !t.locked || m.role == TeamRole::Owner))
            .map(|m| m.account.clone())
            .filter(|a| *a != self.saved.cert.account)
            .collect();
        a.sort();
        a.dedup();
        a
    }

    /// The accounts of its team, as the roster control sent says, for
    /// control to route (only its owners while it's locked; nobody on a
    /// deploy's box): they get in with control's tokens, as their roles say.
    fn accounts(&self) -> Vec<String> {
        if !self.admits_links_and_guests() {
            return Vec::new();
        }
        let Some(t) = self.saved.team() else { return Vec::new() };
        let Some(r) = &t.roster else { return Vec::new() };
        let mut a: Vec<String> = r
            .members
            .iter()
            .filter(|m| (!t.locked || m.role == TeamRole::Owner) && m.account != self.saved.cert.account)
            .map(|m| m.account.clone())
            .collect();
        a.sort();
        a.dedup();
        a
    }

    /// Whether a read-only link's key or a guest's ssh invite gets in. A
    /// deploy's box admits no one, as [`Enrolled::build`] admits no roster
    /// there, and that includes links and guests: one made before the box
    /// was told it's a deploy's stops working then (purposes only close).
    /// The link or invite stays where it is.
    fn admits_links_and_guests(&self) -> bool {
        !self.saved.purpose().is_some_and(Purpose::deploys)
    }
}

impl std::fmt::Debug for Control {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Control").field("enrolled", &self.enrolled().is_some()).finish()
    }
}

/// This daemon's standing with control, shared with the channel handlers.
pub struct Control {
    state_dir: PathBuf,
    acl: Arc<Acl>,
    /// What a refresh found couldn't be saved: every refresh saves again,
    /// changed or not, until it can.
    unsaved: std::sync::atomic::AtomicBool,
    now: RwLock<Option<Arc<Enrolled>>>,
    /// `control.json`'s stamp as [`Control::reload`] last read it, taken
    /// before the read: where the watcher starts from.
    loaded: std::sync::Mutex<Option<std::time::SystemTime>>,
    /// `control.json` is there and couldn't be read at the last
    /// [`Control::reload`]: whether this machine is a team's, and who's in
    /// it, isn't known.
    unreadable: std::sync::atomic::AtomicBool,
    /// Bumped whenever the trusted set changes: open channels re-check
    /// their device and close if it's gone.
    pub changed: watch::Sender<u64>,
    /// Direct URLs to give the directory.
    pub direct_urls: Vec<String>,
    /// The control to join when nobody names one (`--control`, #207).
    pub default_url: String,
    /// Control said the account's devices changed: refresh now.
    nudge: tokio::sync::Notify,
    /// Refreshes started, counting from 1 (#232).
    started: std::sync::atomic::AtomicU64,
    /// The number of the last refresh that went through, set as it ends
    /// and nowhere else: [`Control::refresh_now`] waits on it.
    refreshed: watch::Sender<u64>,
    /// Control's word at the last refresh that this machine, in a team, is
    /// the team's box rather than its owner's (Arugula #1182). Not kept:
    /// until a refresh says so, it's its owner's.
    team_box: std::sync::atomic::AtomicBool,
    http: reqwest::Client,
    /// What control was last told about access.
    published: std::sync::Mutex<Option<wire::AccessList>>,
    /// Reached through a provider's proxy (a hosted sandbox, M20): no relay
    /// socket, so certificates are fetched more often instead of nudged.
    pub no_relay: bool,
    /// Every URL control says it answers at (#507), from `/control.json`:
    /// their pages may frame this daemon's blocks.
    control_urls: std::sync::Mutex<Vec<String>>,
    /// Teams the owner's browser pinned (#233), by id: `<founder
    /// device>.<founder's root>`, in `team-pins.json`. Their rosters are
    /// fetched and checked as a shared team's, so their members can be
    /// named; they let no one in.
    team_pins: RwLock<BTreeMap<String, String>>,
    /// Invites waiting for their person to be reachable (#233), in
    /// `person-invites.json`: tried again after each refresh, for a day.
    invites: std::sync::Mutex<Vec<Waiting>>,
    /// Held while they're tried: one try at a time, beside the refreshes.
    retrying: tokio::sync::Mutex<()>,
    /// How talking to control is going (#325).
    link: std::sync::Mutex<Link>,
    /// Where shared Docs are viewed, when and from which control it was read
    /// (`doc_viewer`).
    doc_info: std::sync::Mutex<Option<(std::time::Instant, String, String)>>,
    /// Whether this machine is working, for control (M180: a hosted
    /// daemon's `activity`, sent on the relay socket). `None` sends nothing.
    pub activity: watch::Sender<Option<String>>,
    /// The VM was resumed (M180): redial the relay now, not after backoff.
    resumed: tokio::sync::Notify,
    /// Bumped each time the relay socket comes up: what changed in control
    /// while this machine was away is caught up then (sessions' projects,
    /// Arugula #992).
    connects: watch::Sender<u64>,
    /// Resumes so far, for a dial that failed as one came (M182).
    resumes: std::sync::atomic::AtomicU64,
    /// Holds on the relay's next dial ([`Control::hold_dial`]): a hosted box
    /// looks for a newer daemon before it dials in (Arugula #1284).
    holds: watch::Sender<u32>,
    /// The hub's keys and the machine tokens already taken (aru-141).
    tokens: crate::machine_token::Verifier,
    /// Control's word that some machine tokens' access ended
    /// (`tokens.ended`), each kept as long as one of those tokens could
    /// still open a channel ([`ENDED_KEPT`]).
    ended: std::sync::Mutex<Vec<(std::time::Instant, TokensEnded)>>,
    /// Characters' credentials (Arugula #1910): what a character's
    /// session's calls carry.
    credentials: crate::acting::Credentials,
}

/// How talking to control is going, for [`State`].
#[derive(Debug, Default, Clone)]
struct Link {
    /// The relay socket is up.
    relay: bool,
    /// When control last answered (a refresh, or the relay coming up).
    seen_ms: Option<u64>,
    /// The last refresh's failure, until one works.
    refresh_error: Option<String>,
    /// The last relay dial's failure, until one works.
    relay_error: Option<String>,
    dropped: Option<Dropped>,
}

/// Control said it has no such machine (#325): `<state>/control-dropped.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dropped {
    pub url: String,
    /// `account` or `team`.
    pub kind: String,
    /// The team's name, or the account's login ("" when not known).
    pub name: String,
    /// What control said.
    pub said: String,
    /// When this daemon first heard it (ms since the epoch).
    pub at_ms: u64,
    /// The enrollment's certificate signature: a new join's differs.
    pub cert: String,
}

/// This machine's standing with control (#325): `/api/host`'s
/// `control_state`.
pub use arugula_proto::hosts::ControlState as State;

/// Who a saved enrollment belongs to: `account` or `team`, and its name.
fn kind_name(s: &Saved) -> (&'static str, String) {
    match s.team_name() {
        Some(t) => ("team", t),
        None => ("account", s.login.clone()),
    }
}

/// The state from what's saved and how the link is going.
fn state_of(saved: Option<&Saved>, link: &Link, no_relay: bool) -> State {
    let dropped = link.dropped.as_ref().filter(|d| saved.is_none_or(|s| s.enrollment() == d.cert));
    if let Some(d) = dropped {
        return State {
            state: "dropped".into(),
            url: Some(d.url.clone()),
            kind: Some(d.kind.clone()),
            name: Some(d.name.clone()),
            seen_ms: link.seen_ms,
            said: Some(d.said.clone()),
            dropped_ms: Some(d.at_ms),
            ..Default::default()
        };
    }
    let Some(s) = saved else { return State { state: "not_joined".into(), ..Default::default() } };
    let (kind, name) = kind_name(s);
    let connected = if no_relay { link.seen_ms.is_some() && link.refresh_error.is_none() } else { link.relay };
    State {
        state: "joined".into(),
        url: Some(s.url.clone()),
        id: Some(s.cert.device.clone()),
        kind: Some(kind.into()),
        name: Some(name),
        connected,
        seen_ms: link.seen_ms,
        error: link.refresh_error.clone().or_else(|| link.relay_error.clone().filter(|_| !link.relay)),
        ..Default::default()
    }
}

/// Control refused this daemon's signature (a 401), and what it said.
#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "control doesn't know this daemon any more ({}); run `arugulad join` again", self.0)
    }
}

impl std::error::Error for Refused {}

/// Control answered a POST with something other than success: its status,
/// and what it said ([`Control::post_signed`]).
#[derive(Debug)]
pub struct Answered(pub u16, pub String);

impl std::fmt::Display for Answered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.1, self.0)
    }
}

impl std::error::Error for Answered {}

fn read_dropped(dir: &Path) -> Option<Dropped> {
    serde_json::from_slice(&std::fs::read(dir.join(DROPPED_FILE)).ok()?).ok()
}

/// Note who's removing `control.json` on purpose, for the running daemon's log.
fn note_left(dir: &Path, by: &str) {
    let note = serde_json::json!({ "by": by, "at_ms": now_ms() });
    if let Err(e) = crate::store::write_atomic(&dir.join(LEFT_FILE), note.to_string().as_bytes()) {
        warn!(error = %e, "can't note why control.json goes");
    }
}

/// An invite pushed to nobody yet (#233): its person hasn't accepted the
/// share, or control didn't answer in time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    /// Whom, by principal id.
    pub who: String,
    /// Into which session: once they can't read it (revoked), it's not
    /// sent. (`None`: kept from before this was.)
    #[serde(default)]
    pub session: Option<arugula_core::SessionId>,
    pub pane: u32,
    pub title: String,
    pub body: String,
    pub extra: serde_json::Value,
    /// When it was made (ms); a day later it stops waiting.
    pub at: u64,
}

/// How long an invite waits for its person (#233).
const INVITE_WAIT_MS: u64 = 24 * 3600 * 1000;

/// The waiting invites on disk: [`INVITES_FILE`], or, until it exists, a
/// list left in [`OLD_INVITES_FILE`] by a daemon before native #677, moved
/// into its own file at once so the host list's next save can't drop it.
/// The host list's own format there (`{"invites": [...]}`) isn't a list and
/// is left alone.
fn load_waiting(state_dir: &Path) -> Vec<Waiting> {
    if let Ok(bytes) = std::fs::read(state_dir.join(INVITES_FILE)) {
        return serde_json::from_slice(&bytes).unwrap_or_default();
    }
    let Some(old) = std::fs::read(state_dir.join(OLD_INVITES_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Waiting>>(&b).ok())
        .filter(|l| !l.is_empty())
    else {
        return Vec::new();
    };
    let r = serde_json::to_vec_pretty(&old)
        .map_err(std::io::Error::other)
        .and_then(|b| crate::store::write_atomic(&state_dir.join(INVITES_FILE), &b));
    if let Err(e) = r {
        warn!(error = %e, "can't move the waiting invites into their own file");
    }
    old
}

/// What the access view (Arugula #681) reads of an enrollment:
/// [`Control::roster_view`].
#[derive(Debug, Clone, Default)]
pub struct RosterView {
    /// A hosted machine: who gets in is its project's people.
    pub hosted: bool,
    /// The team's box (Arugula #1182): its team's owners own it, as on a
    /// cloud workspace; on a person's machine they're teammates (#1180).
    pub team_box: bool,
    /// What a hosted machine is for (`people`, `deploy`, `snapshot`,
    /// `both`); nothing on another kind.
    pub purpose: Option<String>,
    /// A deploy's box: nobody gets in, as [`Enrolled::build`] decides. A
    /// snapshot's box admits its project's people as a workspace does;
    /// only control's routing keeps them out of it.
    pub nobody: bool,
    /// A team machine's team (pinned at join), roster checked or not yet.
    pub team_id: Option<String>,
    /// This machine's own account (a hosted team machine's: the founder's).
    pub account: String,
    /// Its login on control, once control said.
    pub login: String,
    /// Its device id in control's directory.
    pub device: String,
    /// That control's URL.
    pub url: String,
    /// Its own team's roster, as last checked.
    pub team: Option<RosterTeam>,
    /// Teams sessions were shared with (M30), by id, as checked.
    pub shared: BTreeMap<String, RosterTeam>,
}

#[derive(Debug, Clone, Default)]
pub struct RosterTeam {
    pub id: String,
    pub name: String,
    /// Locked: only its owners get in.
    pub locked: bool,
    pub members: Vec<RosterMember>,
}

#[derive(Debug, Clone)]
pub struct RosterMember {
    pub account: String,
    /// As they set it (#208), else the roster's word.
    pub name: String,
    pub role: TeamRole,
}

/// Someone a roster this daemon checked names (#233): its own team's, or
/// a team's the owner pinned or shared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub account: String,
    pub root: String,
    pub name: String,
    pub role: TeamRole,
}

/// `control.json` in `dir`: none, the enrollment it holds, or why it
/// doesn't load (which a daemon treats as not joined, and a hosted box's
/// enrollment stops at).
pub fn read_saved(dir: &Path) -> anyhow::Result<Option<Saved>> {
    match std::fs::read(dir.join(FILE)) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b).context("control.json")?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// The control `control.json` in `dir` joins, and its enrolment's
/// certificate signature, for telemetry's report from another process.
pub fn joined_in(dir: &Path) -> Option<(String, String)> {
    read_saved(dir).ok().flatten().map(|s| (s.url.trim_end_matches('/').to_owned(), s.enrollment()))
}

/// Telemetry's reports (M101) are signed as this daemon, when it's joined
/// to the control they go to.
impl crate::telemetry::Signer for Control {
    fn joined(&self) -> Option<(String, String)> {
        let e = self.enrolled()?;
        Some((e.saved.url.trim_end_matches('/').to_owned(), e.saved.enrollment()))
    }

    fn sign_post(&self, path: &str, body: &[u8]) -> Option<String> {
        let e = self.enrolled()?;
        Some(self.sign(&e, "POST", path, body))
    }
}

pub fn write_saved(dir: &Path, s: &Saved) -> anyhow::Result<()> {
    crate::store::write_atomic(&dir.join(FILE), &serde_json::to_vec_pretty(s)?)?;
    Ok(())
}

/// An HTTP client for control. It says it reads `app` certificates (the
/// desktop app's devices), which control leaves out of lists for daemons
/// from before them.
pub fn control_http() -> reqwest::ClientBuilder {
    let mut h = reqwest::header::HeaderMap::new();
    h.insert(wire::FEATURES_HEADER, reqwest::header::HeaderValue::from_static(wire::APP_DEVICES));
    crate::roots::http().default_headers(h)
}

/// A request signature for control: see control's `auth.rs`. It covers the
/// method, path and query, the time, a fresh nonce and the body's hash.
pub fn auth_header(keys: &DeviceKeys, method: &str, path_and_query: &str, body: &[u8]) -> String {
    arugula_e2e::cert::request_auth(keys, method, path_and_query, body)
}

pub(crate) const AUTH: &str = "x-arugula-auth";

/// What a control from before credentials gets for `a`: a session's calls
/// go as the machine's, as before; a call's talker's are refused, since
/// the machine's grants are more than its read-only credential's (Arugula
/// #2004).
fn old_control(a: &Acting) -> Result<Option<String>, CloudRefused> {
    match a.call {
        None => Ok(None),
        Some(_) => Err(CloudRefused::Said {
            status: 404,
            said: "this Arugula cloud can't give a call's talker its read-only credential yet".into(),
            reason: None,
        }),
    }
}

/// `req` with a character's credential (Arugula #1910), when it has one.
fn with_character(req: reqwest::RequestBuilder, token: Option<&str>) -> reqwest::RequestBuilder {
    match token {
        Some(t) => req.header(wire::sessions::CHARACTER_HEADER, t),
        None => req,
    }
}

/// What sharing a Doc says when this machine isn't in control, or its
/// control doesn't keep shared Docs (#1064).
const DOC_INFO_TTL: Duration = Duration::from_secs(600);
pub const DOC_NOT_JOINED: &str = "this machine hasn't joined control: sharing needs control";
pub const DOC_NO_LINKS: &str = "this control can't keep shared Docs yet";

impl Control {
    pub fn new(
        state_dir: &Path,
        direct_urls: Vec<String>,
        default_url: String,
        acl: Arc<Acl>,
        no_relay: bool,
    ) -> Arc<Self> {
        let me = Arc::new(Self {
            state_dir: state_dir.to_owned(),
            acl,
            unsaved: Default::default(),
            now: RwLock::new(None),
            loaded: Default::default(),
            unreadable: Default::default(),
            changed: watch::channel(0).0,
            direct_urls,
            default_url,
            nudge: tokio::sync::Notify::new(),
            started: Default::default(),
            refreshed: watch::channel(0).0,
            team_box: Default::default(),
            http: control_http().timeout(TRY_LIMIT).build().expect("http client"),
            published: Default::default(),
            no_relay,
            control_urls: Default::default(),
            team_pins: RwLock::new(
                std::fs::read(state_dir.join(PINS_FILE))
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default(),
            ),
            invites: std::sync::Mutex::new(load_waiting(state_dir)),
            retrying: Default::default(),
            link: std::sync::Mutex::new(Link { dropped: read_dropped(state_dir), ..Default::default() }),
            doc_info: Default::default(),
            activity: watch::channel(None).0,
            resumed: tokio::sync::Notify::new(),
            resumes: Default::default(),
            holds: watch::channel(0).0,
            tokens: Default::default(),
            ended: Default::default(),
            connects: watch::channel(0).0,
            credentials: Default::default(),
        });
        me.reload();
        me
    }

    /// This machine's standing with control now (#325).
    pub fn state(&self) -> State {
        let e = self.enrolled();
        state_of(e.as_ref().map(|e| &e.saved), &self.link.lock().unwrap(), self.no_relay)
    }

    /// Control dropped this machine and its enrollment is still saved here.
    fn dropped_now(&self) -> bool {
        self.enrolled().is_some() && self.state().is_dropped()
    }

    /// Set aside an enrollment control dropped, so the page can join again
    /// (#325): `control.json` moves to `control.json.dropped`. What control
    /// said stays until the new join is saved.
    pub fn forget_dropped(&self) -> anyhow::Result<()> {
        if !self.dropped_now() {
            return Ok(());
        }
        note_left(&self.state_dir, "joining again from the page, after control dropped it");
        std::fs::rename(self.state_dir.join(FILE), self.state_dir.join(format!("{FILE}.dropped")))?;
        info!(
            "joining again from the page: control dropped this machine, so its enrollment is set aside as control.json.dropped"
        );
        // Read again here; the watcher logs the note only if it got there first.
        self.reload();
        let _ = std::fs::remove_file(self.state_dir.join(LEFT_FILE));
        Ok(())
    }

    fn set_link(&self, f: impl FnOnce(&mut Link)) {
        f(&mut self.link.lock().unwrap());
    }

    /// Control answered 401: ask whether it has forgotten this machine
    /// ([`forgotten`]). If so, it's dropped (see [`Control::dropped`]) and
    /// true; if not (a clock that's off, say), the refresh failed.
    async fn check_dropped(&self, e: &Enrolled, said: &str) -> bool {
        match forgotten(&e.saved, &e.keys).await {
            Some(Forgot::Said(why)) => {
                self.dropped(e, why);
                true
            }
            Some(Forgot::Removed) => {
                self.dropped(e, "this machine's key was removed from its account".into());
                true
            }
            None => {
                self.set_link(|l| {
                    l.refresh_error = Some(format!(
                        "control refused this machine's signature ({said}); is this machine's clock right?"
                    ))
                });
                false
            }
        }
    }

    /// Control has no such machine (#325): say so once, and keep what it
    /// said and when (in [`DROPPED_FILE`], so a restart keeps the time).
    fn dropped(&self, e: &Enrolled, said: String) {
        let (kind, name) = kind_name(&e.saved);
        let d = Dropped {
            url: e.saved.url.clone(),
            kind: kind.into(),
            name,
            said,
            at_ms: now_ms(),
            cert: e.saved.enrollment(),
        };
        let mut l = self.link.lock().unwrap();
        if l.dropped.as_ref().is_some_and(|o| o.cert == d.cert) {
            return;
        }
        warn!(
            control = d.url,
            whose = whose(&e.saved),
            said = d.said,
            "control dropped this machine: it's no longer in {} on {}. Join again from the page (Getting started), or `arugulad leave` and `arugulad join`",
            whose(&e.saved),
            d.url
        );
        match serde_json::to_vec_pretty(&d) {
            Ok(b) => {
                if let Err(err) = crate::store::write_atomic(&self.state_dir.join(DROPPED_FILE), &b) {
                    warn!(error = %err, "can't save that control dropped this machine");
                }
            }
            Err(err) => warn!(error = %err, "can't save that control dropped this machine"),
        }
        l.relay = false;
        l.dropped = Some(d);
    }

    /// Control knows this machine (again): not dropped.
    fn not_dropped(&self) {
        let mut l = self.link.lock().unwrap();
        if let Some(d) = l.dropped.take() {
            info!(control = d.url, "control knows this machine again; it's no longer dropped");
            let _ = std::fs::remove_file(self.state_dir.join(DROPPED_FILE));
        }
    }

    /// `control.json` went away while running: say who removed it, if it
    /// was on purpose (#325).
    fn noticed_gone(&self, was: &Saved) {
        let left = self.state_dir.join(LEFT_FILE);
        let note: Option<serde_json::Value> = std::fs::read(&left).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let _ = std::fs::remove_file(&left);
        // `arugulad leave` takes "dropped" with it: it left.
        if !self.state_dir.join(DROPPED_FILE).exists() {
            self.link.lock().unwrap().dropped = None;
        }
        match note.as_ref().and_then(|n| n["by"].as_str()) {
            Some(by) => info!(control = was.url, whose = whose(was), by, "left control"),
            None if self.state_dir.join(FILE).exists() => warn!(
                control = was.url,
                whose = whose(was),
                "control.json no longer loads (the error above says why): this machine is no longer joined to control"
            ),
            None => warn!(
                control = was.url,
                whose = whose(was),
                "control.json was removed, not by `arugulad leave`: this machine is no longer joined to control"
            ),
        }
    }

    /// Where `control.json` and the device key live.
    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    pub fn enrolled(&self) -> Option<Arc<Enrolled>> {
        self.now.read().unwrap().clone()
    }

    /// Who a machine token (aru-141) lets in here: its claims, once it's
    /// checked against the keys control publishes and taken. Fetches the
    /// keys first when none are held, or the token names one not held.
    pub async fn check_machine_token(
        &self,
        token: &str,
    ) -> Result<arugula_control_wire::machine_token::MachineClaims, crate::machine_token::Refused> {
        let (e, keys, now) = self.token_keys(token).await?;
        let claims = crate::machine_token::verify(token, &keys, |iss| self.takes_issuer(&e, iss), &e.keys.id(), now)?;
        if self.token_ended(&claims) {
            return Err(crate::machine_token::Refused::Ended);
        }
        if e.locked_out(&claims.sub, claims.role) {
            return Err(crate::machine_token::Refused::Locked);
        }
        self.tokens.take(&claims, now)?;
        Ok(claims)
    }

    /// Whether its team's lock now keeps out what a token with `claims` let
    /// in ([`Enrolled::locked_out`]): a channel it opened closes when a
    /// refresh hears the team was locked (Arugula #2347).
    pub fn locked_out(&self, claims: &arugula_control_wire::machine_token::MachineClaims) -> bool {
        self.enrolled().is_some_and(|e| e.locked_out(&claims.sub, claims.role))
    }

    /// Control said what these tokens let in has ended (`tokens.ended`):
    /// the channels they opened close (their `still` asks
    /// [`Control::token_ended`] when `changed` is bumped), and no more open
    /// with them.
    pub fn tokens_ended(&self, t: TokensEnded) {
        info!(account = t.account, sessions = ?t.sessions, before = t.before, "control ended machine tokens");
        let mut ended = self.ended.lock().unwrap();
        ended.retain(|(at, _)| at.elapsed() < ENDED_KEPT);
        ended.push((std::time::Instant::now(), t));
        drop(ended);
        self.changed.send_modify(|v| *v += 1);
    }

    /// Whether control said what a token with `claims` let in has ended.
    pub fn token_ended(&self, claims: &arugula_control_wire::machine_token::MachineClaims) -> bool {
        self.ended.lock().unwrap().iter().any(|(at, t)| at.elapsed() < ENDED_KEPT && t.ends(claims))
    }

    /// A start ticket (aru-143): its claims, once it's checked against the
    /// keys control publishes, as a machine token is, and taken.
    pub async fn check_start_ticket(
        &self,
        token: &str,
    ) -> Result<arugula_control_wire::ladder::StartClaims, crate::machine_token::Refused> {
        let (e, keys, now) = self.token_keys(token).await?;
        let claims =
            crate::machine_token::verify_start(token, &keys, |iss| self.takes_issuer(&e, iss), &e.keys.id(), now)?;
        self.tokens.take_start(&claims, now)?;
        Ok(claims)
    }

    /// A block grant (#1001), checked as a machine token is but not taken:
    /// a frame opens each of its channels with the same one, bound to its
    /// key (`machine_token::verify_block`). Whether it opens the block is
    /// `block_channel.rs`'s to say.
    pub async fn check_block_token(
        &self,
        token: &str,
    ) -> Result<arugula_control_wire::machine_token::BlockClaims, crate::machine_token::Refused> {
        let (e, keys, now) = self.token_keys(token).await?;
        crate::machine_token::verify_block(token, &keys, |iss| self.takes_issuer(&e, iss), &e.keys.id(), now)
    }

    /// The hub's keys for `token`, fetched first when none are held or it
    /// names one not held; and the time, in seconds. A deploy's box lets
    /// nobody in (M219), whatever control says.
    async fn token_keys(
        &self,
        token: &str,
    ) -> Result<(Arc<Enrolled>, arugula_control_wire::machine_token::Jwks, u64), crate::machine_token::Refused> {
        use crate::machine_token::{Refused, Verifier};
        let e = self.enrolled().ok_or(Refused::NoKeys)?;
        if !e.admits_links_and_guests() {
            return Err(Refused::Closed);
        }
        let kid = Verifier::kid(token)?;
        if self.tokens.should_fetch(&kid) {
            let url =
                format!("{}{}", e.saved.url.trim_end_matches('/'), arugula_control_wire::machine_token::JWKS_PATH);
            match async { self.http.get(&url).send().await?.error_for_status()?.json().await }.await {
                Ok(k) => self.tokens.set_keys(k),
                Err(err) => warn!(error = %err, "couldn't fetch control's keys"),
            }
        }
        let keys = self.tokens.keys().ok_or(Refused::NoKeys)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        Ok((e, keys, now))
    }

    /// Whether a token from `iss` is control's: the one this machine joined,
    /// by any of the URLs it goes by.
    fn takes_issuer(&self, e: &Enrolled, iss: &str) -> bool {
        let iss = iss.trim_end_matches('/');
        e.saved.url.trim_end_matches('/') == iss
            || self.control_urls.lock().unwrap().iter().any(|u| u.trim_end_matches('/') == iss)
    }

    /// Control's ssh jump host for guests (M65), from its `/control.json`;
    /// `None` when it runs none.
    pub async fn guest_jump(&self) -> anyhow::Result<Option<wire::GuestJump>> {
        let Some(e) = self.enrolled() else { return Ok(None) };
        let about: wire::ControlJump = self
            .http
            .get(format!("{}{}", e.saved.url.trim_end_matches('/'), wire::CONTROL_JSON))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(about.guest_ssh)
    }

    /// Control's directory, as this daemon reaches it (#399): the
    /// account's machines, and its teams' and those shared with it, each
    /// other account's with the chain to check it by.
    pub async fn directory(&self) -> anyhow::Result<(Arc<Enrolled>, serde_json::Value)> {
        let e = self.enrolled().ok_or_else(|| anyhow::anyhow!("this machine isn't in control"))?;
        let v = self.get(&e, "/api/directory").await?;
        Ok((e, v))
    }

    /// The signature header for a request this daemon makes to control
    /// (#399: a relay socket to another machine).
    pub fn auth_for(&self, e: &Enrolled, method: &str, path_and_query: &str) -> (&'static str, String) {
        (AUTH, self.sign(e, method, path_and_query, b""))
    }

    /// Whether this machine offers agents to its teams (#399): the `agents`
    /// flag is on and something is offered.
    fn open_agents(&self) -> bool {
        crate::lab_hooks::labs().offers_agents(&self.state_dir)
    }

    /// What this daemon tells control it understands, and (#347) whether
    /// its owner has Developer settings here, so control's page offers
    /// Labs flags only to people with such a machine.
    fn features(&self) -> String {
        let mut f = features();
        if arugula_proto::flags::unlocked(&self.state_dir) {
            f.push(',');
            f.push_str(wire::DEV_SETTINGS);
        }
        f
    }

    /// Told each time the relay socket comes up, counting from 1.
    pub fn on_connect(&self) -> watch::Receiver<u64> {
        self.connects.subscribe()
    }

    /// The team whose box this machine is, as control said at the last
    /// refresh (Arugula #1182): its sessions go in the team's project, and
    /// the team keeps its roles on every one. `None` for a machine in no
    /// team, a cloud workspace, or its owner's machine also used for the
    /// team, where the team watches its projects' sessions (#1162).
    pub fn team_box(&self) -> Option<String> {
        let e = self.enrolled()?;
        Self::is_team_box(&e.saved, &self.team_box).then(|| e.saved.team_id()).flatten()
    }

    fn is_team_box(saved: &Saved, said: &std::sync::atomic::AtomicBool) -> bool {
        Self::is_team_box_now(saved, said.load(std::sync::atomic::Ordering::SeqCst))
    }

    fn is_team_box_now(saved: &Saved, said: bool) -> bool {
        !saved.is_hosted() && saved.team_id().is_some() && said
    }

    /// What control said of the team's box at the last refresh.
    fn said_team_box(&self) -> bool {
        self.team_box.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Told the number of each refresh that went through, as it ends.
    pub fn on_refresh(&self) -> watch::Receiver<u64> {
        self.refreshed.subscribe()
    }

    /// POST JSON to control, signed as this machine (M124), if it's in
    /// control: its answer, or what it said when it refused. It waits out
    /// a maintenance window (M141) for up to five minutes.
    pub async fn post_signed<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> anyhow::Result<T> {
        self.post_signed_with(Patience::AGENT, path, body).await
    }

    /// [`Control::post_signed`] for an agent's tool call (a hosted
    /// session's `watch`): it answers within [`AGENT_LIMIT`] all told, as
    /// [`Control::cloud`] does (Arugula #1850), and by the end of the tool
    /// call it's made in ([`agent_call`], Arugula #2412).
    pub async fn post_signed_for_agent<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> anyhow::Result<T> {
        let sent = async { Ok(self.post_signed_with(AGENT_PATIENCE, path, body).await) };
        match within(AGENT_LIMIT, true, sent).await {
            Ok(got) => got,
            Err(e) => Err(anyhow::anyhow!(match e {
                CloudRefused::Unreachable(said) => said,
                other => other.to_string(),
            })),
        }
    }

    async fn post_signed_with<T: serde::de::DeserializeOwned>(
        &self,
        patience: Patience,
        path: &str,
        body: &impl Serialize,
    ) -> anyhow::Result<T> {
        let e = self.enrolled().ok_or_else(|| anyhow::anyhow!("this machine isn't in control"))?;
        let (status, got) = self.patiently("POST", path, Some(patience), || self.post_json(&e, path, body)).await?;
        if !(200..300).contains(&status) {
            return Err(Answered(status, said(status, &got)).into());
        }
        Ok(serde_json::from_slice(&got)?)
    }

    /// [`Control::post_signed`]'s answer as bytes, unparsed (M219: a deploy
    /// run's secrets, which the caller reads by hand and overwrites).
    /// Read at most `max` bytes of the answer, as it streams: a bigger one
    /// is an error, and what was read of it is overwritten.
    pub async fn post_signed_bytes(&self, path: &str, body: &impl Serialize, max: usize) -> anyhow::Result<Vec<u8>> {
        let e = self.enrolled().ok_or_else(|| anyhow::anyhow!("this machine isn't in control"))?;
        let mut res = self.post_json(&e, path, body).send().await?;
        let status = res.status().as_u16();
        let mut got: Vec<u8> = Vec::new();
        while let Some(chunk) = res.chunk().await? {
            if got.len() + chunk.len() > max {
                got.iter_mut().for_each(|b| *b = 0);
                anyhow::bail!("control's answer is over {max} bytes");
            }
            got.extend_from_slice(&chunk);
        }
        if !(200..300).contains(&status) {
            let why = said(status, &got);
            got.iter_mut().for_each(|b| *b = 0);
            return Err(Answered(status, why).into());
        }
        Ok(got)
    }

    /// GET from control, signed as this machine, if it's in control (a
    /// hosted machine's work, M212).
    pub async fn get_signed<T: serde::de::DeserializeOwned>(&self, path_and_query: &str) -> anyhow::Result<T> {
        let e = self.enrolled().ok_or_else(|| anyhow::anyhow!("this machine isn't in control"))?;
        self.get(&e, path_and_query).await
    }

    /// PUT JSON to control, signed as this machine, if it's in control: its
    /// answer, or what it said when it refused ([`Answered`]). It doesn't
    /// wait out a maintenance window: its callers try again after the next
    /// refresh (a machine's Docs, #418).
    pub async fn put_signed<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> anyhow::Result<T> {
        self.send_signed(reqwest::Method::PUT, path, serde_json::to_vec(body)?, "application/json").await
    }

    /// DELETE at control, signed as this machine, if it's in control (a
    /// Doc's copy, once the Doc is gone): as [`Control::put_signed`].
    pub async fn delete_signed<T: serde::de::DeserializeOwned>(&self, path: &str) -> anyhow::Result<T> {
        self.send_signed(reqwest::Method::DELETE, path, Vec::new(), "application/json").await
    }

    /// [`Control::put_signed`] with a body of bytes as they are (a Doc's
    /// picture).
    pub async fn put_signed_bytes<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        bytes: Vec<u8>,
    ) -> anyhow::Result<T> {
        self.send_signed(reqwest::Method::PUT, path, bytes, "application/octet-stream").await
    }

    async fn send_signed<T: serde::de::DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> anyhow::Result<T> {
        let e = self.enrolled().ok_or_else(|| anyhow::anyhow!("this machine isn't in control"))?;
        let build = || {
            self.http
                .request(method.clone(), format!("{}{path}", e.saved.url))
                .header(AUTH, self.sign(&e, method.as_str(), path, &bytes))
                .header(reqwest::header::CONTENT_TYPE, content_type)
                .body(bytes.clone())
        };
        let (status, got) = self.patiently(method.as_str(), path, None, build).await?;
        if !(200..300).contains(&status) {
            return Err(Answered(status, said(status, &got)).into());
        }
        Ok(serde_json::from_slice(&got)?)
    }

    /// Send a request to control and read its answer, waiting out a
    /// maintenance window (M141) for as long as `patience` lasts (`None`:
    /// not at all). `build` makes the request afresh for each try, so each
    /// is signed afresh: a signature's nonce counts once. Which 503s are
    /// sent again is [`maintenance::may_retry`]'s: control's maintenance
    /// one for any method, since its gateway refused it unprocessed.
    async fn patiently(
        &self,
        method: &str,
        path: &str,
        patience: Option<Patience>,
        build: impl Fn() -> reqwest::RequestBuilder,
    ) -> reqwest::Result<(u16, Vec<u8>)> {
        let mut waits = patience.map(maintenance::Waits::new);
        loop {
            let res = build().send().await?;
            let status = res.status().as_u16();
            let asked = res.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok());
            let asked = maintenance::retry_after(asked);
            let got = res.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
            if !maintenance::may_retry(method, status, &got) {
                return Ok((status, got));
            }
            let Some(wait) = waits.as_mut().and_then(|w| w.next(asked)) else { return Ok((status, got)) };
            // Said once a call, not every try.
            if waits.as_ref().is_some_and(|w| w.waited() == wait) {
                info!(path, status, wait = wait.as_secs(), "control is busy (maintenance, most likely): trying again");
            }
            tokio::time::sleep(wait).await;
        }
    }

    /// The account this machine belongs to, while it's in control.
    pub fn account(&self) -> Option<String> {
        self.enrolled().map(|e| e.saved.cert.account.clone())
    }

    /// Look again soon (grants changed here, say).
    pub fn poke(&self) {
        self.nudge.notify_one();
    }

    /// A join this daemon saved itself (Getting started's): read it now,
    /// so the machine counts as joined from here on, then let the loop
    /// take it up (the relay, certificates). Waiting for the loop left a
    /// moment when the page saw no code and no join, and stopped looking
    /// (Arugula #284).
    pub fn saved_join(&self) {
        self.reload();
        self.poke();
    }

    /// The VM this daemon runs in was paused and has resumed (M180): its
    /// relay socket is likely dead, so drop it and dial again at once.
    /// Only a dial under way or a wait between dials hears it: one that
    /// starts later is fresh anyway.
    pub fn resumed(&self) {
        self.resumes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.resumed.notify_waiters();
    }

    /// Keep the relay from dialing until the hold is dropped (Arugula
    /// #1284): a hosted box first looks for a newer daemon, so that the hub
    /// never sees, and starts no session on, the one it's replacing. A
    /// socket that's up stays up. Past [`HOLD_MAX`] the relay dials anyway.
    pub fn hold_dial(&self) -> DialHold {
        self.holds.send_modify(|n| *n += 1);
        DialHold(self.holds.clone())
    }

    /// Until nothing holds the next dial, or [`HOLD_MAX`].
    async fn dial_held(&self) {
        let mut holds = self.holds.subscribe();
        if *holds.borrow() == 0 {
            return;
        }
        info!("relay: waiting to dial while the box looks for a newer daemon");
        if tokio::time::timeout(HOLD_MAX, holds.wait_for(|n| *n == 0)).await.is_err() {
            warn!(secs = HOLD_MAX.as_secs(), "relay: dialing though a hold is still on");
        }
    }

    /// Look again now and wait for it (#232): true once a refresh that
    /// started after this call has gone through (so it saw what changed
    /// before it: a grant, say), false if none has within `timeout`. One
    /// already under way when called doesn't count: it may have read the
    /// grants before the change.
    pub async fn refresh_now(&self, timeout: Duration) -> bool {
        let mut done = self.refreshed.subscribe();
        let before = self.started.load(std::sync::atomic::Ordering::SeqCst);
        self.poke();
        matches!(tokio::time::timeout(timeout, done.wait_for(|n| *n > before)).await, Ok(Ok(_)))
    }

    /// What to call an account that's an owner here (M30): this daemon's
    /// own account's login, or a team box's owner as the roster names them.
    pub fn name_of_account(&self, account: &str) -> Option<String> {
        let e = self.enrolled()?;
        if account == e.saved.cert.account {
            return Some(e.saved.login.clone()).filter(|l| !l.is_empty());
        }
        let t = e.saved.team()?;
        let m = t.roster.as_ref()?.member(account)?;
        Some(t.names.get(account).unwrap_or(&m.name).clone())
    }

    /// Teams the owner's browser pinned (#233).
    pub fn team_pins(&self) -> BTreeMap<String, String> {
        self.team_pins.read().unwrap().clone()
    }

    /// Pin more (a newer pin of the same team replaces it) and unpin
    /// teams left (`drop`); true if any changed. Only the owner's browser
    /// sends these: control never does.
    pub fn set_team_pins(&self, pins: BTreeMap<String, String>, drop: &[String]) -> std::io::Result<bool> {
        let mut p = self.team_pins.write().unwrap();
        let before = p.clone();
        p.extend(pins);
        p.retain(|team, _| !drop.contains(team));
        if *p == before {
            return Ok(false);
        }
        crate::store::write_atomic(&self.state_dir.join(PINS_FILE), &serde_json::to_vec_pretty(&*p)?)?;
        Ok(true)
    }

    /// Teams whose roster checked out from its pin, by id.
    pub fn checked_teams(&self) -> Vec<String> {
        self.enrolled().map(|e| e.saved.shared_teams.keys().cloned().collect()).unwrap_or_default()
    }

    /// Everyone the rosters this daemon checked name (#233): its own
    /// team's (a team daemon) and those of teams pinned or shared with;
    /// not this account.
    pub fn known(&self) -> Vec<Known> {
        let Some(e) = self.enrolled() else { return Vec::new() };
        let rosters = e.saved.roster().into_iter().chain(e.saved.shared_teams.values().map(|t| &t.roster));
        let mut out: Vec<Known> = Vec::new();
        for m in rosters.flat_map(|r| &r.members) {
            if m.account == e.saved.cert.account || out.iter().any(|k| k.account == m.account) {
                continue;
            }
            out.push(Known { account: m.account.clone(), root: m.root.clone(), name: m.name.clone(), role: m.role });
        }
        out
    }

    /// Whether this daemon's own team (a team daemon) has `account` as an
    /// owner who owns this machine: its own account, or anyone on a
    /// machine that's the team's (Arugula #1180).
    pub fn owns_here(&self, account: &str) -> bool {
        self.enrolled().is_some_and(|e| {
            e.owner_role_owns(account)
                && e.saved.roster().and_then(|r| r.member(account)).is_some_and(|m| m.role == TeamRole::Owner)
        })
    }

    /// Whether `account` is this machine's own.
    pub fn is_me(&self, account: &str) -> bool {
        self.enrolled().is_some_and(|e| e.saved.cert.account == account)
    }

    /// Whether this daemon is a team's (M19): a team machine, or a hosted
    /// machine of a team's project.
    pub fn is_team(&self) -> bool {
        self.enrolled().is_some_and(|e| e.saved.team().is_some())
    }

    /// Whether control said at the last refresh that it routes someone (by
    /// principal id) here: it listed their push subscriptions with a role
    /// (aru-141, [`Control::taken_subs`]). Who has none isn't known to be
    /// routed, as on a machine that joined with a token.
    pub fn reaches(&self, id: &str) -> bool {
        let Some(account) = id.strip_prefix("account:") else { return false };
        self.enrolled().is_some_and(|e| e.push.iter().any(|(_, s)| s.account == account))
    }

    /// Keep an invite for later (#233): pushed after a refresh that finds
    /// its person reachable, or dropped after a day. A newer invite of
    /// theirs into the same session replaces one waiting: one push.
    pub fn wait_invite(&self, w: Waiting) {
        let mut l = self.invites.lock().unwrap();
        l.retain(|o| !(o.who == w.who && o.session == w.session));
        l.push(w);
        self.save_invites(&l);
    }

    fn save_invites(&self, l: &[Waiting]) {
        let r = serde_json::to_vec_pretty(l)
            .map_err(std::io::Error::other)
            .and_then(|b| crate::store::write_atomic(&self.state_dir.join(INVITES_FILE), &b));
        if let Err(e) = r {
            warn!(error = %e, "can't save waiting invites");
        }
    }

    /// Try the waiting invites again: each goes once a subscription took
    /// it, or after a day stops waiting, or once its share is revoked.
    pub async fn retry_invites(&self) {
        let Ok(_one) = self.retrying.try_lock() else { return };
        let waiting = self.invites.lock().unwrap().clone();
        if waiting.is_empty() {
            return;
        }
        let mut done = Vec::new();
        for w in &waiting {
            if w.at + INVITE_WAIT_MS <= now_ms() {
                info!(who = w.who, "an invite waited a day; it's unreachable");
                done.push(w.clone());
                continue;
            }
            if w.session.is_some_and(|s| self.acl.role_of(&w.who, s).is_none()) {
                info!(who = w.who, "a waiting invite's share was revoked; it's not sent");
                done.push(w.clone());
                continue;
            }
            let got = self.push_report(w.pane, &w.title, &w.body, Some(w.extra.clone()), |p| p.id() == w.who).await;
            if got.relayed > 0 {
                info!(who = w.who, "a waiting invite went out");
                done.push(w.clone());
            }
        }
        let mut l = self.invites.lock().unwrap();
        l.retain(|w| !done.contains(w));
        self.save_invites(&l);
    }

    /// People who have a team role here, by the roster (this daemon's team,
    /// and teams sessions were shared with), connected or not.
    #[cfg_attr(not(feature = "labs"), allow(dead_code))]
    pub fn team_people(&self) -> Vec<Principal> {
        let Some(e) = self.enrolled() else { return Vec::new() };
        let mut out = Vec::new();
        if let Some(t) = e.saved.team()
            && let Some(r) = &t.roster
        {
            for m in &r.members {
                let id = format!("account:{}", m.account);
                if e.team_roles.contains_key(&id) {
                    let name = t.names.get(&m.account).unwrap_or(&m.name).clone();
                    out.push(Principal::User { id, name, pic: None });
                }
            }
        }
        for (team, t) in &e.saved.shared_teams {
            for m in &t.roster.members {
                let id = format!("account:{}", m.account);
                if e.shared_roles.get(team).is_some_and(|r| r.contains_key(&id)) {
                    let name = t.names.get(&m.account).unwrap_or(&m.name).clone();
                    out.push(Principal::User { id, name, pic: None });
                }
            }
        }
        out
    }

    /// What the access view reads of this enrollment (Arugula #681): the
    /// machine's kind, its own team's roster as this machine checked it
    /// (a team machine's, or a hosted machine's project's), and the teams
    /// sessions were shared with, each from a roster that checked out from
    /// its pin. Nothing control said that this machine didn't check for
    /// itself: a team control withheld (`held_teams`) isn't here, since
    /// nobody gets in through it.
    pub fn roster_view(&self) -> Option<RosterView> {
        let e = self.enrolled()?;
        let s = &e.saved;
        let members = |r: &Roster, names: &BTreeMap<String, String>| -> Vec<RosterMember> {
            r.members
                .iter()
                .map(|m| RosterMember {
                    account: m.account.clone(),
                    name: names.get(&m.account).unwrap_or(&m.name).clone(),
                    role: m.role,
                })
                .collect()
        };
        let team = s.team().and_then(|t| {
            t.roster.as_ref().map(|r| RosterTeam {
                id: r.team.clone(),
                name: r.name.clone(),
                locked: t.locked,
                members: members(r, &t.names),
            })
        });
        let shared = s
            .shared_teams
            .iter()
            .map(|(id, t)| {
                let team = RosterTeam {
                    id: id.clone(),
                    name: t.roster.name.clone(),
                    locked: t.locked,
                    members: members(&t.roster, &t.names),
                };
                (id.clone(), team)
            })
            .collect();
        Some(RosterView {
            hosted: s.is_hosted(),
            team_box: e.team_box,
            purpose: s.purpose().map(|p| {
                match p {
                    Purpose::People => "people",
                    Purpose::Deploy => "deploy",
                    Purpose::Snapshot => "snapshot",
                    Purpose::Both => "both",
                }
                .to_owned()
            }),
            nobody: s.purpose().is_some_and(Purpose::deploys),
            team_id: s.team_pin().map(|p| p.team.clone()),
            account: s.cert.account.clone(),
            login: s.login.clone(),
            device: s.cert.device.clone(),
            url: s.url.clone(),
            team,
            shared,
        })
    }

    /// Who `account` is, if they're a team's other owner here (#935): they
    /// get in as `Owner`, and are still someone else. Not a hosted
    /// workspace's editor, who gets in as the owner too and keeps the
    /// owner's full use (native #705).
    pub fn co_owner_of(&self, account: &str) -> Option<Principal> {
        self.enrolled()?.co_owner(account)
    }

    /// The team's other owners (#386), by account: they get in as the
    /// owner, but each is someone to @mention.
    #[cfg_attr(not(feature = "labs"), allow(dead_code))]
    pub fn co_owners(&self) -> Vec<Principal> {
        let Some(e) = self.enrolled() else { return Vec::new() };
        let Some(r) = e.saved.roster() else { return Vec::new() };
        r.members.iter().filter_map(|m| e.co_owner(&m.account)).collect()
    }

    /// Everyone who gets in as the owner and isn't this machine's own
    /// account, by account, named as themselves: the team's other owners
    /// (#386) and a hosted workspace's editors (native #705). Each reads
    /// what the owner reads.
    pub fn as_owner(&self) -> Vec<Principal> {
        let Some(e) = self.enrolled() else { return Vec::new() };
        let Some(r) = e.saved.roster() else { return Vec::new() };
        r.members.iter().filter_map(|m| e.as_owner(&m.account)).collect()
    }

    /// Whether this machine lets in read-only links and ssh guests: not on
    /// a deploy's box ([`Enrolled::admits_links_and_guests`]). A machine
    /// with no `control.json` (joined to no control) does. One whose file is
    /// there but didn't load doesn't: it could be a deploy's box's, and
    /// [`Control::link`] refuses links then too.
    pub fn admits_links_and_guests(&self) -> bool {
        match self.enrolled() {
            Some(e) => e.admits_links_and_guests(),
            None => !self.state_dir.join(FILE).exists(),
        }
    }

    /// Who a read-only link's key (M19) is: a viewer of the one session its
    /// link is for, while it lasts (`link:<id>`). Not on a deploy's box,
    /// and not on a machine whose `control.json` didn't load. No device
    /// certificate is involved (#2307).
    pub fn link(&self, noise: &[u8]) -> Option<Principal> {
        let e = self.enrolled()?;
        if !e.admits_links_and_guests() {
            return None;
        }
        let g = self.acl.link_by_key(&hex::encode(noise))?;
        Some(Principal::User { id: g.principal, name: g.name, pic: None })
    }

    fn install(&self, e: Option<Enrolled>) {
        // Control's page shows this daemon's blocks too: let it frame them,
        // at every URL control answers at (#507).
        let origin = |u: &str| reqwest::Url::parse(u).ok().map(|u| u.origin().ascii_serialization());
        let mut origins: Vec<String> = Vec::new();
        if let Some(e) = &e {
            let also = self.control_urls.lock().unwrap().clone();
            for o in std::iter::once(e.saved.url.as_str()).chain(also.iter().map(String::as_str)).filter_map(origin) {
                if !origins.contains(&o) {
                    origins.push(o);
                }
            }
        }
        // Not joined: nothing shows this daemon's blocks through control.
        // Joined again: the next refresh says whether control has blocks.
        if e.is_none() {
            crate::sites::set_control_blocks(false);
        }
        crate::sites::set_control_origins(origins);
        self.acl.set_team_roles(e.as_ref().map(|e| e.team_roles.clone()).unwrap_or_default());
        // A cloud workspace, or the team's box (Arugula #1182): the team's
        // roles count on every session.
        if e.is_none() {
            self.team_box.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        self.acl.set_machine_team(
            e.as_ref().and_then(|e| e.saved.team_id()),
            e.as_ref().is_some_and(|e| e.saved.is_hosted() || Self::is_team_box(&e.saved, &self.team_box)),
        );
        self.acl.set_shared_teams(e.as_ref().map(|e| e.shared_roles.clone()).unwrap_or_default());
        *self.now.write().unwrap() = e.map(Arc::new);
        self.changed.send_modify(|v| *v += 1);
    }

    /// Read `control.json` (and the key) again.
    fn reload(&self) {
        *self.loaded.lock().unwrap() = file_stamp(&self.state_dir);
        let next = match read_saved(&self.state_dir).and_then(|s| {
            let Some(saved) = s else { return Ok(None) };
            let keys = DeviceKeys::load(&self.state_dir.join(KEY_FILE))?;
            Ok(Some(Enrolled::build(saved, Arc::new(keys), &self.acl, self.open_agents(), self.said_team_box())))
        }) {
            Ok(n) => {
                self.unreadable.store(false, std::sync::atomic::Ordering::SeqCst);
                n
            }
            Err(e) => {
                warn!(error = %e, "can't read the control enrollment; ignoring it");
                self.unreadable.store(true, std::sync::atomic::Ordering::SeqCst);
                None
            }
        };
        if let Some(e) = &next {
            let mut l = self.link.lock().unwrap();
            if l.dropped.as_ref().is_some_and(|d| d.cert != e.saved.enrollment()) {
                // A new join: what control said of the last one is past.
                l.dropped = None;
                let _ = std::fs::remove_file(self.state_dir.join(DROPPED_FILE));
            }
            drop(l);
            info!(
                control = e.saved.url,
                account = e.saved.cert.account,
                by_control = e.saved.by_control().is_some(),
                "enrolled in control"
            );
        }
        self.install(next);
    }

    /// A signature for a request to control (see [`auth_header`]).
    fn sign(&self, e: &Enrolled, method: &str, path_and_query: &str, body: &[u8]) -> String {
        auth_header(&e.keys, method, path_and_query, body)
    }

    /// Where control says it is (#507): the URLs it answers at, kept for
    /// framing, and the one to move to when it says it's moved and the new
    /// URL agrees that `url` is one of its own.
    async fn where_control_is(&self, url: &str) -> Option<String> {
        let here = self.control_here(url).await?;
        let to = follow(url, &here)?;
        let there = self.control_json(&to).await?;
        same(&follow_target(&there), &to).then_some(())?;
        there.urls.iter().any(|u| same(u, url)).then_some(to)
    }

    async fn control_json(&self, url: &str) -> Option<wire::ControlWhere> {
        let at = format!("{}{}", url.trim_end_matches('/'), wire::CONTROL_JSON);
        self.http.get(at).send().await.ok()?.error_for_status().ok()?.json::<wire::ControlWhere>().await.ok()
    }

    /// Control's `/control.json` at `url`: the URLs it answers at, kept for
    /// framing, and whether it serves block origins.
    async fn control_here(&self, url: &str) -> Option<wire::ControlWhere> {
        let here = self.control_json(url).await?;
        *self.control_urls.lock().unwrap() = here.urls.clone();
        // Its page shows this daemon's blocks on control's block origins
        // (M50), with or without a block listener here.
        let blocks = here.block_domain.as_deref().is_some_and(|d| !d.is_empty());
        if blocks != crate::sites::control_blocks() {
            info!(block_domain = here.block_domain.as_deref().unwrap_or(""), "blocks through control's page");
        }
        crate::sites::set_control_blocks(blocks);
        Some(here)
    }

    /// POST JSON to control, signed over exactly the bytes sent.
    fn post_json(&self, e: &Enrolled, path: &str, body: &impl Serialize) -> reqwest::RequestBuilder {
        let bytes = serde_json::to_vec(body).unwrap_or_default();
        self.http
            .post(format!("{}{path}", e.saved.url))
            .header(AUTH, self.sign(e, "POST", path, &bytes))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(bytes)
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, e: &Enrolled, path_and_query: &str) -> anyhow::Result<T> {
        let res = self
            .http
            .get(format!("{}{path_and_query}", e.saved.url))
            .header(AUTH, self.sign(e, "GET", path_and_query, b""))
            .send()
            .await?;
        if res.status() == reqwest::StatusCode::GONE {
            return Err(removed_answer(res).await.into());
        }
        if res.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(Refused(control_said(res).await).into());
        }
        if !res.status().is_success() {
            bail!("{}", control_said(res).await);
        }
        Ok(res.json().await?)
    }

    /// What this hosted machine's box sets up on its first boot (M183): its
    /// workspace's spec, with what to clone each repo with. `None`: control
    /// has no workspace for this machine (made by hand, or one now gone).
    pub async fn hosted_plan(&self) -> anyhow::Result<Option<arugula_control_wire::hosted::SetupPlan>> {
        let e = self.enrolled().context("not in control yet")?;
        let path = arugula_control_wire::hosted::SPEC;
        let res = self
            .http
            .get(format!("{}{path}", e.saved.url))
            .header(AUTH, self.sign(&e, "GET", path, b""))
            .send()
            .await?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !res.status().is_success() {
            bail!("{}", control_said(res).await);
        }
        Ok(Some(res.json().await?))
    }

    /// Tell control how this hosted machine's setup goes (M183).
    pub async fn hosted_report(&self, r: &arugula_control_wire::hosted::SetupReport) -> anyhow::Result<()> {
        let e = self.enrolled().context("not in control yet")?;
        let res = self.post_json(&e, arugula_control_wire::hosted::SETUP, r).send().await?;
        if !res.status().is_success() {
            bail!("{}", control_said(res).await);
        }
        Ok(())
    }

    /// A hosted machine's ports that are public now, and their preview ids
    /// (M187): what control says, asked each time (`public_preview.rs`
    /// caches it). An error when this isn't a hosted machine.
    pub(crate) async fn public_ports(&self) -> anyhow::Result<Vec<(u16, String)>> {
        let e = self.enrolled().ok_or_else(|| anyhow::anyhow!("not enrolled in control"))?;
        anyhow::ensure!(e.saved.is_hosted(), "not a hosted machine");
        let got: arugula_control_wire::hosted::PublicPorts =
            self.get(&e, arugula_control_wire::hosted::HOSTED_PREVIEWS).await?;
        Ok(got.ports.into_iter().map(|p| (p.port, p.preview)).collect())
    }

    /// A hosted machine's refresh (M180): its project as control has it
    /// now (`/api/hosted/trust`), kept where it checks out against what it
    /// pinned. It publishes nothing and asks for no push subscriptions:
    /// control answers a hosted machine only there and on the relay.
    async fn refresh_hosted(&self, e: &Enrolled, number: u64) -> anyhow::Result<bool> {
        let took = std::time::Instant::now();
        // Its dev servers show on control's block origins too (M186,
        // members' previews). It never follows a move: the release pins
        // control's URL.
        self.control_here(&e.saved.url).await;
        let got: arugula_control_wire::hosted::Enrollment =
            self.get(e, arugula_control_wire::hosted::HOSTED_TRUST).await?;
        let saved = crate::hosted::trust::saved_from(got, &e.keys, Some(&e.saved))?;
        let changed = serde_json::to_value(&saved).ok() != serde_json::to_value(&e.saved).ok();
        let wrote = (changed || self.unsaved.load(std::sync::atomic::Ordering::SeqCst)) && self.save_or_say(&saved);
        let next = Enrolled::build(saved, e.keys.clone(), &self.acl, self.open_agents(), self.said_team_box());
        let took_ms = took.elapsed().as_millis() as u64;
        info!(people = next.accounts().len(), changed, took_ms, "hosted: project refreshed");
        self.install(Some(next));
        self.refreshed.send_modify(|n| *n = (*n).max(number));
        Ok(wrote)
    }

    /// `/api/daemon/trust` with what this machine reads and is: its
    /// features, and its version, OS and arch (M100), which control keeps
    /// on its row (an older control ignores them).
    fn trust_query(&self) -> String {
        format!(
            "{}&version={}&os={}&arch={}",
            wire::Features::path(&self.features()),
            arugula_core::version::get().replace('+', "%2B"),
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
    }

    /// The Labs flags its account and team set (#347), under this
    /// machine's own, chat's on or off among them; a control from before
    /// them says nothing, and what's kept stays.
    fn take_flags(&self, flags: Option<&wire::Flags>) {
        let Some(f) = flags else { return };
        let pushed = arugula_proto::flags::Pushed { account: f.account.clone(), team: f.team.clone() };
        match arugula_proto::flags::write_control(&self.state_dir, &pushed) {
            Ok(true) => {
                info!(account = ?f.account, team = ?f.team, "Labs flags from control changed");
                crate::forges::flags_changed();
            }
            Ok(false) => {}
            Err(e) => warn!(error = %e, "can't keep the Labs flags control sent"),
        }
    }

    /// The refresh of a machine joined on control's word (aru-141): no
    /// certificates, rosters or peers to take (`/teams` and `/peers` aren't
    /// asked), since none of them lets anyone in here, and no own
    /// certificate to check. It asks `/api/daemon/trust` only for control's
    /// Labs flags (chat's on/off with them) and to report its version, OS
    /// and arch (#1016), ignoring any certificates or move in the answer;
    /// a control that doesn't answer that for such a machine yet (a 404, or
    /// anything but a refusal) is passed over. It follows control if it
    /// moved, tells it who gets in (read-only links), and fetches the push
    /// subscriptions. A 401 or 410 from either is how it hears it was
    /// dropped.
    async fn refresh_by_control(&self, e: &Enrolled, number: u64) -> anyhow::Result<bool> {
        let took = std::time::Instant::now();
        let mut saved = e.saved.clone();
        match self.get::<wire::TrustAnswer>(e, &self.trust_query()).await {
            Ok(own) => {
                self.take_flags(own.flags.as_ref());
                self.team_box.store(own.team_box, std::sync::atomic::Ordering::SeqCst);
                // A move on control's word (aru-141, Arugula #1004), or one
                // a device signed (which this machine can't check: it holds
                // no devices, and takes only control's word).
                if let Some(m) = own.moved
                    && take_move(&mut saved, m)
                {
                    remote_input_as_moved(&self.state_dir)?;
                }
            }
            Err(err) if err.is::<Refused>() || err.is::<Removed>() => return Err(err),
            Err(err) => tracing::debug!(error = %err, "no flags from control for a machine joined on its word"),
        }
        if let Some(to) = self.where_control_is(&e.saved.url).await {
            info!(from = saved.url, to, "control moved; following it");
            saved.url = to;
        }
        // Its team's roster (Arugula #2308): who its members are and their
        // roles, as control says, for whom it lists as reading its panes'
        // threads and whom control routes. A machine joined into a team
        // with a token or one click holds no pin, and asks too: for the
        // team's lock and who its owners are, which it keeps itself
        // (Arugula #2347).
        if saved.team().is_some() || saved.by_control().is_some_and(|b| b.team.is_some()) {
            let since = saved.team_lock().1.map_or(0, |r| r.version);
            match self.get::<wire::TeamAnswer>(e, &wire::TeamQuery::path(since, &self.features())).await {
                Ok(t) => take_team(&mut saved, t),
                Err(err) if err.is::<Refused>() || err.is::<Removed>() => return Err(err),
                Err(err) => tracing::debug!(error = %err, "control said nothing of this machine's team"),
            }
        }
        // People and teams sessions here are shared with (aru-141, Arugula
        // #1004): asking control about them is what offers a share to
        // someone it doesn't route here yet, and what has it route a team's
        // members. Nobody's certificates count here (there's no root to
        // check them by): a person gets in with control's machine token,
        // and a team's members by the roster control says, as
        // [`take_shared`] takes one on control's word.
        let own = saved.cert.account.clone();
        let accounts: Vec<String> =
            self.acl.list().iter().filter_map(|g| g.principal.strip_prefix("account:").map(str::to_owned)).collect();
        match self
            .get::<BTreeMap<String, PeerCerts>>(
                e,
                &wire::PeersQuery::path(&[own.clone()].iter().chain(&accounts).cloned().collect::<Vec<_>>()),
            )
            .await
        {
            // What to call the account, when control says (the join saved
            // one already).
            Ok(peers) => {
                if let Some(p) = peers.get(&own).filter(|p| !p.name.is_empty()) {
                    saved.login = p.name.clone();
                }
            }
            Err(err) => {
                tracing::debug!(error = %err, "control said nothing of the people sessions here are shared with")
            }
        }
        // And those the owner's browser pinned (#233), for naming their
        // members; they let nobody in.
        let mut pins: BTreeMap<String, TeamPin> = self
            .acl
            .list()
            .iter()
            .filter_map(|g| {
                let team = g.principal.strip_prefix("team:")?;
                Some((team.to_owned(), team_pin(team, g.root.as_deref()?)?))
            })
            .collect();
        for (team, root) in self.team_pins() {
            if let Some(p) = team_pin(&team, &root) {
                pins.entry(team).or_insert(p);
            }
        }
        if !pins.is_empty() {
            let ids: Vec<&str> = pins.keys().map(String::as_str).collect();
            match self
                .get::<BTreeMap<String, wire::SharedTeamAnswer>>(e, &wire::TeamsQuery::path(&ids, &self.features()))
                .await
            {
                Ok(got) => {
                    (saved.shared_teams, saved.held_teams) =
                        take_shared(&e.saved.shared_teams, &e.saved.held_teams, &pins, got);
                }
                Err(err) => {
                    tracing::debug!(error = %err, "control said nothing of the teams sessions here are shared with")
                }
            }
        } else {
            saved.shared_teams.clear();
        }
        let changed = saved.url != e.saved.url
            || saved.moved_at != e.saved.moved_at
            || saved.root != e.saved.root
            || saved.kind != e.saved.kind
            || saved.login != e.saved.login
            || saved.shared_teams != e.saved.shared_teams
            || saved.held_teams != e.saved.held_teams;
        let wrote = (changed || self.unsaved.load(std::sync::atomic::Ordering::SeqCst)) && self.save_or_say(&saved);
        let mut next = Enrolled::build(saved, e.keys.clone(), &self.acl, self.open_agents(), self.said_team_box());
        self.publish(&next).await;
        let subs: wire::PushSubs = self.get(&next, wire::PUSH_SUBS).await?;
        next.push = Self::taken_subs(&next, subs);
        let took_ms = took.elapsed().as_millis() as u64;
        info!(changed, took_ms, "refreshed (joined on control's word)");
        self.install(Some(next));
        self.refreshed.send_modify(|n| *n = (*n).max(number));
        Ok(wrote)
    }

    /// [`Control::save_refreshed`], for a refresh: what it found is taken
    /// in memory either way (new removals count at once, and later
    /// refreshes build on them), so a failure to save is said loudly
    /// rather than leaving the older trust in place, and every refresh
    /// saves again until it can. True if it saved.
    fn save_or_say(&self, saved: &Saved) -> bool {
        let got = self.save_refreshed(saved).unwrap_or_else(|e| {
            error!(
                error = %e,
                dir = %self.state_dir.display(),
                "can't save what control's refresh found; it counts until this daemon restarts, and removals learned since the last save are lost then. Trying again at each refresh"
            );
            self.unsaved.store(true, std::sync::atomic::Ordering::SeqCst);
            false
        });
        if got {
            self.unsaved.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        got
    }

    /// Save what a refresh found, unless the machine left while it was
    /// under way: saving would join it again. True if it saved.
    fn save_refreshed(&self, saved: &Saved) -> anyhow::Result<bool> {
        if !self.state_dir.join(FILE).exists() {
            return Ok(false);
        }
        write_saved(&self.state_dir, saved)?;
        Ok(true)
    }

    /// Ask control what's changed: a hosted box's project, or what control
    /// says of a machine joined on its word. True if it saved
    /// `control.json` (something changed).
    async fn refresh(&self) -> anyhow::Result<bool> {
        let Some(e) = self.enrolled() else { return Ok(false) };
        let number = self.started.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if e.saved.is_hosted() {
            return self.refresh_hosted(&e, number).await;
        }
        // Every other machine is joined on control's word (aru-141), one
        // that pinned a root before included (Arugula #2308).
        self.refresh_by_control(&e, number).await
    }

    /// Notify people through control (M21): every subscription it takes
    /// `to` accepts, encrypted here for that subscription alone. In the
    /// background; [`Control::push_report`] says how it went.
    pub fn push(
        self: &Arc<Self>,
        pane: u32,
        title: &str,
        body: &str,
        extra: Option<serde_json::Value>,
        to: impl Fn(&Principal) -> bool,
    ) {
        let Some((e, subs, payload, urgency)) = self.to_push(pane, title, body, extra, to) else {
            info!(pane, "no push through control: not joined, or nobody it's for has a device subscribed");
            return;
        };
        let me = self.clone();
        crate::task::spawn(async move {
            let got = me.relay_push(&e, subs, &payload, urgency).await;
            info!(pane, matched = got.matched, relayed = got.relayed, refused = got.refused, "pushed through control");
        });
    }

    /// [`Control::push`], waited for (#232): how many subscriptions `to`
    /// matched, how many control took, and how many it refused (someone
    /// it doesn't route to this daemon). `extra.tag` names the
    /// notification (`invite-7`) in place of the pane's.
    pub async fn push_report(
        &self,
        pane: u32,
        title: &str,
        body: &str,
        extra: Option<serde_json::Value>,
        to: impl Fn(&Principal) -> bool,
    ) -> Pushed {
        let Some((e, subs, payload, urgency)) = self.to_push(pane, title, body, extra, to) else {
            return Pushed::default();
        };
        self.relay_push(&e, subs, &payload, urgency).await
    }

    /// The subscriptions `to` picks, what to tell them, and how urgently
    /// ([`crate::push::urgency`]).
    fn to_push(
        &self,
        pane: u32,
        title: &str,
        body: &str,
        extra: Option<serde_json::Value>,
        to: impl Fn(&Principal) -> bool,
    ) -> Option<(Arc<Enrolled>, Vec<PushSub>, String, &'static str)> {
        let e = self.enrolled()?;
        // A team's other owner's devices are the owner's, and theirs by
        // account too (#386): `account:<id>` picks them alone.
        let picks =
            |(p, s): &&(Principal, PushSub)| to(p) || (p.is_owner() && e.co_owner(&s.account).is_some_and(|c| to(&c)));
        let subs: Vec<PushSub> = e.push.iter().filter(picks).map(|(_, s)| s.clone()).collect();
        if subs.is_empty() {
            return None;
        }
        let mut payload = crate::push::payload(pane, title, body, extra);
        payload.entry("daemon").or_insert_with(|| e.saved.cert.device.clone().into());
        let urgency = crate::push::urgency(&payload);
        let payload = serde_json::Value::Object(payload).to_string();
        Some((e, subs, payload, urgency))
    }

    /// Notify one device (S33: wake a hand). False when control has no
    /// subscription from it that we trust. Only the owner's devices are
    /// hands, and a subscription's `device` is what its page said, which
    /// nobody signs: only the owner's subscriptions are looked at.
    pub fn push_device(self: &Arc<Self>, device: &str, payload: serde_json::Value) -> bool {
        let Some(e) = self.enrolled() else { return false };
        let subs: Vec<PushSub> =
            e.push.iter().filter(|(p, s)| p.is_owner() && s.device == device).map(|(_, s)| s.clone()).collect();
        if subs.is_empty() {
            return false;
        }
        let mut payload = payload;
        payload["daemon"] = e.saved.cert.device.clone().into();
        let payload = payload.to_string();
        let me = self.clone();
        crate::task::spawn(async move { me.relay_push(&e, subs, &payload, "high").await });
        true
    }

    /// Relay `payload` to each of `subs` through control, at `urgency`:
    /// control's APNs rings only for `high` (Arugula #1432).
    async fn relay_push(&self, e: &Enrolled, subs: Vec<PushSub>, payload: &str, urgency: &str) -> Pushed {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let mut got = Pushed { matched: subs.len(), ..Default::default() };
        for s in subs {
            let (Ok(ua), Ok(auth)) = (b64.decode(&s.p256dh), b64.decode(&s.auth)) else { continue };
            let Ok(body) = crate::push::encrypt(
                payload.as_bytes(),
                &ua,
                &auth,
                &crate::push::new_secret(),
                &crate::push::random::<16>(),
            ) else {
                continue;
            };
            let req = wire::PushRequest {
                endpoint: s.endpoint,
                body: base64::engine::general_purpose::STANDARD.encode(body),
                ttl: None,
                // `high` is control's default: said only when it isn't.
                urgency: (urgency != "high").then(|| urgency.to_owned()),
            };
            match self.post_json(e, wire::PUSH, &req).send().await {
                Ok(r) if r.status().is_success() => {
                    got.relayed += 1;
                    // What the device's push service said (APNs' for the
                    // iPhone app): control took it, and it may still not have
                    // gone (#1260).
                    if let Ok(a) = r.json::<wire::PushAnswer>().await
                        && !(200..300).contains(&a.status)
                    {
                        warn!(status = a.status, service = %service(&req.endpoint), "a push service refused a push");
                    }
                }
                Ok(r) if r.status() == reqwest::StatusCode::FORBIDDEN => got.refused += 1,
                Ok(r) => warn!(status = %r.status(), "control didn't relay a push"),
                Err(err) => warn!(error = %err, "can't push through control"),
            }
        }
        got
    }

    /// M40: a read-only installation token for a GitHub repository from
    /// control's GitHub App (for a box with no `gh` login), and the
    /// account's GitHub login. Never logged.
    pub async fn github_token(&self, repo: &str) -> Result<wire::forge::GithubToken, String> {
        let e = self.enrolled().ok_or("not joined to Arugula cloud")?;
        let res = self
            .post_json(&e, wire::forge::GITHUB_TOKEN, &wire::forge::GithubTokenRequest { repo: repo.to_owned() })
            .send()
            .await
            .map_err(|e| format!("can't reach control: {e}"))?;
        let status = res.status();
        let v: serde_json::Value = res.json().await.unwrap_or_default();
        if !status.is_success() {
            return Err(v["error"].as_str().map_or_else(|| format!("control said {status}"), str::to_owned));
        }
        Ok(serde_json::from_value(v).unwrap_or_default())
    }

    /// A call to control's platform routes (Cloud workspaces' `/api/workspaces`
    /// and `/api/projects/...`, issues, runs, forge operations) as this
    /// machine (#1094): signed with its key, so control acts as its
    /// account, the machine's owner. The error is control's own words, or
    /// what to do about it, for an agent to read. An agent's call: it waits
    /// out a short maintenance window (M141), and answers within
    /// [`AGENT_LIMIT`] all told, so a tool call never hangs on control
    /// (Arugula #1850).
    pub async fn cloud(
        &self,
        method: reqwest::Method,
        path_and_query: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, CloudRefused> {
        let write = method != reqwest::Method::GET;
        within(AGENT_LIMIT, write, self.cloud_with(Some(AGENT_PATIENCE), method, path_and_query, body)).await
    }

    /// [`cloud`](Self::cloud) for what nobody waits on (a closed
    /// session's word to control): it waits out a maintenance window for
    /// up to five minutes, as [`Patience::AGENT`] does.
    pub async fn cloud_patient(
        &self,
        method: reqwest::Method,
        path_and_query: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, CloudRefused> {
        self.cloud_with(Some(Patience::AGENT), method, path_and_query, body).await
    }

    /// [`cloud`](Self::cloud) without waiting out a maintenance window,
    /// which it says as [`CloudRefused::Maintenance`]: for a call that
    /// shouldn't hang, such as `capabilities`, which answers in seconds.
    pub async fn cloud_now(
        &self,
        method: reqwest::Method,
        path_and_query: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, CloudRefused> {
        self.cloud_with(None, method, path_and_query, body).await
    }

    /// [`cloud_now`](Self::cloud_now) for a read an agent's call may wait
    /// on, such as a team Doc's (Arugula #2415): within [`AGENT_LIMIT`], and
    /// by the call's end inside [`agent_call`], said as [`no_answer`].
    pub async fn cloud_read_now(&self, path_and_query: &str) -> Result<serde_json::Value, CloudRefused> {
        within(AGENT_LIMIT, false, self.cloud_with(None, reqwest::Method::GET, path_and_query, None)).await
    }

    async fn cloud_with(
        &self,
        patience: Option<Patience>,
        method: reqwest::Method,
        path_and_query: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, CloudRefused> {
        let bytes = body.map(|b| serde_json::to_vec(b).unwrap_or_default()).unwrap_or_default();
        self.cloud_raw(patience, method, path_and_query, bytes, body.map(|_| "application/json")).await
    }

    /// [`cloud`](Self::cloud) with a body of bytes as they are, such as a
    /// file for chat (#107), not JSON.
    pub async fn cloud_bytes(
        &self,
        method: reqwest::Method,
        path_and_query: &str,
        bytes: Vec<u8>,
    ) -> Result<serde_json::Value, CloudRefused> {
        let write = method != reqwest::Method::GET;
        let sent =
            self.cloud_raw(Some(AGENT_PATIENCE), method, path_and_query, bytes, Some("application/octet-stream"));
        within(AGENT_LIMIT, write, sent).await
    }

    /// A chat file's bytes to the upload a ticket named (Arugula #2416):
    /// `path` on control, `POST`ed once with no signature, since the token
    /// in it is the ticket and a signed body is at most 1 MiB. Not tried
    /// again: the ticket is spent once control has the bytes.
    pub async fn cloud_upload(&self, path: &str, bytes: Vec<u8>) -> Result<serde_json::Value, CloudRefused> {
        let e = self.enrolled().ok_or(CloudRefused::NotJoined)?;
        let sent = async {
            let res = self
                .http
                .post(format!("{}{path}", e.saved.url))
                .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
                .body(bytes)
                .send()
                .await
                .map_err(|e| {
                    let timed_out = e.is_timeout();
                    let e = format!("{:#}", anyhow::Error::from(e));
                    info!(error = %e, "control didn't take a chat file");
                    CloudRefused::Unreachable(if timed_out { no_answer(TRY_LIMIT, true) } else { e })
                })?;
            let status = res.status().as_u16();
            let got = res.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
            let v: serde_json::Value = serde_json::from_slice(&got).unwrap_or_default();
            if (200..300).contains(&status) {
                return Ok(v);
            }
            if maintenance::is_maintenance(status, &got) {
                return Err(CloudRefused::Maintenance);
            }
            let said = refusal_said(status, &v, &got);
            Err(CloudRefused::Said { status, said, reason: v["reason"].as_str().map(str::to_owned) })
        };
        within(AGENT_LIMIT, true, sent).await
    }

    /// A file from control (a chat file's, #538), to read a chunk at a
    /// time, and the name control gave it (`Content-Disposition`'s, plain
    /// ASCII): refused past `max` bytes, before it's read when control says
    /// its length, else as it comes. Waits out a maintenance window as an
    /// agent's call does, and starts within [`AGENT_LIMIT`].
    pub async fn cloud_file(&self, path: &str, max: u64) -> Result<(CloudFile, Option<String>), CloudRefused> {
        within(AGENT_LIMIT, false, self.cloud_file_now(path, max)).await
    }

    async fn cloud_file_now(&self, path: &str, max: u64) -> Result<(CloudFile, Option<String>), CloudRefused> {
        let e = self.enrolled().ok_or(CloudRefused::NotJoined)?;
        let character = self.acting_token(Some(AGENT_PATIENCE)).await?;
        let mut waits = maintenance::Waits::new(AGENT_PATIENCE);
        loop {
            let res = self.http.get(format!("{}{path}", e.saved.url)).header(AUTH, self.sign(&e, "GET", path, &[]));
            let res = with_character(res, character.as_deref())
                .send()
                .await
                .map_err(|e| CloudRefused::Unreachable(format!("{:#}", anyhow::Error::from(e))))?;
            let status = res.status().as_u16();
            if (200..300).contains(&status) {
                if let Some(n) = res.content_length().filter(|n| *n > max) {
                    return Err(CloudFile::too_big(status, &n.to_string(), max));
                }
                let name = res
                    .headers()
                    .get(reqwest::header::CONTENT_DISPOSITION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(disposition_name);
                return Ok((CloudFile { res, max, read: 0 }, name));
            }
            let asked =
                maintenance::retry_after(res.headers().get(reqwest::header::RETRY_AFTER).and_then(|v| v.to_str().ok()));
            let got = res.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
            if maintenance::may_retry("GET", status, &got)
                && let Some(wait) = waits.next(asked)
            {
                tokio::time::sleep(wait).await;
                continue;
            }
            if maintenance::is_maintenance(status, &got) {
                return Err(CloudRefused::Maintenance);
            }
            let v: serde_json::Value = serde_json::from_slice(&got).unwrap_or_default();
            let said = refusal_said(status, &v, &got);
            return Err(CloudRefused::Said { status, said, reason: v["reason"].as_str().map(str::to_owned) });
        }
    }

    async fn cloud_raw(
        &self,
        patience: Option<Patience>,
        method: reqwest::Method,
        path_and_query: &str,
        bytes: Vec<u8>,
        content_type: Option<&str>,
    ) -> Result<serde_json::Value, CloudRefused> {
        let e = self.enrolled().ok_or(CloudRefused::NotJoined)?;
        // A character's session's call carries its credential (Arugula
        // #1910), or isn't sent.
        let acting = crate::acting::current();
        let character = self.acting_token(patience).await?;
        let build = || {
            let req = self
                .http
                .request(method.clone(), format!("{}{path_and_query}", e.saved.url))
                .header(AUTH, self.sign(&e, method.as_str(), path_and_query, &bytes));
            let req = with_character(req, character.as_deref());
            match content_type {
                Some(t) => req.header(reqwest::header::CONTENT_TYPE, t).body(bytes.clone()),
                None => req,
            }
        };
        let write = method != reqwest::Method::GET;
        let (status, got) = self.patiently(method.as_str(), path_and_query, patience, build).await.map_err(|e| {
            // A try that ran out says so as an agent's call does (Arugula
            // #2412), not as "connection error: timed out".
            let timed_out = e.is_timeout();
            // With its causes: reqwest's own words are only "error sending
            // request", which can't tell a timeout from a dropped
            // connection (Arugula #621).
            let e = format!("{:#}", anyhow::Error::from(e));
            info!(path = path_and_query, error = %e, "control didn't answer");
            CloudRefused::Unreachable(if timed_out { no_answer(TRY_LIMIT, write) } else { e })
        })?;
        let v: serde_json::Value = serde_json::from_slice(&got).unwrap_or_default();
        if (200..300).contains(&status) {
            return Ok(v);
        }
        if maintenance::is_maintenance(status, &got) {
            return Err(CloudRefused::Maintenance);
        }
        let said = refusal_said(status, &v, &got);
        if status == 401
            && v["reason"].as_str() == Some(wire::sessions::CHARACTER_REFUSED)
            && let Some(a) = &acting
        {
            // Expired, revoked or moved: the next call mints again.
            self.credentials.forget(a);
        }
        Err(match (status, said.as_str()) {
            (404, "hosted workspaces aren't set up on this control") => CloudRefused::Off,
            // A control from before #1094 takes only people there.
            (401, "sign in first") => CloudRefused::OldControl,
            _ => CloudRefused::Said { status, said, reason: v["reason"].as_str().map(str::to_owned) },
        })
    }

    /// This machine's characters' credentials (Arugula #1910).
    pub fn credentials(&self) -> &crate::acting::Credentials {
        &self.credentials
    }

    /// The credential the running call carries: its character's, when it's
    /// made for one ([`crate::acting::as_character`]).
    async fn acting_token(&self, patience: Option<Patience>) -> Result<Option<String>, CloudRefused> {
        match crate::acting::current() {
            Some(a) => self.character_token(patience, &a).await,
            None => Ok(None),
        }
    }

    /// The credential `a`'s calls carry: the one held, else one minted now
    /// (`CHARACTER_CREDENTIALS`, as the machine). None from a control from
    /// before credentials (its 404 has no reason), whose calls go as the
    /// machine's, as before. Any other failure refuses the call: it's
    /// never sent as the machine instead.
    async fn character_token(&self, patience: Option<Patience>, a: &Acting) -> Result<Option<String>, CloudRefused> {
        let now = now_ms();
        if let Some(t) = self.credentials.fresh(a, now) {
            return Ok(Some(t));
        }
        if self.credentials.old_control() {
            return old_control(a);
        }
        let _one = self.credentials.minting.lock().await;
        if let Some(t) = self.credentials.fresh(a, now_ms()) {
            return Ok(Some(t));
        }
        let ask = wire::sessions::CharacterCredentialAsk {
            character: a.character.clone(),
            zone: a.zone.clone(),
            session: a.session.clone(),
            call: a.call.clone(),
        };
        let body = serde_json::to_vec(&ask).unwrap_or_default();
        let path = wire::sessions::CHARACTER_CREDENTIALS;
        let sent = crate::acting::as_machine(self.cloud_raw(
            patience,
            reqwest::Method::POST,
            path,
            body,
            Some("application/json"),
        ));
        match Box::pin(sent).await {
            Ok(v) => {
                let c: wire::sessions::CharacterCredential =
                    serde_json::from_value(v).map_err(|_| CloudRefused::Said {
                        status: 502,
                        said: "control's answer for this character's credential wasn't one".into(),
                        reason: None,
                    })?;
                info!(character = %a.character, zone = %a.zone, expires_at = c.expires_at, "minted a character's credential");
                let token = c.token.clone();
                self.credentials.keep(a, c, now_ms());
                Ok(Some(token))
            }
            Err(CloudRefused::Said { status: 404, reason: None, .. } | CloudRefused::OldControl) => {
                info!("control has no character credentials yet: a character's calls go as this machine's");
                self.credentials.found_old_control();
                old_control(a)
            }
            Err(CloudRefused::Said { status, said, reason }) => Err(CloudRefused::Said {
                status,
                said: format!("this character's session has no credential for its calls: {said}"),
                reason,
            }),
            Err(e) => Err(e),
        }
    }

    /// Revoke `a`'s credential at control: its session closed. Only that
    /// session's goes (Arugula #1914). Only logged when control can't.
    pub async fn revoke_character(&self, a: &Acting) {
        let body = wire::sessions::CharacterCredentialRevoke {
            character: a.character.clone(),
            zone: a.zone.clone(),
            session: Some(a.session.clone()),
        };
        let body = serde_json::to_value(&body).unwrap_or_default();
        let sent = self.cloud_patient(reqwest::Method::POST, wire::sessions::CHARACTER_CREDENTIALS_REVOKE, Some(&body));
        if let Err(e) = crate::acting::as_machine(sent).await {
            let (character, zone) = (&a.character, &a.zone);
            info!(%character, %zone, error = ?e, "couldn't revoke a character's credential: it lapses on its own");
        }
    }

    /// Where shared Docs are opened (#1064), from control's `/control.json`
    /// when it keeps them. The refusals say what to do.
    pub async fn doc_viewer(&self) -> Result<String, String> {
        let e = self.enrolled().ok_or(DOC_NOT_JOINED)?;
        // Kept ten minutes, so opening a Doc doesn't ask control each time;
        // a refused call about a link forgets it (`doc_call`).
        if let Some((at, url, viewer)) = self.doc_info.lock().unwrap().as_ref()
            && *url == e.saved.url
            && at.elapsed() < DOC_INFO_TTL
        {
            return Ok(viewer.clone());
        }
        let at = format!("{}{}", e.saved.url.trim_end_matches('/'), wire::CONTROL_JSON);
        let docs: wire::ControlDocs = self
            .http
            .get(at)
            .send()
            .await
            .map_err(|e| format!("can't reach control: {e}"))?
            .json()
            .await
            .map_err(|_| DOC_NO_LINKS.to_owned())?;
        match (docs.doc_links, docs.doc_viewer) {
            (Some(_), Some(v)) if !v.is_empty() => {
                let v = v.trim_end_matches('/').to_owned();
                *self.doc_info.lock().unwrap() = Some((std::time::Instant::now(), e.saved.url.clone(), v.clone()));
                Ok(v)
            }
            _ => Err(DOC_NO_LINKS.into()),
        }
    }

    /// A signed call about a shared Doc (`/api/doc-links/…`): the status and
    /// the JSON control answered. `body` is signed over exactly as sent.
    pub async fn doc_call(&self, method: &str, path: &str, body: Vec<u8>) -> Result<(u16, serde_json::Value), String> {
        let e = self.enrolled().ok_or(DOC_NOT_JOINED)?;
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
        let kind = if method == "POST" { "application/json" } else { "application/octet-stream" };
        let character = self.acting_token(None).await.map_err(|e| e.to_string())?;
        let res = self
            .http
            .request(m, format!("{}{path}", e.saved.url))
            .header(AUTH, self.sign(&e, method, path, &body))
            .header(reqwest::header::CONTENT_TYPE, kind)
            .body(body);
        let res =
            with_character(res, character.as_deref()).send().await.map_err(|e| format!("can't reach control: {e}"))?;
        let status = res.status().as_u16();
        if status != 200 {
            *self.doc_info.lock().unwrap() = None;
        }
        Ok((status, res.json().await.unwrap_or_default()))
    }

    /// The status of an anonymous GET, as a visitor's browser would see it.
    pub async fn doc_probe(&self, url: &str) -> Result<u16, String> {
        let res = self.http.get(url).send().await.map_err(|e| format!("can't reach control: {e}"))?;
        Ok(res.status().as_u16())
    }

    /// Those of `got` this daemon pushes to, and whose they are: each is
    /// the person control's `roles` says its account is here. Control
    /// decides who reaches a machine (aru-141), so a signature, if a
    /// subscription still carries one (#1007), changes nothing. Control
    /// lists there only accounts that may reach this machine; one from
    /// before it lists none, and then none count. A deploy's box lets
    /// nobody in, so it takes none.
    fn taken_subs(e: &Enrolled, got: wire::PushSubs) -> Vec<(Principal, PushSub)> {
        if e.saved.purpose().is_some_and(Purpose::deploys) {
            return Vec::new();
        }
        let hosted = e.saved.is_hosted();
        got.subs
            .into_iter()
            .filter_map(|s| {
                let role = *got.roles.get(&s.account)?;
                Some((role_principal(role, &s.account, hosted, e.owner_role_owns(&s.account)), s))
            })
            .collect()
    }

    /// Tell control which accounts get in (it routes them; we decide).
    async fn publish(&self, e: &Enrolled) {
        let links = self.acl.links_until();
        let body = wire::AccessList { accounts: let_in(e, &self.acl), links_until: links, agents: e.agent_accounts() };
        if self.published.lock().unwrap().as_ref() == Some(&body) {
            return;
        }
        let res = self.post_json(e, wire::ACCESS, &body).send().await;
        match res {
            Ok(r) if r.status().is_success() => *self.published.lock().unwrap() = Some(body),
            Ok(r) => warn!(status = %r.status(), "control refused the access list"),
            Err(err) => warn!(error = %err, "can't tell control who gets in"),
        }
    }

    /// Run for good: notice joins and leaves, keep certificates fresh, and
    /// keep the relay socket up while enrolled.
    pub fn start(self: &Arc<Self>, app: Arc<App>) {
        crate::chat_readers::start(self.clone(), app.clone());
        let (a, r) = (app.clone(), app.clone());
        self.run(
            move || app.mux.send(crate::mux::Cmd::AclChanged),
            move |me| crate::task::spawn(keep_relay(me, a.clone())),
            move |url| crate::setup::rejoin(r.clone(), url),
        );
    }

    /// [`Control::start`]'s loop: `acl_changed` after each reload and
    /// refresh, `relay_with` to keep the socket up, `rejoin` (control's
    /// URL) when control says this machine was removed (#330).
    fn run(
        self: &Arc<Self>,
        acl_changed: impl Fn() + Send + 'static,
        relay_with: impl Fn(Arc<Self>) -> tokio::task::JoinHandle<()> + Send + 'static,
        rejoin: impl Fn(String) + Send + 'static,
    ) {
        let me = self.clone();
        crate::task::spawn(async move {
            // From the file as it was last read (`new` reads it), not as
            // this task first runs: a hosted box's enrollment, written in
            // between, would look like nothing changed, and the daemon would
            // never know it's in.
            let mut stamp = *me.loaded.lock().unwrap();
            // When certificates were last fetched; `None`: fetch now.
            let mut last_refresh: Option<std::time::Instant> = None;
            let mut relay: Option<tokio::task::JoinHandle<()>> = None;
            loop {
                let now = file_stamp(&me.state_dir);
                if now != stamp {
                    stamp = now;
                    let was = me.enrolled();
                    me.reload();
                    if let (Some(was), None) = (was, me.enrolled()) {
                        me.noticed_gone(&was.saved);
                    }
                    acl_changed();
                    if let Some(r) = relay.take() {
                        r.abort();
                    }
                    me.set_link(|l| *l = Link { dropped: l.dropped.take(), ..Default::default() });
                    last_refresh = None;
                }
                if let Some(en) = me.enrolled() {
                    let every = if me.dropped_now() {
                        DROPPED_RETRY
                    } else if me.no_relay {
                        Duration::from_secs(10)
                    } else {
                        REFRESH
                    };
                    if last_refresh.is_none_or(|t| t.elapsed() >= every) {
                        last_refresh = Some(std::time::Instant::now());
                        let refreshed = me.refresh().await;
                        // Past its own save only: a leave or a join again
                        // while it was under way is noticed next time round.
                        if matches!(refreshed, Ok(true)) {
                            stamp = file_stamp(&me.state_dir);
                        }
                        match refreshed {
                            // Roles may have changed: re-filter everyone.
                            // Someone an invite waits for may be reachable.
                            // Beside the loop: a slow control doesn't hold up
                            // the next refresh.
                            Ok(_) => {
                                me.not_dropped();
                                me.set_link(|l| {
                                    l.seen_ms = Some(now_ms());
                                    l.refresh_error = None;
                                });
                                acl_changed();
                                let m = me.clone();
                                crate::task::spawn(async move { m.retry_invites().await });
                            }
                            // Removed from a browser (#330): dropped (#325),
                            // and a new key asks to join the same control
                            // again.
                            Err(e) if e.is::<Removed>() => {
                                if en.saved.is_hosted() {
                                    warn!(error = %e, "hosted: this machine was removed from its project");
                                } else {
                                    warn!(error = %e, "this machine was removed from its account; joining again with a new key");
                                }
                                let said = e.downcast_ref::<Removed>().map(|r| r.said.clone()).unwrap_or_default();
                                me.dropped(&en, said);
                                // A hosted machine never joins again: the
                                // platform makes its box anew (M178).
                                if !en.saved.is_hosted() {
                                    rejoin(en.saved.url.clone());
                                }
                            }
                            // Refused: control may have dropped it (#325).
                            Err(e) if e.is::<Refused>() => {
                                let said = e.downcast_ref::<Refused>().map(|r| r.0.clone()).unwrap_or_default();
                                if !me.check_dropped(&en, &said).await {
                                    warn!(error = %e, "can't refresh certificates from control");
                                }
                            }
                            Err(e) => {
                                warn!(error = %e, "can't refresh certificates from control");
                                me.set_link(|l| l.refresh_error = Some(e.to_string()));
                            }
                        }
                    }
                    if me.dropped_now() {
                        // Nothing to dial: control would refuse it.
                        if let Some(r) = relay.take() {
                            r.abort();
                        }
                    } else if !me.no_relay && relay.as_ref().is_none_or(|r| r.is_finished()) {
                        relay = Some(relay_with(me.clone()));
                    }
                } else {
                    if let Some(r) = relay.take() {
                        r.abort();
                    }
                    // Not in control: only this machine's own flags count
                    // (#347). Cheap when there's nothing to remove.
                    if let Ok(true) = arugula_proto::flags::forget_control(&me.state_dir) {
                        info!("not in control: its Labs flags no longer apply here");
                        crate::features::left_control(&me.state_dir);
                    }
                }
                tokio::select! {
                    _ = tokio::time::sleep(WATCH) => {}
                    _ = me.nudge.notified() => last_refresh = None,
                }
            }
        });
    }
}

fn file_stamp(dir: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(dir.join(FILE)).and_then(|m| m.modified()).ok()
}

/// How long control's word that tokens ended is kept: past it, every token
/// it names has run out ([`MAX_LIFETIME_SECS`] after it was issued, give or
/// take [`CLOCK_SKEW_SECS`]), so none can open a channel anyway.
const ENDED_KEPT: Duration = Duration::from_secs(MAX_LIFETIME_SECS + 2 * CLOCK_SKEW_SECS);

/// A socket dialed this recently is kept through a resume's signal: it was
/// dialed after the pause.
const RESUME_QUIET: Duration = Duration::from_secs(2);

/// The longest a [`DialHold`] keeps the relay from dialing: well within
/// the hub's wait for a woken box (the platform's `DIAL_WAIT`, a minute).
pub const HOLD_MAX: Duration = Duration::from_secs(45);

/// [`Control::hold_dial`]'s hold, dropped to let the relay dial.
pub struct DialHold(watch::Sender<u32>);

impl Drop for DialHold {
    fn drop(&mut self) {
        self.0.send_modify(|n| *n = n.saturating_sub(1));
    }
}

/// The relay socket, redialled with backoff while enrolled.
async fn keep_relay(control: Arc<Control>, app: Arc<App>) {
    let (accept, mut streams) = mpsc::unbounded_channel();
    let a = app.clone();
    crate::task::spawn(async move {
        while let Some(s) = streams.recv().await {
            crate::task::spawn(crate::e2e::serve_stream(a.clone(), s));
        }
    });
    // Raw streams: a guest's ssh connection through control's jump host
    // (M65), which ends here.
    let (raw, mut raws) = mpsc::unbounded_channel::<(Vec<u8>, tokio::io::DuplexStream)>();
    let a = app.clone();
    crate::task::spawn(async move {
        while let Some((kind, s)) = raws.recv().await {
            crate::lab_hooks::labs().serve_raw(&a, &kind, s);
        }
    });
    let mut backoff = Duration::from_secs(1);
    let mut resumes = control.resumes.load(std::sync::atomic::Ordering::SeqCst);
    loop {
        control.dial_held().await;
        let Some(e) = control.enrolled() else { return };
        let started = std::time::Instant::now();
        let mut wait = None;
        // A resume (M180) ends the socket and skips the wait: the hub's
        // wake (M182) is waiting on this dial.
        let mut now = false;
        // By the wall clock, which a pause doesn't stop.
        let dialed = std::time::SystemTime::now();
        let once = relay_once(&control, &app, &e, &accept, &raw);
        tokio::pin!(once);
        let r = loop {
            tokio::select! {
                r = &mut once => break r,
                _ = control.resumed.notified() => {
                    // A second sign of the same resume (the clock, then the
                    // sandbox id file, a tick apart): this socket was dialed
                    // for it, and dropping it would cut what the hub just
                    // opened on it (M182).
                    if dialed.elapsed().is_ok_and(|d| d < RESUME_QUIET) {
                        continue;
                    }
                    now = true;
                    break Ok(());
                }
            }
        };
        control.set_link(|l| l.relay = false);
        match r {
            Ok(()) if now => info!("resumed: dialling control's relay again now"),
            Ok(()) => info!("relay socket closed"),
            Err(err) => {
                warn!(error = %err, "can't reach control's relay");
                control.set_link(|l| l.relay_error = Some(format!("can't reach control's relay: {err}")));
                wait = err.downcast_ref::<crate::relay_ws::Busy>().map(|b| b.wait);
            }
        }
        // Control may have hung up because this machine was removed
        // (#330): find out now, not at the next refresh.
        control.poke();
        // A resume that came as the old socket failed, which the select
        // above may have taken first (M182: the hub hung up on the frozen
        // socket, and its wake waits on this dial).
        let n = control.resumes.load(std::sync::atomic::Ordering::SeqCst);
        let now = now || n != resumes;
        resumes = n;
        if started.elapsed() > Duration::from_secs(30) || now {
            backoff = Duration::from_secs(1);
        }
        if now {
            continue;
        }
        let jitter = Duration::from_millis(u64::from(std::process::id() % 500));
        let pause = match wait {
            // A full relay (#344): wait as long as control asked, and up to
            // as long again, so its daemons don't all come back at once.
            Some(w) => w.max(backoff) + spread(w),
            None => backoff + jitter,
        };
        tokio::select! {
            _ = tokio::time::sleep(pause) => backoff = (backoff * 2).min(Duration::from_secs(60)),
            _ = control.resumed.notified() => {
                info!("resumed: dialling control's relay again now");
                backoff = Duration::from_secs(1);
            }
        }
    }
}

/// A random wait up to `w`.
fn spread(w: Duration) -> Duration {
    let mut b = [0u8; 4];
    let _ = getrandom::fill(&mut b);
    w.mul_f64(f64::from(u32::from_le_bytes(b)) / f64::from(u32::MAX))
}

async fn relay_once(
    control: &Control,
    app: &Arc<App>,
    e: &Enrolled,
    accept: &mpsc::UnboundedSender<tokio::io::DuplexStream>,
    raw: &mpsc::UnboundedSender<(Vec<u8>, tokio::io::DuplexStream)>,
) -> anyhow::Result<()> {
    let mut url = reqwest::Url::parse(&e.saved.url)?.join(wire::RELAY_DIAL)?;
    if let Some(urls) = wire::DialQuery::new(&control.direct_urls).urls {
        url.query_pairs_mut().append_pair("urls", &urls);
    }
    let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(scheme).map_err(|()| anyhow::anyhow!("bad control URL"))?;
    let signed = format!("{}?{}", url.path(), url.query().unwrap_or_default());
    let ws = crate::relay_ws::open_ws(&url, &[(AUTH, &control.sign(e, "GET", &signed, b""))]).await?;
    info!(control = e.saved.url, "connected to control's relay");
    control.set_link(|l| {
        l.relay = true;
        l.relay_error = None;
        l.seen_ms = Some(now_ms());
    });
    control.connects.send_modify(|n| *n += 1);
    // M40: forge subscriptions out, pokes and heartbeats in. M65: guest
    // routes out, control's answers in. M168: the ops this machine knows
    // out, control's asks in, and their answers out.
    let (answers, queue) = mpsc::unbounded_channel();
    let ops_app = app.clone();
    let on_text = move |t: &str| {
        // A sign-in that ended, or a role that changed (Arugula #2311).
        if let Ok(ended) = serde_json::from_str::<TokensEnded>(t) {
            control.tokens_ended(ended);
            return;
        }
        if !crate::lab_hooks::labs().heard_from_control(t) && !crate::forges::op_from_control(&ops_app, t, &answers) {
            crate::forges::from_control(t);
        }
    };
    let mut out = vec![crate::forges::ops_message(control.state_dir()), control.activity.subscribe()];
    out.extend(crate::lab_hooks::labs().control_out());
    out.extend(crate::forges::watch_messages());
    let texts = crate::relay_ws::Texts { on_text: &on_text, out, queue: Some(queue) };
    crate::relay_ws::serve_mux(ws, accept, Some(raw), Some(&control.nudge), Some(texts)).await
}

/// How long an agent's call to control's platform routes takes at most
/// ([`Control::cloud`]): its tries and any maintenance waits together. A
/// `watch` create once hung for 15 minutes on a flaky network (Arugula
/// #1850); past this the agent hears that control didn't answer, and can
/// try again.
pub const AGENT_LIMIT: Duration = Duration::from_secs(30);

/// How long one try of a call to control waits for its answer
/// ([`Control`]'s client).
const TRY_LIMIT: Duration = Duration::from_secs(20);

/// An agent's call waits out this much of a maintenance window, so that
/// it says so (calmly, [`CloudRefused::Maintenance`]) within
/// [`AGENT_LIMIT`].
const AGENT_PATIENCE: Patience = Patience { total: Duration::from_secs(15), ..Patience::AGENT };

/// What a call that outlasted `limit` says. A read may simply be tried
/// again; a write (any method but GET) may have reached control before
/// its answer was lost, and sent again it could be made twice.
fn no_answer(limit: Duration, write: bool) -> String {
    let secs = limit.as_secs_f64();
    if write {
        format!("no answer in {secs}s; it may have gone through: check before trying again")
    } else {
        format!("no answer in {secs}s; try again")
    }
}

/// `call`, or, if it takes longer than `limit`, [`CloudRefused::Unreachable`]
/// saying so ([`no_answer`]). Inside an agent's tool call ([`agent_call`]) it
/// ends by the call's end too, and says the call's limit when that's what
/// ran out (Arugula #2412).
async fn within<T>(
    limit: Duration,
    write: bool,
    call: impl std::future::Future<Output = Result<T, CloudRefused>>,
) -> Result<T, CloudRefused> {
    let own = tokio::time::Instant::now() + limit;
    let (ends, limit) = match CALL_ENDS.try_with(|c| *c) {
        Ok((ends, of_call)) if ends < own => (ends, of_call),
        _ => (own, limit),
    };
    tokio::time::timeout_at(ends, call).await.unwrap_or_else(|_| {
        info!(limit = limit.as_secs_f64(), write, "control didn't answer in time");
        Err(CloudRefused::Unreachable(no_answer(limit, write)))
    })
}

/// How long past its limit an agent's tool call has to answer with what
/// control's calls said ([`agent_call`]): 2 seconds of 30.
fn call_grace(limit: Duration) -> Duration {
    (limit / 10).min(Duration::from_secs(2))
}

tokio::task_local! {
    /// When the agent's tool call running here ends at the latest, and
    /// its limit ([`agent_call`]).
    static CALL_ENDS: (tokio::time::Instant, Duration);
}

/// How long an agent's tool call that reaches control takes at most:
/// [`AGENT_LIMIT`], or in a debug build `ARUGULA_AGENT_LIMIT_MS`, for tests
/// that don't wait 30 seconds.
pub fn agent_limit() -> Duration {
    cfg!(debug_assertions)
        .then(|| std::env::var("ARUGULA_AGENT_LIMIT_MS").ok()?.parse().ok())
        .flatten()
        .map_or(AGENT_LIMIT, Duration::from_millis)
}

/// Run `call`, an agent's tool call that reaches control, so that it
/// answers within `limit` all told (Arugula #2412). Its calls to control
/// share the limit, so a tool that makes several in a row (`read_thread`
/// on `staff`: the project, the staff room, then its messages) can't take
/// 30 seconds for each; the one that runs out says so, as [`no_answer`].
/// The tool then has [`call_grace`] to answer with that (or to do without,
/// as `doc new` keeps a Doc here); what else it waits on (the mux, a
/// subprocess) is cut there, said the same way: `write` for a tool that
/// changes things. One inside another ends by the outer one's end.
pub async fn agent_call<T>(
    limit: Duration,
    write: bool,
    call: impl std::future::Future<Output = T>,
) -> Result<T, String> {
    let own = tokio::time::Instant::now() + limit;
    let (ends, limit) = match CALL_ENDS.try_with(|c| *c) {
        Ok((outer, of_call)) if outer < own => (outer, of_call),
        _ => (own, limit),
    };
    let cut = ends + call_grace(limit);
    tokio::time::timeout_at(cut, CALL_ENDS.scope((ends, limit), call)).await.map_err(|_| {
        info!(limit = limit.as_secs_f64(), write, "an agent's tool call didn't end in time");
        CloudRefused::Unreachable(no_answer(limit, write)).to_string()
    })
}

/// Why a call to control's platform routes didn't happen
/// ([`Control::cloud`]).
#[derive(Debug, Clone, PartialEq)]
pub enum CloudRefused {
    /// This machine hasn't joined control.
    NotJoined,
    /// Control couldn't be reached.
    Unreachable(String),
    /// Control has no Cloud workspaces (it isn't set up for them).
    Off,
    /// Control takes only people on these routes: it's from before #1094.
    OldControl,
    /// What control said, and its reason code (a refusal's).
    Said { status: u16, said: String, reason: Option<String> },
    /// Control's platform is down for a maintenance window (M141), and it
    /// outlasted the call's patience.
    Maintenance,
}

/// A file control is sending ([`Control::cloud_file`]), read a chunk
/// at a time so it is never whole in memory, and refused once it passes
/// its `max`.
pub struct CloudFile {
    res: reqwest::Response,
    max: u64,
    read: u64,
}

impl CloudFile {
    /// Its next chunk: None at its end.
    pub async fn chunk(&mut self) -> Result<Option<axum::body::Bytes>, CloudRefused> {
        let Some(c) = self.res.chunk().await.map_err(|e| CloudRefused::Unreachable(format!("{e:#}")))? else {
            return Ok(None);
        };
        self.read += c.len() as u64;
        if self.read > self.max {
            return Err(Self::too_big(self.res.status().as_u16(), &format!("over {}", self.max), self.max));
        }
        Ok(Some(c))
    }

    fn too_big(status: u16, size: &str, max: u64) -> CloudRefused {
        CloudRefused::Said {
            status,
            said: format!("the file is {size} bytes: at most {max} can be saved here"),
            reason: None,
        }
    }
}

/// What a refused call says: control's own `error` when its body is JSON
/// with one. Failing that, a 400 or 422 carries the text control's JSON
/// extractor answers with (which field, and why), on one line and cut;
/// any other refusal is the bare status, which callers match on.
fn refusal_said(status: u16, v: &serde_json::Value, body: &[u8]) -> String {
    if let Some(said) = v["error"].as_str() {
        return said.to_owned();
    }
    if matches!(status, 400 | 422) && v.is_null() {
        let text = String::from_utf8_lossy(body).split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            return format!("control answered {status}: {}", text.chars().take(300).collect::<String>());
        }
    }
    format!("control answered {status}")
}

/// The plain-ASCII name in a `Content-Disposition` (`filename="…"`), as
/// control writes it for a chat file: None without one.
fn disposition_name(v: &str) -> Option<String> {
    let at = v.find("filename=\"")? + "filename=\"".len();
    let name = &v[at..at + v[at..].find('"')?];
    (!name.is_empty()).then(|| name.to_owned())
}

impl std::fmt::Display for CloudRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CloudRefused::NotJoined => f.write_str(
                "this machine hasn't joined Arugula cloud, where Cloud workspaces live: ask your person to join it (Getting started on the web page, or `arugulad join`)",
            ),
            CloudRefused::Unreachable(e) => write!(f, "can't reach Arugula cloud: {e}"),
            CloudRefused::Off => f.write_str("Arugula cloud has no Cloud workspaces (it isn't set up for them)"),
            CloudRefused::OldControl => f.write_str(
                "Arugula cloud doesn't let machines drive Cloud workspaces yet (it's older than this machine's Arugula); use control's web page",
            ),
            CloudRefused::Said { said, .. } => write!(f, "control says: {said}"),
            CloudRefused::Maintenance => f.write_str(maintenance::MAINTENANCE_SAID),
        }
    }
}

// ---------------------------------------------------------------- join

/// What control said, as a sentence: its `{"error": …}` if it sent one.
async fn control_said(res: reqwest::Response) -> String {
    let status = res.status().as_u16();
    said(status, &res.bytes().await.unwrap_or_default())
}

/// [`control_said`], from an answer already read.
fn said(status: u16, body: &[u8]) -> String {
    match serde_json::from_slice::<serde_json::Value>(body).ok().and_then(|v| v["error"].as_str().map(str::to_owned)) {
        Some(e) => format!("control says: {e}"),
        None => format!(
            "control answered {}",
            reqwest::StatusCode::from_u16(status).map_or(status.to_string(), |s| s.to_string())
        ),
    }
}

/// Control said this machine's key was removed from its account (410
/// Gone, #330): someone removed it from a browser. A removed key never
/// counts again, so a new one joins; the old one is kept aside (see
/// [`retire`]). `GET /api/setup` shows this as `control.removed`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Removed {
    /// What control said, in words.
    pub said: String,
    /// When it was removed (ms since the epoch), and on which device, as
    /// control tells the key's holder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// The removed key's fingerprint, and where it's kept now.
    pub old_key: String,
    pub kept: String,
    /// The new key's fingerprint.
    pub new_key: String,
    /// The account it was in (its id, as [`Approved::is_account`] takes
    /// one on control's word), to rejoin it without asking the person to
    /// check its fingerprint again.
    #[serde(skip)]
    pub root: Option<String>,
}

impl std::fmt::Display for Removed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "control says: {}", self.said)
    }
}

impl std::error::Error for Removed {}

/// Control's 410: the key was removed, and when and by whom if it says.
async fn removed_answer(res: reqwest::Response) -> Removed {
    let v: wire::RemovedAnswer = res.json().await.unwrap_or_default();
    Removed {
        said: v.error.unwrap_or_else(|| "this key was removed from its account".to_owned()),
        at: v.removed.as_ref().map(|r| r.at),
        by: v.removed.and_then(|r| r.by),
        ..Default::default()
    }
}

/// Set a removed key aside (`daemon.key.removed-<ms>`) with the
/// enrollment it had (`control.json.removed-<ms>`), never deleting them,
/// so the next join makes a new key.
fn retire(state_dir: &Path, r: &mut Removed) -> anyhow::Result<()> {
    let ms = now_ms();
    let key = state_dir.join(KEY_FILE);
    if let Ok(k) = DeviceKeys::load(&key) {
        r.old_key = fingerprint(&k.id());
    }
    if let Ok(Some(s)) = read_saved(state_dir) {
        r.root = Some(s.cert.account).filter(|a| !a.is_empty());
    }
    let kept = state_dir.join(format!("{KEY_FILE}.removed-{ms}"));
    std::fs::rename(&key, &kept).with_context(|| format!("setting {} aside", key.display()))?;
    if state_dir.join(FILE).exists() {
        // The running daemon's log says why it went (#325).
        note_left(state_dir, "setting aside a key control said was removed (#330)");
        std::fs::rename(state_dir.join(FILE), state_dir.join(format!("{FILE}.removed-{ms}")))?;
    }
    r.kept = kept.display().to_string();
    warn!(
        old_key = r.old_key,
        kept = r.kept,
        said = r.said,
        "this machine's key was removed; set it aside for a new one"
    );
    Ok(())
}

/// Who a subscription is for when control vouches for it (aru-141): the
/// person a machine token with `role` would let in (`e2e::token_grant`),
/// `owns` as there. Remote input off doesn't change it: being told isn't
/// typing.
fn role_principal(
    role: arugula_control_wire::machine_token::TokenRole,
    account: &str,
    hosted: bool,
    owns: bool,
) -> Principal {
    use arugula_control_wire::machine_token::TokenRole;
    match role {
        TokenRole::Owner if owns => Principal::Owner,
        TokenRole::Owner => Principal::User { id: format!("account:{account}"), name: String::new(), pic: None },
        TokenRole::Editor if hosted => Principal::Owner,
        TokenRole::Editor | TokenRole::Viewer | TokenRole::Guest | TokenRole::Agents | TokenRole::Drives => {
            Principal::User { id: format!("account:{account}"), name: String::new(), pic: None }
        }
    }
}

/// Why control refuses this machine's signature, if it does: what it said
/// ("this machine's account was deleted", or that it left or was
/// revoked). `None` when control still knows it, or can't be asked.
/// Joined on control's word, it asks for the push subscriptions, as its
/// refreshes do, not the certificates it has no root for.
async fn forgotten(s: &Saved, keys: &DeviceKeys) -> Option<Forgot> {
    let http = control_http().timeout(Duration::from_secs(10)).build().ok()?;
    let path = if s.by_control().is_some() { wire::PUSH_SUBS } else { wire::TRUST };
    let res =
        http.get(format!("{}{path}", s.url)).header(AUTH, auth_header(keys, "GET", path, b"")).send().await.ok()?;
    if res.status() == reqwest::StatusCode::GONE {
        return Some(Forgot::Removed);
    }
    if res.status() != reqwest::StatusCode::UNAUTHORIZED {
        return None;
    }
    let said = control_said(res).await;
    let said = said.strip_prefix("control says: ").map(str::to_owned).unwrap_or(said);
    // Not a clock that's off or a replayed signature: control has no such machine.
    (said.contains("account was deleted") || said.contains("not an enrolled daemon")).then_some(Forgot::Said(said))
}

/// Why control doesn't know a saved enrollment any more.
enum Forgot {
    /// Its key was removed (#330): a new key joins again.
    Removed,
    /// What control said (its account was deleted, or it left).
    Said(String),
}

/// Who a saved enrollment belongs to, in words.
fn whose(s: &Saved) -> String {
    match s.team_name() {
        Some(t) => format!("the team {t}"),
        None if !s.login.is_empty() => format!("{}'s account", s.login),
        None => "an account".into(),
    }
}

/// Joining again while in: what to do instead (#551). One machine is in
/// one place at a time, and `arugulad leave` takes it off control until
/// it's approved again, so that's the last thing to try, not the first.
fn already_in(s: &Saved, team: Option<&str>) -> String {
    let here = format!("this machine is already in {} on {}", whose(s), s.url);
    let move_it = "use Team … beside it in Devices and machines… (the account menu)";
    let leave = "`arugulad leave`, then join again, also moves it, but takes it off control until it's approved again";
    match team {
        Some(t) if s.team_id().as_deref() == Some(t) => format!("{here}. {}", not_your_account(s)),
        Some(t) => {
            // Its name, if a session here was shared with it; else its id.
            let asked = s
                .shared_teams
                .get(t)
                .map_or_else(|| format!("the team {t}"), |x| format!("the team {}", x.roster.name));
            format!(
                "{here}, and a machine is in one team at a time. To work with {asked} and keep this machine where it is, share a session with that team (Share session…, in the session menu). To move it there, {move_it}. {leave}."
            )
        }
        None => format!("{here}. {} To move it, {move_it}. {leave}.", not_your_account(s)),
    }
}

/// A machine's place isn't its user's (#1825): whoever added it put it in
/// their account or one of their teams, and nothing at the machine says
/// whose account runs `arugulad join` here, so control never adds that
/// one to the team. Say who can let them in.
fn not_your_account(s: &Saved) -> String {
    let who = if s.login.is_empty() { None } else { Some(s.login.as_str()) };
    match s.team_name() {
        Some(t) => format!(
            "That puts the machine in {t}, not your account: if {t} isn't in the app when you sign in, ask one of its owners{} for an invite link to it.",
            who.map_or_else(String::new, |w| format!(" ({w} added this machine)"))
        ),
        None => match who {
            Some(w) => format!(
                "If you aren't {w}, sign in to the app as {w} to reach it, or ask {w} to share a session with you."
            ),
            None => "If it isn't your account, ask whoever added it to share a session with you.".into(),
        },
    }
}

/// `<state>/join.lock`: one join at a time per machine (#329). The CLI's
/// `arugulad join` and Getting started's button (the running daemon)
/// would otherwise ask control for the same code, and the second would
/// take it over from the first.
pub const JOIN_LOCK: &str = "join.lock";

/// What `join.lock` says: who holds it, and the code once there is one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinLockInfo {
    pid: u32,
    /// "`arugulad join`" or "Getting started".
    pub by: String,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub approve: Option<String>,
    /// When it stops counting (ms since the epoch): the code's expiry, or
    /// a short while to ask for one.
    pub expires_ms: u64,
}

impl JoinLockInfo {
    /// Held by this process.
    pub fn mine(&self) -> bool {
        self.pid == std::process::id()
    }
}

/// A held `join.lock`, removed when dropped.
pub struct JoinLock {
    path: PathBuf,
    info: JoinLockInfo,
}

impl JoinLock {
    /// Take the lock, or say which join holds it. One whose process is
    /// gone (a CLI stopped with Ctrl-C) or whose time is up doesn't count.
    fn take(state_dir: &Path, by: &str) -> anyhow::Result<Self> {
        use std::io::Write;
        let path = state_dir.join(JOIN_LOCK);
        let info = JoinLockInfo {
            pid: std::process::id(),
            by: by.to_owned(),
            code: None,
            approve: None,
            expires_ms: now_ms() + 2 * 60 * 1000,
        };
        std::fs::create_dir_all(state_dir)?;
        for _ in 0..2 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    f.write_all(&serde_json::to_vec(&info)?)?;
                    return Ok(Self { path, info });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let held = Self::held(state_dir);
                    if let Some(h) = held {
                        let mins = h.expires_ms.saturating_sub(now_ms()).div_ceil(60_000);
                        match (&h.code, &h.approve) {
                            (Some(code), Some(at)) => bail!(
                                "a join is waiting on this machine already ({}, code {code}): approve it at {at}, or wait for it to end (in {mins} min)",
                                h.by
                            ),
                            _ => bail!("{} is asking control to add this machine; try again in a moment", h.by),
                        }
                    }
                    let _ = std::fs::remove_file(&path);
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!("can't take {}", path.display())
    }

    /// The join holding the lock, if one does.
    pub fn held(state_dir: &Path) -> Option<JoinLockInfo> {
        let b = std::fs::read(state_dir.join(JOIN_LOCK)).ok()?;
        let h: JoinLockInfo = serde_json::from_slice(&b).ok()?;
        (h.expires_ms > now_ms() && crate::procinfo::alive(h.pid)).then_some(h)
    }

    /// Say which code it's waiting on, for the other way in to point at.
    fn waiting(&mut self, code: &str, approve: &str, expires_ms: u64) {
        self.info.code = Some(code.to_owned());
        self.info.approve = Some(approve.to_owned());
        self.info.expires_ms = expires_ms;
        if let Ok(b) = serde_json::to_vec(&self.info) {
            let _ = crate::store::write_atomic(&self.path, &b);
        }
    }
}

impl Drop for JoinLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A join control has started: the code someone approves, and what
/// [`join_finish`] needs to wait for it.
pub struct JoinPending {
    pub url: String,
    pub code: String,
    /// The join secret in the link after the code (#760), when control
    /// passes its MAC on; never sent to control.
    secret: Option<String>,
    /// Control passes a one-click Add's MAC on too, and refuses an Add
    /// without it (`wire::JOIN_SECRET_ONE_CLICK`): then this machine takes
    /// none without it either.
    one_click_proof: bool,
    state_dir: PathBuf,
    pub expires_in_secs: u64,
    /// The team `--team` named, by name.
    pub team_name: Option<String>,
    /// Control said the old key was removed, so this join has a new one.
    pub renewed: Option<Removed>,
    poll: String,
    ask: Cert,
    http: reqwest::Client,
    /// Held until the join ends (#329).
    _lock: JoinLock,
}

impl JoinPending {
    /// Where a signed-in device approves it: the whole code in the
    /// fragment.
    pub fn approve_url(&self) -> String {
        format!("{}/#join={}", self.url, self.whole_code())
    }

    /// The code to type where the link can't be opened: with the secret,
    /// `CODE.SECRET`, which the page splits.
    pub fn whole_code(&self) -> String {
        match &self.secret {
            Some(s) => format!("{}.{s}", self.code),
            None => self.code.clone(),
        }
    }

    /// The link carries a secret: nothing to compare after the approval.
    pub fn has_secret(&self) -> bool {
        self.secret.is_some()
    }
}

/// How the account control approved this machine into was checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountCheck {
    /// The approving device's MAC under the join secret checks out (#760):
    /// it's the account that device is in.
    Proven,
    /// The link carried a secret, but the approval came with no MAC (a page
    /// that had only the code): the account is control's word.
    Missing,
    /// No secret was made (an older control): the person compares the
    /// account's fingerprint, as before.
    Unasked,
    /// A signed-in person added it with no device certificate (aru-141):
    /// control's word is what decides who reaches a machine now, and no
    /// root is pinned. When this machine made a secret, the Add answered it
    /// (`cert::one_click_mac`), so whoever added it had the whole link;
    /// `--account` still names the account it must be.
    Control,
}

/// A finished join: where this machine went, and who approved it.
#[derive(Clone)]
pub struct Joined {
    /// "the team X" or "your account".
    pub place: String,
    pub approver: String,
    /// The team asked for, when the approver kept it to their account.
    pub not_team: Option<String>,
    pub key: String,
    /// The account's fingerprint: its root device's id, in groups.
    pub account: String,
}

/// An approval that checks out against the account control sent, not yet
/// saved: control picks that account, so the person first checks its
/// fingerprint against the device they approved on ([`Approved::save`]).
pub struct Approved {
    saved: Saved,
    pub joined: Joined,
    /// How the account was checked, so far.
    pub check: AccountCheck,
    /// Added in one click (aru-141): the account's root device, if control
    /// named one, for `--account` to compare as well as the account's id.
    control_root: Option<String>,
}

/// Turned down here: ask control to drop the machine again (best effort),
/// and remove the key, so the next join starts over with a new one (and a
/// new code).
async fn drop_key(url: &str, state_dir: &Path) {
    let key = state_dir.join(KEY_FILE);
    if let Ok(keys) = DeviceKeys::load(&key) {
        let path = wire::LEAVE;
        let http = crate::roots::client();
        let _ = http
            .post(format!("{url}{path}"))
            .header(AUTH, auth_header(&keys, "POST", path, b""))
            .timeout(Duration::from_secs(10))
            .send()
            .await;
    }
    let _ = std::fs::remove_file(key);
}

/// Which join secrets' MACs control passes on (#760): 0 none, 1 a device
/// approval's, from [`wire::JOIN_SECRET_ONE_CLICK`] a one-click Add's too.
async fn secret_version(http: &reqwest::Client, url: &str) -> u64 {
    let Ok(r) = http.get(format!("{url}{}", wire::CONTROL_JSON)).send().await else { return 0 };
    let about: wire::ControlJoinSecret = r.json().await.unwrap_or_default();
    about.join_secret
}

impl Approved {
    /// Whether `typed` is this account's fingerprint (any case, with or
    /// without the dashes).
    ///
    /// Added in one click (aru-141), there's no root pinned: the account
    /// control named is checked instead, by its id or its root device's.
    pub fn is_account(&self, typed: &str) -> bool {
        match self.saved.trust() {
            Some(t) => same_fingerprint(&t.root, typed),
            None => {
                same_fingerprint(&self.saved.cert.account, typed)
                    || self.control_root.as_deref().is_some_and(|r| same_fingerprint(r, typed))
            }
        }
    }

    /// Pin the account and save `control.json` (a running daemon picks it
    /// up).
    pub fn save(self, state_dir: &Path) -> anyhow::Result<Joined> {
        remote_input_as_joined(state_dir)?;
        write_saved(state_dir, &self.saved)?;
        Ok(self.joined)
    }

    /// Turned down here: ask control to drop the machine again (best
    /// effort), and start over with a new key, so a later join isn't held
    /// up by this approval.
    pub async fn refuse(self, state_dir: &Path) {
        drop_key(&self.saved.url, state_dir).await;
    }
}

/// Whether people may type here through control, as a join nobody
/// answered lands: off, for the account's own machine as for a team's,
/// until the owner turns it on here (Arugula #2320,
/// [`arugula_proto::sharing::joined_sets`]). Written before `control.json`,
/// so nobody reaches the machine through control before it's off.
fn remote_input_as_joined(state_dir: &Path) -> anyhow::Result<()> {
    use arugula_proto::sharing;
    if let Some(on) = sharing::joined_sets(sharing::remote_input_said(state_dir)) {
        sharing::set_remote_input(state_dir, on).with_context(|| format!("couldn't write {}", sharing::FILE))?;
    }
    Ok(())
}

/// `typed` names the device `id`: its hex digits, ignoring case, spaces and
/// dashes.
pub fn same_fingerprint(id: &str, typed: &str) -> bool {
    let typed: String =
        typed.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| c.to_ascii_lowercase()).collect();
    !id.is_empty() && typed == id
}

/// A fingerprint as `--account` takes it: 16 hex digits, dashes optional.
pub fn parse_fingerprint(typed: &str) -> anyhow::Result<String> {
    let id: String = typed.chars().filter(|c| *c != '-').map(|c| c.to_ascii_lowercase()).collect();
    if id.len() != 16 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("an account fingerprint is 16 hex digits, like 1a2b-3c4d-5e6f-7a8b");
    }
    Ok(id)
}

/// Ask control to add this machine: the code to approve. The person
/// approving picks their account or a team they own; `team` picks one
/// ahead.
pub async fn join_start(
    url: &str,
    name: &str,
    team: Option<&str>,
    state_dir: &Path,
    by: &str,
) -> anyhow::Result<JoinPending> {
    let url = join_url(url)?;
    let mut keys = DeviceKeys::load_or_create(&state_dir.join(KEY_FILE))?;
    if let Some(s) = read_saved(state_dir)? {
        // Control may have forgotten it (its account deleted, or it was
        // removed): say so, rather than that it's still in (#208). Removed
        // (#330), it asks below with the old key, to hear when and by whom.
        match forgotten(&s, &keys).await {
            Some(Forgot::Removed) => {}
            Some(Forgot::Said(why)) => bail!(
                "this machine was in {} on {}, but control doesn't know it any more ({why}); run `arugulad leave` to forget that here, then join again",
                whose(&s),
                s.url
            ),
            None => bail!("{}", already_in(&s, team)),
        }
    }
    // One join at a time on this machine (#329).
    let lock = JoinLock::take(state_dir, by)?;
    let http = control_http().timeout(Duration::from_secs(20)).build()?;
    // A secret in the link (#760), when this daemon takes them and control
    // passes the MAC on.
    let mut feats = features();
    let version = if has_feature(&feats, cert::JOIN_SECRET) { secret_version(&http, &url).await } else { 0 };
    let secret = (version >= 1).then(cert::join_secret);
    if secret.is_none() {
        feats = feats.split(',').filter(|f| *f != cert::JOIN_SECRET).collect::<Vec<_>>().join(",");
    }
    let mut renewed: Option<Removed> = None;
    let (res, ask) = loop {
        let ask = Cert { account: String::new(), ..Cert::new(&keys, "", Kind::Daemon, name) };
        // That this is the key's holder asking, not someone with its certificate.
        let ms = now_ms();
        let proof = wire::JoinProof {
            ms,
            sig: hex::encode(keys.signature(arugula_e2e::cert::join_proof_body(&ask, ms).as_bytes())),
        };
        let res = http
            .post(format!("{url}{}", wire::JOIN))
            .json(&wire::JoinRequest {
                cert: ask.clone(),
                urls: vec![],
                team: team.map(str::to_owned),
                features: feats.clone(),
                proof: Some(proof),
            })
            .send()
            .await
            .with_context(|| format!("can't reach control at {url}"))?;
        // This key was removed from its account (#330): it never counts
        // again, so set it aside and ask once more with a new one.
        if res.status() == reqwest::StatusCode::GONE && renewed.is_none() {
            let mut r = removed_answer(res).await;
            retire(state_dir, &mut r)?;
            keys = DeviceKeys::load_or_create(&state_dir.join(KEY_FILE))?;
            r.new_key = fingerprint(&keys.id());
            renewed = Some(r);
            continue;
        }
        break (res, ask);
    };
    if res.status() == reqwest::StatusCode::NOT_FOUND
        && let Some(t) = team
    {
        bail!("control has no team {t}; copy the command from the team's page (Teams, in the session menu)");
    }
    if !res.status().is_success() {
        bail!("{}", control_said(res).await);
    }
    let started: wire::JoinStarted = res.json().await?;
    debug_assert_eq!(started.code, join_code(&ask));
    let mut p = JoinPending {
        url,
        code: started.code,
        one_click_proof: secret.is_some() && version >= wire::JOIN_SECRET_ONE_CLICK,
        secret,
        state_dir: state_dir.to_owned(),
        expires_in_secs: started.expires_in_secs,
        team_name: started.team_name,
        renewed,
        poll: started.poll,
        ask,
        http,
        _lock: lock,
    };
    let expires_ms = now_ms() + p.expires_in_secs * 1000;
    let (whole, at) = (p.whole_code(), p.approve_url());
    p._lock.waiting(&whole, &at, expires_ms);
    Ok(p)
}

/// Wait for someone to approve it and check the approval and the team the
/// approving device chose, and the MAC under the join secret if there is
/// one ([`AccountCheck`]): a wrong one refuses here and drops the key.
/// Nothing is saved until [`Approved::save`].
pub async fn join_finish(p: JoinPending) -> anyhow::Result<Approved> {
    let JoinPending {
        url,
        code,
        secret,
        one_click_proof,
        state_dir,
        expires_in_secs,
        team_name,
        poll,
        ask,
        http,
        _lock,
        ..
    } = p;
    let mins = expires_in_secs / 60;
    let deadline = std::time::Instant::now() + Duration::from_secs(expires_in_secs);
    let got = loop {
        if std::time::Instant::now() > deadline {
            bail!("nobody added it in {mins} minutes; ask again for a new code");
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        let res = http.get(format!("{url}{}", wire::JoinPoll::path(&code, &poll))).send().await;
        let Ok(res) = res else { continue };
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            bail!("the code expired; ask again for a new one");
        }
        if !res.status().is_success() {
            bail!("{}", control_said(res).await);
        }
        let Ok(p) = res.json::<wire::JoinPoll>().await else { continue };
        if let Some(on) = p.rejected {
            bail!("turned down on {on}; ask again to try again");
        }
        if p.approved {
            break p;
        }
    };
    // Added by a signed-in person (aru-141): saved on control's word, with
    // no root to pin. A machine that made a secret takes it only with the
    // Add's answer to it, which only the whole link makes: the code alone
    // isn't enough to add it. One guess per code, as below. The secret is
    // the machine's own, not a device key: these MACs stay after device
    // keys went (Arugula #2334), so control can't add the machine to an
    // account of its own.
    if let Some(j) = &got.joined {
        if let (true, Some(s)) = (one_click_proof, &secret) {
            let answered = got.mac.as_deref().is_some_and(|mac| cert::one_click_mac_ok(s, &j.account, &ask, mac));
            if !answered {
                drop_key(&url, &state_dir).await;
                bail!("{}", if got.mac.is_none() { ONE_CLICK_NO_PROOF } else { ONE_CLICK_WRONG_PROOF });
            }
        }
        let (saved, joined) = saved_by_control(&url, &ask, j)?;
        return Ok(Approved { saved, joined, check: AccountCheck::Control, control_root: j.root.clone() });
    }
    // Approved by a device: since device keys went (Arugula #2308) it's
    // saved on control's word too, pinning no root, the account and team
    // as control's answer has them. The join secret's MAC still says the
    // approval came from a page that had the whole link.
    let (cert, trust) = got.cert.zip(got.trust).context("control approved it but sent no certificate")?;
    if !cert.same_request(&ask) {
        bail!("control sent back a certificate for a different key; not joining");
    }
    if cert.account != trust.account || cert.account.is_empty() {
        bail!("control approved this machine into no account, or into two; not joining");
    }
    let check = match (&secret, &got.mac) {
        (None, _) => AccountCheck::Unasked,
        (Some(_), None) => AccountCheck::Missing,
        (Some(s), Some(mac)) if cert::join_mac_ok(s, &trust, &cert, mac) => AccountCheck::Proven,
        (Some(_), Some(_)) => {
            drop_key(&url, &state_dir).await;
            bail!(
                "the approval doesn't match the secret in this machine's link: the code was mistyped, or control changed the account it's approved into. Not joining; this machine made a new key, so ask again for a new code"
            );
        }
    };
    let team = got.team.as_ref().map(|t| wire::JoinedTeam { id: t.team.clone(), name: t.name.clone() });
    let saved = Saved {
        url: url.clone(),
        root: Root::Control(ByControl::new(now_ms(), team)),
        cert: Cert { account: trust.account.clone(), ..ask.clone() },
        certs: vec![],
        revocations: vec![],
        kind: match &got.team {
            Some(t) => MachineKind::Team(InTeam::new(TeamPin {
                team: t.team.clone(),
                founder: t.founder.clone(),
                founder_root: t.founder_root.clone(),
            })),
            None => MachineKind::Personal,
        },
        peers: Default::default(),
        shared_teams: Default::default(),
        held_teams: Default::default(),
        held_peers: Default::default(),
        login: String::new(),
        moved_at: 0,
    };
    let joined = Joined {
        place: match &got.team {
            Some(t) => format!("the team {}", t.name),
            None => "your account".into(),
        },
        // Its name, for the log: nothing is checked by it.
        approver: got.certs.iter().find(|c| c.device == cert.approver).map(|c| c.name.clone()).unwrap_or_default(),
        not_team: team_name.filter(|_| got.team.is_none()),
        key: fingerprint(&cert.device),
        account: fingerprint(&trust.root),
    };
    Ok(Approved { saved, joined, check, control_root: Some(trust.root.clone()) })
}

/// A one-click Add with no answer to this machine's secret.
const ONE_CLICK_NO_PROOF: &str = "the machine was added without the secret in its link (from the code alone, without the part after the dot?); not joining. This machine made a new key: run join again, and open the whole link it prints in a browser that's signed in";

/// A one-click Add whose answer to this machine's secret is wrong.
const ONE_CLICK_WRONG_PROOF: &str = "the Add doesn't match the secret in this machine's link: the code was mistyped, or it was added to another account than the one that answered. Not joining; this machine made a new key, so run join again for a new link";

/// A join on control's word (aru-141): what to save for `j`, the answer
/// to `ask` (this machine's unsigned certificate), and what to say. No
/// root is pinned; the owner is the account control names.
fn saved_by_control(url: &str, ask: &Cert, j: &wire::Joined) -> anyhow::Result<(Saved, Joined)> {
    // Machine tokens name this key's id; a machine control knows by
    // another wouldn't be reachable.
    if j.machine != ask.device {
        bail!("control added a machine ({}) that isn't this one ({}); not joining", j.machine, ask.device);
    }
    if j.account.is_empty() {
        bail!("control added this machine to no account; not joining");
    }
    let saved = Saved {
        url: url.to_owned(),
        root: Root::Control(ByControl::new(now_ms(), j.team.clone())),
        cert: Cert { account: j.account.clone(), ..ask.clone() },
        certs: vec![],
        revocations: vec![],
        kind: MachineKind::Personal,
        peers: Default::default(),
        shared_teams: Default::default(),
        held_teams: Default::default(),
        held_peers: Default::default(),
        login: j.login.clone(),
        moved_at: 0,
    };
    let joined = Joined {
        place: match &j.team {
            Some(t) => format!("the team {}", t.name),
            None if !j.login.is_empty() => format!("{}'s account", j.login),
            None => "your account".into(),
        },
        approver: String::new(),
        not_team: None,
        key: fingerprint(&ask.device),
        account: if j.login.is_empty() { j.account.clone() } else { j.login.clone() },
    };
    Ok((saved, joined))
}

/// Control's URL as a join takes it: https, or http to a private address
/// for testing; without a trailing slash.
fn join_url(url: &str) -> anyhow::Result<String> {
    let url = url.trim_end_matches('/').to_owned();
    if !url.starts_with("https://") && !private_http(&url) {
        bail!("control's URL must be https:// (or http on loopback or a private network, for testing)");
    }
    Ok(url)
}

/// `arugulad join URL --token ajt_…` (aru-141): join at once with a join
/// token a signed-in person made, with no code and no browser, and save
/// the join on control's word ([`Root::Control`]). A used, expired or
/// unknown token is refused, and nothing is saved.
pub async fn join_token(url: &str, name: &str, token: &str, state_dir: &Path) -> anyhow::Result<Joined> {
    let url = join_url(url)?;
    let token = token.trim();
    if token.is_empty() {
        bail!("the join token is empty");
    }
    let keys = DeviceKeys::load_or_create(&state_dir.join(KEY_FILE))?;
    if let Some(s) = read_saved(state_dir)? {
        match forgotten(&s, &keys).await {
            Some(Forgot::Removed) => bail!(
                "this machine's key was removed from {} on {}; run `arugulad leave` to forget that here, then join again",
                whose(&s),
                s.url
            ),
            Some(Forgot::Said(why)) => bail!(
                "this machine was in {} on {}, but control doesn't know it any more ({why}); run `arugulad leave` to forget that here, then join again",
                whose(&s),
                s.url
            ),
            None => bail!("{}", already_in(&s, None)),
        }
    }
    let _lock = JoinLock::take(state_dir, "`arugulad join --token`")?;
    let http = control_http().timeout(Duration::from_secs(20)).build()?;
    let ask = Cert { account: String::new(), ..Cert::new(&keys, "", Kind::Daemon, name) };
    let ms = now_ms();
    let proof = wire::JoinProof { ms, sig: hex::encode(keys.signature(cert::join_proof_body(&ask, ms).as_bytes())) };
    let feats = features().split(',').filter(|f| *f != cert::JOIN_SECRET).collect::<Vec<_>>().join(",");
    let res = http
        .post(format!("{url}{}", wire::JOIN_TOKEN))
        .json(&wire::TokenJoinRequest {
            cert: ask.clone(),
            proof,
            join_token: token.to_owned(),
            urls: vec![],
            features: feats,
        })
        .send()
        .await
        .with_context(|| format!("can't reach control at {url}"))?;
    if res.status() == reqwest::StatusCode::GONE {
        bail!(
            "{}: the join token was used already, has expired, or isn't one this control made; make a new one",
            control_said(res).await
        );
    }
    if !res.status().is_success() {
        bail!("{}", control_said(res).await);
    }
    let j: wire::Joined = res.json().await.context("control's answer to the join token")?;
    let (saved, joined) = saved_by_control(&url, &ask, &j)?;
    remote_input_as_joined(state_dir)?;
    write_saved(state_dir, &saved)?;
    Ok(joined)
}

/// `arugulad join URL [--team ID] [--account FINGERPRINT]`: ask, show
/// the code, wait, check the account with the person, pin, save.
pub async fn join(
    url: &str,
    name: &str,
    team: Option<&str>,
    account: Option<&str>,
    state_dir: &Path,
) -> anyhow::Result<()> {
    let account = account.map(parse_fingerprint).transpose()?;
    let p = join_start(url, name, team, state_dir, "`arugulad join`").await?;
    if let Some(r) = &p.renewed {
        println!();
        println!("  Control says {}.", r.said);
        println!("  So this machine made a new key ({}) and asks to join with it.", r.new_key);
        println!("  The old key ({}) is kept at {}.", r.old_key, r.kept);
    }
    let rejoining = p.renewed.as_ref().and_then(|r| r.root.clone());
    let to = match &p.team_name {
        Some(t) => format!("the team {t}"),
        None => "your account".into(),
    };
    println!();
    println!("  To add this machine ({name}) to {to}, open");
    println!();
    println!("    {}", p.approve_url());
    println!();
    if p.has_secret() {
        // #760: the link carries a secret; nothing to check by eye.
        println!("  in a browser that's signed in to Arugula cloud, and click Add there.");
        println!("  Or sign in at {} and type the whole code, {}.", p.url, p.whole_code());
    } else {
        println!("  in a browser that's signed in, and check the code there is {}.", p.code);
        println!("  Or sign in at {} and type the code.", p.url);
    }
    if team.is_none() {
        println!("  Whoever adds it picks their account or one of their teams (--team ID picks one ahead).");
    }
    println!();
    println!("  Waiting for you to click Add (the code lasts {} minutes)…", p.expires_in_secs / 60);
    let url = p.url.clone();
    let a = join_finish(p).await?;
    let fp = a.joined.account.clone();
    let checked = match &account {
        // Added by a signed-in person (aru-141): no root to compare, but
        // `--account` names the account it must be.
        Some(want) if a.check == AccountCheck::Control && !a.is_account(want) => Err(anyhow::anyhow!(
            "control added this machine to {}, not the account {}; not joining. Add it from that account, or join with a token made there (`arugulad join --token`)",
            a.joined.place,
            fingerprint(want)
        )),
        _ if a.check == AccountCheck::Control => Ok(()),
        Some(want) if !a.is_account(want) => Err(anyhow::anyhow!(
            "control approved this machine into the account {fp}, not {}; not joining",
            fingerprint(want)
        )),
        Some(_) => Ok(()),
        // The approving device's MAC under the link's secret (#760).
        None if a.check == AccountCheck::Proven => Ok(()),
        // Back into the account it was removed from (#330): the person
        // checked that one's fingerprint when it first joined.
        None if rejoining.as_deref().is_some_and(|root| a.is_account(root)) => Ok(()),
        None if a.check == AccountCheck::Missing => Err(anyhow::anyhow!(
            "the approval came without the approving device's answer to this machine's secret (was it approved from the code alone, without the part after the dot?), so control's word is all there is for the account; not joining. Open the whole link, or type the whole code, or pass --account with the fingerprint your device shows"
        )),
        None => confirm_account(&a),
    };
    if let Err(e) = checked {
        a.refuse(state_dir).await;
        return Err(e);
    }
    let by_control = a.check == AccountCheck::Control;
    let j = a.save(state_dir)?;
    println!();
    if by_control {
        println!("  Joined. This machine is in {}.", j.place);
        println!("  Its key is {}.", j.key);
    } else {
        println!("  Joined. This machine is in {}, approved on \"{}\".", j.place, j.approver);
        if let Some(t) = &j.not_team {
            println!("  (Not the team {t}: the approver kept it to their account.)");
        }
        println!("  Its key is {}; the account is {}.", j.key, j.account);
    }
    println!("  Open {url}; it's in the host menu.");
    Ok(())
}

/// `arugulad join URL --token ajt_…` (aru-141), for the person: join, and
/// say where it went.
pub async fn join_with_token(url: &str, name: &str, token: &str, state_dir: &Path) -> anyhow::Result<()> {
    let j = join_token(url, name, token, state_dir).await?;
    let url = url.trim_end_matches('/');
    println!();
    println!("  Joined. This machine ({name}) is in {}.", j.place);
    println!("  Its key is {}.", j.key);
    println!("  Open {url}; it's in the host menu.");
    Ok(())
}

/// Ask the person whether the account control sent is theirs: its
/// fingerprint here against the one on the device they approved on.
fn confirm_account(a: &Approved) -> anyhow::Result<()> {
    use std::io::{BufRead, Write};
    println!();
    println!("  Approved on \"{}\". Before this machine trusts it, check the account:", a.joined.approver);
    println!();
    println!("    {}", a.joined.account);
    println!();
    println!("  The device you approved on shows its account's fingerprint when it approves,");
    println!("  and under Devices and machines… in the account menu.");
    print!("  Is it the same? [y/N, or type the fingerprint] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    let n = std::io::stdin().lock().read_line(&mut line)?;
    let said = line.trim();
    if n == 0 {
        bail!(
            "no answer, so not joining; to confirm without a prompt, pass --account with the fingerprint your device shows"
        );
    }
    if matches!(said.to_ascii_lowercase().as_str(), "y" | "yes") || a.is_account(said) {
        return Ok(());
    }
    if parse_fingerprint(said).is_ok() {
        bail!(
            "that's not the account control approved this machine into ({}); not joining. Don't add machines through this control.",
            a.joined.account
        );
    }
    bail!(
        "not joining. If the fingerprints differ, control isn't telling the truth about your account: don't add machines through it"
    )
}

/// `http://` to loopback or a private address: a test or lab control.
fn private_http(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    if u.scheme() != "http" {
        return false;
    }
    match u.host() {
        Some(url::Host::Domain(d)) => d == "localhost",
        Some(url::Host::Ipv4(ip)) => {
            ip.is_loopback() || ip.is_private() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64)
        }
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// `arugulad leave`: tell control, forget it. `listen` is where this
/// machine is still reached locally.
pub async fn leave(state_dir: &Path, listen: &str) -> anyhow::Result<()> {
    // A file that doesn't load (#672) is still left: control is told at
    // the URL it names, if it names one and the key is there, and the
    // file goes either way.
    let (url, whose_it_is) = match read_saved(state_dir) {
        Ok(Some(s)) => (Some(s.url.clone()), whose(&s)),
        Ok(None) => bail!("this machine isn't joined to any control"),
        Err(e) => {
            println!("control.json doesn't load ({e:#}); leaving anyway.");
            let url = std::fs::read(state_dir.join(FILE))
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .and_then(|v| v["url"].as_str().map(|u| u.trim_end_matches('/').to_owned()));
            (url, "an enrollment that doesn't load".to_owned())
        }
    };
    match (&url, DeviceKeys::load(&state_dir.join(KEY_FILE))) {
        (Some(url), Ok(keys)) => {
            let path = wire::LEAVE;
            let http = crate::roots::client();
            let res =
                http.post(format!("{url}{path}")).header(AUTH, auth_header(&keys, "POST", path, b"")).send().await;
            match res {
                Ok(r) if r.status().is_success() => println!("Left {url} ({whose_it_is})."),
                Ok(r) => println!("{} (leaving anyway)", control_said(r).await),
                Err(e) => println!("can't reach control ({e}); leaving anyway"),
            }
        }
        (None, _) => println!("can't tell control: control.json names no control; leaving anyway"),
        (Some(url), Err(e)) => println!("can't tell {url}: this machine's key doesn't load ({e:#}); leaving anyway"),
    }
    // The running daemon's log says it was this (#325), and it's no
    // longer "dropped": it left.
    note_left(state_dir, "arugulad leave");
    let _ = std::fs::remove_file(state_dir.join(DROPPED_FILE));
    std::fs::remove_file(state_dir.join(FILE))?;
    println!("Arugula keeps running here; reach it at http://{listen}.");
    match url {
        Some(url) => println!("Rejoin with `arugulad join {url}` (the approver picks their account or a team)."),
        None => println!("Rejoin with `arugulad join URL` (the approver picks their account or a team)."),
    }
    Ok(())
}

impl crate::mux::People for Control {
    fn is_team(&self) -> bool {
        Control::is_team(self)
    }

    fn owns_here(&self, account: &str) -> bool {
        Control::owns_here(self, account)
    }

    fn as_owner(&self) -> Vec<Principal> {
        Control::as_owner(self)
    }

    fn team_people(&self) -> Vec<Principal> {
        Control::team_people(self)
    }

    /// Known unless this machine is a team's and has no roster from it
    /// yet, or its enrollment can't be read.
    fn roster_known(&self) -> bool {
        match self.enrolled() {
            Some(e) => e.saved.team().is_none_or(|t| t.roster.is_some()),
            None => !self.unreadable.load(std::sync::atomic::Ordering::SeqCst),
        }
    }

    /// The members of this machine's team, and of teams sessions were
    /// shared with (with the team), kept out only because their team is
    /// locked: everyone but its owners.
    fn locked_out(&self) -> Vec<(String, Option<String>)> {
        let Some(e) = self.enrolled() else { return Vec::new() };
        let out_of = |r: &Roster, team: Option<&String>| -> Vec<(String, Option<String>)> {
            r.members
                .iter()
                .filter(|m| m.role != TeamRole::Owner)
                .map(|m| (format!("account:{}", m.account), team.cloned()))
                .collect()
        };
        let mut out = Vec::new();
        if let Some(t) = e.saved.team().filter(|t| t.locked)
            && let Some(r) = &t.roster
        {
            out.extend(out_of(r, None));
        }
        for (team, t) in e.saved.shared_teams.iter().filter(|(_, t)| t.locked) {
            out.extend(out_of(&t.roster, Some(team)));
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::refusal_said;

    #[test]
    fn a_refusal_without_json_says_its_text_for_400_and_422_only() {
        let text = b"Failed to deserialize the JSON body into the target type: unknown field `standing`, expected one of `event`, `match`";
        let said = |status, body: &[u8]| refusal_said(status, &serde_json::from_slice(body).unwrap_or_default(), body);
        assert_eq!(said(422, text), format!("control answered 422: {}", String::from_utf8_lossy(text)),);
        // On one line, trimmed, and cut.
        assert_eq!(said(400, b"  one\n two\r\n  three \n"), "control answered 400: one two three");
        let long = said(422, "x".repeat(900).as_bytes());
        assert_eq!(long, format!("control answered 422: {}", "x".repeat(300)));
        // Control's own JSON words win.
        assert_eq!(said(422, br#"{"error":"no such board"}"#), "no such board");
        // Everything else is the bare form, body or not.
        assert_eq!(said(404, b"not found"), "control answered 404");
        assert_eq!(said(405, b"nope"), "control answered 405");
        assert_eq!(said(422, b""), "control answered 422");
        assert_eq!(said(422, b"  \n "), "control answered 422");
        assert_eq!(said(500, b"boom"), "control answered 500");
        // JSON without an `error` isn't text to show.
        assert_eq!(said(422, br#"{"x":1}"#), "control answered 422");
    }

    use arugula_e2e::{DeviceKeys, Kind};

    use super::*;

    /// A control from before credentials: a session's calls go as the
    /// machine's; a call's talker's never do (Arugula #2004).
    #[test]
    fn a_talker_is_never_sent_as_the_machine() {
        let session = Acting { character: "chr_1".into(), zone: "team:t".into(), session: "S".into(), call: None };
        assert!(matches!(old_control(&session), Ok(None)));
        let talker = Acting { session: "Chief of staff · call".into(), call: Some("iss_1".into()), ..session };
        assert!(matches!(old_control(&talker), Err(CloudRefused::Said { status: 404, .. })));
    }

    #[test]
    fn a_files_name_is_the_ascii_one_control_gave() {
        let v = "inline; filename=\"pasted 1.png\"; filename*=UTF-8''pasted%201.png";
        assert_eq!(disposition_name(v).as_deref(), Some("pasted 1.png"));
        assert_eq!(disposition_name("attachment"), None);
        assert_eq!(disposition_name("inline; filename=\"\""), None);
        assert_eq!(disposition_name("inline; filename=\"cut"), None);
    }

    /// #1028: a file that says no length is refused once it passes the
    /// most it may be, not read to its end first.
    #[tokio::test]
    async fn a_file_past_its_most_is_refused_as_it_comes() {
        let res = reqwest::Response::from(axum::http::Response::new(vec![1u8; 25]));
        let mut f = CloudFile { res, max: 10, read: 0 };
        let Err(CloudRefused::Said { said, .. }) = f.chunk().await else { panic!("not refused") };
        assert_eq!(said, "the file is over 10 bytes: at most 10 can be saved here");
        let res = reqwest::Response::from(axum::http::Response::new(vec![1u8; 10]));
        let mut f = CloudFile { res, max: 10, read: 0 };
        assert_eq!(f.chunk().await.ok().flatten().map(|c| c.len()), Some(10));
        assert!(matches!(f.chunk().await, Ok(None)));
    }

    fn device(account: &str, kind: Kind) -> (DeviceKeys, Cert) {
        let keys = DeviceKeys::generate();
        let mut cert = Cert::new(&keys, account, kind, "x");
        cert.sign_with(&keys);
        (keys, cert)
    }

    /// A daemon's `Control`, joined to the control at `url` (for
    /// telemetry's tests, M101).
    pub(crate) fn joined_at(dir: &Path, url: &str) -> Arc<Control> {
        let acl = Arc::new(Acl::open(dir));
        let c = Control::new(dir, vec![], String::new(), acl.clone(), false);
        c.install(Some(Enrolled::build(saved_for(url, "a"), Arc::new(DeviceKeys::generate()), &acl, false, false)));
        c
    }

    /// Opening a Doc asks control where Docs are viewed once, not each time
    /// (#1066); a refused call about a link makes the next one ask again.
    #[tokio::test]
    async fn where_docs_are_viewed_is_kept_and_forgotten_when_a_call_is_refused() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        let app = axum::Router::new()
            .route(
                "/control.json",
                axum::routing::get(move || {
                    h.fetch_add(1, Ordering::SeqCst);
                    async { axum::Json(serde_json::json!({ "doc_links": 1, "doc_viewer": "https://docs.test/" })) }
                }),
            )
            .route(
                "/api/doc-links/quota",
                axum::routing::get(|| async { (axum::http::StatusCode::NOT_FOUND, axum::Json(serde_json::json!({}))) }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        let dir = std::env::temp_dir().join(format!("arugula-docinfo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = joined_at(&dir, &url);
        for _ in 0..3 {
            assert_eq!(c.doc_viewer().await.unwrap(), "https://docs.test");
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1, "asked once");
        let (status, _) = c.doc_call("GET", "/api/doc-links/quota", vec![]).await.unwrap();
        assert_eq!(status, 404);
        assert_eq!(c.doc_viewer().await.unwrap(), "https://docs.test");
        assert_eq!(hits.load(Ordering::SeqCst), 2, "asked again after a refusal");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// M141: control's maintenance 503 is waited out, for any method, each
    /// try signed afresh; no other 503 is sent again; a call
    /// that doesn't wait says so calmly.
    #[tokio::test]
    async fn a_maintenance_window_is_waited_out() {
        use axum::{
            Json, Router,
            http::{HeaderMap, StatusCode, header},
            response::IntoResponse,
            routing::{get, post},
        };
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (hits, plain) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let nonces = Arc::new(std::sync::Mutex::new(std::collections::HashSet::new()));
        let (h, n) = (hits.clone(), nonces.clone());
        // Down for the first two tries of each call, then up.
        let window = move |headers: HeaderMap| {
            let (h, n) = (h.clone(), n.clone());
            async move {
                let auth = headers[AUTH].to_str().unwrap().to_owned();
                assert!(n.lock().unwrap().insert(auth), "each try is signed afresh");
                if h.fetch_add(1, Ordering::SeqCst) % 3 < 2 {
                    let down = Json(serde_json::json!({ "error": "down for maintenance", "reason": "maintenance" }));
                    return (StatusCode::SERVICE_UNAVAILABLE, [(header::RETRY_AFTER, "0")], down).into_response();
                }
                Json(serde_json::json!({ "ok": true })).into_response()
            }
        };
        let p = plain.clone();
        let app = Router::new()
            .route("/api/workspaces", get(window.clone()))
            .route("/api/projects/prj_a/workspaces", post(window))
            .route(
                "/api/projects/prj_a/workspaces/hw_a/rebuild",
                post(move || {
                    p.fetch_add(1, Ordering::SeqCst);
                    async { (StatusCode::SERVICE_UNAVAILABLE, "no healthy upstream") }
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        let dir = std::env::temp_dir().join(format!("arugula-maintenance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = joined_at(&dir, &url);
        let quick = Patience {
            floor: Duration::from_millis(10),
            per_wait: Duration::from_millis(50),
            total: Duration::from_secs(5),
        };
        use reqwest::Method;
        let got = c.cloud_with(Some(quick), Method::GET, "/api/workspaces", None).await.unwrap();
        assert_eq!(got["ok"], true);
        let body = serde_json::json!({ "name": "w" });
        let got = c.cloud_with(Some(quick), Method::POST, "/api/projects/prj_a/workspaces", Some(&body)).await.unwrap();
        assert_eq!((got["ok"].as_bool(), hits.load(Ordering::SeqCst)), (Some(true), 6), "a POST too");
        // Not waiting: said at once, in words an agent or a person can take.
        let e = c.cloud_now(Method::GET, "/api/workspaces", None).await.unwrap_err();
        assert_eq!(e, CloudRefused::Maintenance);
        assert!(e.to_string().contains("briefly down for maintenance"), "{e}");
        // Out of patience: the same.
        let short = Patience { total: Duration::from_millis(10), ..quick };
        hits.store(0, Ordering::SeqCst);
        assert_eq!(
            c.cloud_with(Some(short), Method::GET, "/api/workspaces", None).await,
            Err(CloudRefused::Maintenance)
        );
        // Any other 503 is the answer: not sent again.
        let e = c
            .cloud_with(Some(quick), Method::POST, "/api/projects/prj_a/workspaces/hw_a/rebuild", Some(&body))
            .await
            .unwrap_err();
        assert!(matches!(e, CloudRefused::Said { status: 503, .. }), "{e:?}");
        assert_eq!(plain.load(Ordering::SeqCst), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Arugula #1850: an agent's call (a `watch` create) to a control that
    /// takes it and never answers, or that can't be reached, ends promptly
    /// with words to try again by, instead of holding the tool call.
    #[tokio::test]
    async fn an_agents_call_to_a_slow_or_unreachable_control_ends_promptly() {
        use arugula_control_wire::watch::AGENT_WATCHES;
        use axum::{Router, routing::post};
        use reqwest::Method;
        use std::time::Instant;
        assert!(AGENT_PATIENCE.total < AGENT_LIMIT, "a maintenance window is said within the limit");
        let body = serde_json::json!({ "session": "s1", "targets": [] });
        let dir = std::env::temp_dir().join(format!("arugula-slow-control-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Slow: it takes the request and never answers.
        let late = || async {
            tokio::time::sleep(Duration::from_secs(600)).await;
            "late"
        };
        let slow = Router::new().route(AGENT_WATCHES, post(late).get(late));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, slow).await });
        let c = joined_at(&dir, &url);
        let start = Instant::now();
        let call = c.cloud_with(Some(AGENT_PATIENCE), Method::POST, AGENT_WATCHES, Some(&body));
        let e = within(Duration::from_millis(300), true, call).await.unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
        // A write may have been made: sent again, it could be made twice.
        assert_eq!(
            e.to_string(),
            "can't reach Arugula cloud: no answer in 0.3s; it may have gone through: check before trying again"
        );
        // A read may just be asked again.
        let read = c.cloud_with(Some(AGENT_PATIENCE), Method::GET, AGENT_WATCHES, None);
        let e = within(Duration::from_millis(300), false, read).await.unwrap_err();
        assert_eq!(e.to_string(), "can't reach Arugula cloud: no answer in 0.3s; try again");

        // Unreachable: nothing listens there.
        let gone = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", gone.local_addr().unwrap());
        drop(gone);
        let c = joined_at(&dir, &url);
        let start = Instant::now();
        let e = c.cloud(Method::POST, AGENT_WATCHES, Some(&body)).await.unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
        assert!(matches!(e, CloudRefused::Unreachable(_)), "{e:?}");
        assert!(e.to_string().starts_with("can't reach Arugula cloud: "), "{e}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Arugula #2412: a tool call's requests to control share its limit. A
    /// control that answers each slowly, each well within 30 seconds, can't
    /// hold the call past the limit (as `read_thread` on `staff` makes
    /// three), and the request that runs out says so as #1850 does. A wait
    /// that isn't control's (the mux, a subprocess) is cut too.
    #[tokio::test]
    async fn an_agents_tool_call_ends_within_its_limit_all_told() {
        use axum::{Router, routing::get};
        use reqwest::Method;
        use std::time::Instant;
        let dir = std::env::temp_dir().join(format!("arugula-call-limit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let slow = || async {
            tokio::time::sleep(Duration::from_millis(250)).await;
            axum::Json(serde_json::json!({ "ok": true }))
        };
        let app = Router::new().route("/api/slow", get(slow));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        let c = joined_at(&dir, &url);

        let limit = Duration::from_millis(600);
        let start = Instant::now();
        let three = async {
            for _ in 0..3 {
                c.cloud(Method::GET, "/api/slow", None).await?;
            }
            Ok::<_, CloudRefused>(())
        };
        let e = agent_call(limit, false, three).await.unwrap().unwrap_err();
        let took = start.elapsed();
        assert!(took >= limit && took < limit + call_grace(limit), "{took:?}");
        assert_eq!(e.to_string(), "can't reach Arugula cloud: no answer in 0.6s; try again");
        // Two in a row fit: the call goes on.
        let two = async {
            c.cloud(Method::GET, "/api/slow", None).await?;
            c.cloud(Method::GET, "/api/slow", None).await
        };
        assert!(agent_call(limit, false, two).await.unwrap().is_ok());

        // Something else that never ends: cut at the limit and its grace.
        let start = Instant::now();
        let e = agent_call(Duration::from_millis(300), true, std::future::pending::<()>()).await.unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
        assert_eq!(
            e,
            "can't reach Arugula cloud: no answer in 0.3s; it may have gone through: check before trying again"
        );

        // A team Doc's read ends by the call's end too (Arugula #2415), and
        // one call inside another ends by the outer one's.
        let start = Instant::now();
        let reads = async {
            for _ in 0..3 {
                c.cloud_read_now("/api/slow").await?;
            }
            Ok::<_, CloudRefused>(())
        };
        let inner = agent_call(Duration::from_secs(30), false, reads);
        let e = agent_call(limit, false, inner).await.unwrap().unwrap().unwrap_err();
        let took = start.elapsed();
        assert!(took >= limit && took < limit + call_grace(limit), "{took:?}");
        assert_eq!(e.to_string(), "can't reach Arugula cloud: no answer in 0.6s; try again");
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn mv(keys: &DeviceKeys, by: &Cert, daemon: &str, team: Option<&TeamPin>, at: u64) -> Move {
        let sig = hex::encode(keys.signature(Move::body(daemon, team, at).as_bytes()));
        Move { team: team.cloned(), at, by: by.device.clone(), sig }
    }

    #[test]
    fn joining_again_says_what_to_do_instead() {
        let (_, root) = device("a1", Kind::Browser);
        let (_, dcert) = device("a1", Kind::Daemon);
        let mut s = Saved {
            url: "https://c.example".into(),
            root: Root::Pinned(Trust { account: "a1".into(), root: root.device.clone() }),
            cert: dcert,
            certs: vec![root],
            revocations: vec![],
            kind: MachineKind::Team(InTeam {
                pin: TeamPin { team: "t1".into(), founder: "a1".into(), founder_root: "r".into() },
                roster: None,
                names: Default::default(),
                locked: false,
            }),
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: "sam".into(),
            moved_at: 0,
        };
        // Into the team it's in: nothing to do for the machine, but the
        // account running this may not be in it (#1825).
        assert_eq!(
            already_in(&s, Some("t1")),
            "this machine is already in the team t1 on https://c.example. That puts the machine in t1, not your account: if t1 isn't in the app when you sign in, ask one of its owners (sam added this machine) for an invite link to it."
        );
        // Another team: it's named (by id, unless a share here names it),
        // sharing a session and Team … come first, and leave last (#551).
        let other = already_in(&s, Some("t2"));
        assert!(other.contains("To work with the team t2"), "{other}");
        let (share, move_it, leave) = (
            other.find("share a session").unwrap(),
            other.find("Team …").unwrap(),
            other.find("arugulad leave").unwrap(),
        );
        assert!(share < move_it && move_it < leave, "{other}");
        // Its account, not a team: whose it is, then Team …, then leave.
        s.kind = MachineKind::Personal;
        let mine = already_in(&s, None);
        assert!(
            mine.starts_with(
                "this machine is already in sam's account on https://c.example. If you aren't sam, sign in to the app as sam to reach it, or ask sam to share a session with you. To move it, use Team …"
            ),
            "{mine}"
        );
        assert!(mine.contains("takes it off control until it's approved again"), "{mine}");
    }

    /// #1825: a machine an owner added to Pluto with a join token (or one
    /// click), joined again on it by someone whose account isn't in Pluto.
    /// The same team is that team, not "another" one, and the answer says
    /// the account isn't in it and whom to ask.
    #[test]
    fn joining_a_team_machine_again_says_the_account_needs_an_invite() {
        let (_, dcert) = device("a1", Kind::Daemon);
        let mut s = Saved {
            url: "https://c.example".into(),
            root: Root::Control(ByControl::new(
                1,
                Some(wire::JoinedTeam { id: "t_pluto".into(), name: "Pluto".into() }),
            )),
            cert: dcert,
            certs: vec![],
            revocations: vec![],
            kind: MachineKind::Personal,
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: "sam".into(),
            moved_at: 0,
        };
        let pluto = "this machine is already in the team Pluto on https://c.example. That puts the machine in Pluto, not your account: if Pluto isn't in the app when you sign in, ask one of its owners (sam added this machine) for an invite link to it.";
        // `arugulad join URL --team t_pluto`, as its owner's command has it.
        assert_eq!(already_in(&s, Some("t_pluto")), pluto);
        // Plain `arugulad join URL`: the same, then how to move it.
        let plain = already_in(&s, None);
        assert!(plain.starts_with(&format!("{pluto} To move it, use Team …")), "{plain}");
        // Control didn't say who added it: its owners.
        s.login.clear();
        assert!(already_in(&s, Some("t_pluto")).ends_with("ask one of its owners for an invite link to it."));
    }

    #[test]
    fn fingerprints_compare_as_typed() {
        assert!(same_fingerprint("0123456789abcdef", "0123-4567-89AB-cdef"));
        assert!(same_fingerprint("0123456789abcdef", " 0123456789abcdef\n"));
        assert!(!same_fingerprint("0123456789abcdef", "0123-4567-89ab-cdee"));
        assert!(!same_fingerprint("", ""));
        assert_eq!(parse_fingerprint("0123-4567-89AB-cdef").unwrap(), "0123456789abcdef");
        assert!(parse_fingerprint("0123-4567").is_err());
        assert!(parse_fingerprint("y").is_err());
    }

    /// A control that approves the machine into an account of its own:
    /// nothing is saved unless the account is the one the person expects.
    #[tokio::test]
    async fn a_join_saves_only_the_account_the_person_confirms() {
        use axum::{
            Json, Router,
            routing::{get, post},
        };
        let (theirs, mut root) = device("evil", Kind::Browser);
        root.approver = root.device.clone();
        root.sig = hex::encode(theirs.signature(root.body().as_bytes()));
        let asked: Arc<std::sync::Mutex<Option<Cert>>> = Default::default();
        let (a1, a2) = (asked.clone(), asked.clone());
        let (root2, theirs) = (root.clone(), Arc::new(theirs));
        let app = Router::new()
            .route(
                "/api/join",
                post(move |Json(b): Json<serde_json::Value>| async move {
                    let c: Cert = serde_json::from_value(b["cert"].clone()).unwrap();
                    let code = join_code(&c);
                    *a1.lock().unwrap() = Some(c);
                    Json(serde_json::json!({ "code": code, "poll": "p", "expires_in_secs": 60 }))
                }),
            )
            .route(
                "/api/join/{code}",
                get(move || async move {
                    let mut c = a2.lock().unwrap().clone().unwrap();
                    c.account = "evil".into();
                    c.sign_with(&theirs);
                    Json(serde_json::json!({
                        "approved": true, "cert": c, "trust": { "account": "evil", "root": root2.device },
                        "certs": [root2], "revocations": [],
                    }))
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        let dir = std::env::temp_dir().join(format!("arugula-join-fp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let mine = DeviceKeys::generate().id();
        let e = join(&url, "box", None, Some(&mine), &dir).await.expect_err("refused");
        assert!(e.to_string().contains("not joining"), "{e}");
        assert!(read_saved(&dir).unwrap().is_none(), "nothing pinned");

        // The approval itself checks out: only the account is wrong.
        let a = join_finish(join_start(&url, "box", None, &dir, "a test").await.unwrap()).await.unwrap();
        assert_eq!(a.joined.account, fingerprint(&root.device));
        assert!(!a.is_account(&mine) && a.is_account(&fingerprint(&root.device)));

        join(&url, "box", None, Some(&fingerprint(&root.device)), &dir).await.unwrap();
        assert_eq!(
            read_saved(&dir).unwrap().unwrap().cert.account,
            root.account,
            "saved on control's word, Arugula #2308"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #760: a control that passes join secrets on. It approves whatever
    /// asked into `root`'s account (the person's, or one of its own), with
    /// whatever `mac` the test gives it.
    #[derive(Default)]
    struct SecretFake {
        asked: Option<Cert>,
        features: String,
        root: Option<(Arc<DeviceKeys>, Cert)>,
        mac: Option<String>,
        left: usize,
    }

    async fn secret_fake() -> (String, Arc<std::sync::Mutex<SecretFake>>) {
        use axum::{
            Json, Router,
            routing::{get, post},
        };
        let fake: Arc<std::sync::Mutex<SecretFake>> = Default::default();
        let (f1, f2, f3) = (fake.clone(), fake.clone(), fake.clone());
        let app = Router::new()
            .route("/control.json", get(|| async { Json(serde_json::json!({ "daemon_auth": 2, "join_secret": 1 })) }))
            .route(
                "/api/join",
                post(move |Json(b): Json<serde_json::Value>| async move {
                    let c: Cert = serde_json::from_value(b["cert"].clone()).unwrap();
                    let code = join_code(&c);
                    let mut f = f1.lock().unwrap();
                    f.asked = Some(c);
                    f.features = b["features"].as_str().unwrap_or_default().to_owned();
                    Json(serde_json::json!({ "code": code, "poll": "p", "expires_in_secs": 60 }))
                }),
            )
            .route(
                "/api/join/{code}",
                get(move || async move {
                    let f = f2.lock().unwrap();
                    let (keys, root) = f.root.clone().unwrap();
                    let mut c = f.asked.clone().unwrap();
                    c.account = root.account.clone();
                    c.sign_with(&keys);
                    let mut v = serde_json::json!({
                        "approved": true, "cert": c, "trust": { "account": root.account, "root": root.device },
                        "certs": [root], "revocations": [], "team": null,
                    });
                    if let Some(m) = &f.mac {
                        v["mac"] = serde_json::json!(m);
                    }
                    Json(v)
                }),
            )
            .route(
                "/api/daemon/leave",
                post(move || async move {
                    f3.lock().unwrap().left += 1;
                    Json(serde_json::json!({}))
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        (url, fake)
    }

    fn account_root(account: &str) -> (Arc<DeviceKeys>, Cert) {
        let (keys, mut root) = device(account, Kind::Browser);
        root.approver = root.device.clone();
        root.sig = hex::encode(keys.signature(root.body().as_bytes()));
        (Arc::new(keys), root)
    }

    /// #760: control answers with a root of its own. The link's secret is
    /// one control never saw, so it can't make the MAC: the machine
    /// refuses, says why and drops its key, with nobody asked to compare.
    /// Without a MAC it refuses too, unless `--account` names the account.
    /// The approving device's own MAC joins it at once.
    #[tokio::test]
    async fn a_join_secret_keeps_controls_own_account_out() {
        let (url, fake) = secret_fake().await;
        let dir = std::env::temp_dir().join(format!("arugula-join-secret-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let key = dir.join(KEY_FILE);

        // Control approves into its own account, with a MAC it made up.
        fake.lock().unwrap().root = Some(account_root("evil"));
        fake.lock().unwrap().mac = Some("00".repeat(32));
        let p = join_start(&url, "box", None, &dir, "a test").await.unwrap();
        let secret = p.secret.clone().expect("control passes secrets on: the link has one");
        assert_eq!(p.approve_url(), format!("{url}/#join={}.{secret}", p.code));
        assert!(has_feature(&fake.lock().unwrap().features, cert::JOIN_SECRET));
        let old = DeviceKeys::load(&key).unwrap().id();
        let e = join_finish(p).await.err().expect("refused");
        assert!(e.to_string().contains("doesn't match the secret"), "{e}");
        assert!(!key.exists(), "the key is dropped: one guess per code");
        assert_eq!(fake.lock().unwrap().left, 1, "control is told to drop it");
        assert!(read_saved(&dir).unwrap().is_none(), "nothing pinned");

        // No MAC at all: control's word is all there is, so not joined.
        fake.lock().unwrap().mac = None;
        let e = join(&url, "box", None, None, &dir).await.expect_err("refused");
        assert!(e.to_string().contains("without the approving device's answer"), "{e}");
        assert!(read_saved(&dir).unwrap().is_none() && !key.exists());

        // The person's own device answers the secret: joined, no prompt.
        let (pkeys, proot) = account_root("mine");
        fake.lock().unwrap().root = Some((pkeys, proot.clone()));
        let p = join_start(&url, "box", None, &dir, "a test").await.unwrap();
        let now = DeviceKeys::load(&key).unwrap().id();
        assert_ne!(now, old, "a new key, and so a new code");
        let trust = Trust { account: "mine".into(), root: proot.device.clone() };
        let ask = fake.lock().unwrap().asked.clone().unwrap();
        fake.lock().unwrap().mac = Some(cert::join_mac(p.secret.as_deref().unwrap(), &trust, &ask));
        let a = join_finish(p).await.unwrap();
        assert_eq!(a.check, AccountCheck::Proven);
        a.save(&dir).unwrap();
        assert_eq!(
            read_saved(&dir).unwrap().unwrap().cert.account,
            proot.account,
            "saved on control's word, Arugula #2308"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What the page that adds a machine in one click sends with it.
    #[derive(Default, Clone, Copy, PartialEq)]
    enum Add {
        /// The code alone: no MAC.
        #[default]
        CodeOnly,
        /// A MAC under some other secret.
        Wrong,
        /// The whole link, read from what this machine says it's waiting
        /// on (`join.lock`): the MAC under its secret.
        Link,
    }

    /// aru-141: a control that adds whatever asked in one click, into
    /// `account` (with `root`, if any), passing on what the page sent
    /// (`add`). `join_secret` is what its `/control.json` says.
    #[derive(Default)]
    struct OneClickFake {
        join_secret: u64,
        asked: Option<Cert>,
        account: String,
        root: Option<String>,
        add: Add,
        state_dir: PathBuf,
        left: usize,
    }

    async fn one_click_fake(join_secret: u64, state_dir: &Path) -> (String, Arc<std::sync::Mutex<OneClickFake>>) {
        use axum::{
            Json, Router,
            routing::{get, post},
        };
        let fake = Arc::new(std::sync::Mutex::new(OneClickFake {
            join_secret,
            account: "a1b2c3d4e5f60718".into(),
            state_dir: state_dir.to_owned(),
            ..Default::default()
        }));
        let (f0, f1, f2, f3) = (fake.clone(), fake.clone(), fake.clone(), fake.clone());
        let app = Router::new()
            .route(
                "/control.json",
                get(move || async move {
                    let v = f0.lock().unwrap().join_secret;
                    Json(serde_json::json!({ "daemon_auth": 2, "join_secret": v }))
                }),
            )
            .route(
                "/api/join",
                post(move |Json(b): Json<serde_json::Value>| async move {
                    let c: Cert = serde_json::from_value(b["cert"].clone()).unwrap();
                    let code = join_code(&c);
                    f1.lock().unwrap().asked = Some(c);
                    Json(serde_json::json!({ "code": code, "poll": "p", "expires_in_secs": 60 }))
                }),
            )
            .route(
                "/api/join/{code}",
                get(move || async move {
                    let f = f2.lock().unwrap();
                    let asked = f.asked.clone().unwrap();
                    let joined = wire::Joined {
                        account: f.account.clone(),
                        root: f.root.clone(),
                        login: "sam".into(),
                        machine: asked.device.clone(),
                        team: None,
                    };
                    let mut v = serde_json::json!({ "approved": true, "joined": joined });
                    let lock: JoinLockInfo =
                        serde_json::from_slice(&std::fs::read(f.state_dir.join(JOIN_LOCK)).unwrap()).unwrap();
                    let secret = lock.code.as_deref().and_then(|w| w.split_once('.')).map(|(_, s)| s.to_owned());
                    match (f.add, secret) {
                        (Add::CodeOnly, _) => {}
                        (Add::Wrong, _) => {
                            v["mac"] = serde_json::json!(cert::one_click_mac(&cert::join_secret(), &f.account, &asked))
                        }
                        (Add::Link, Some(s)) => {
                            v["mac"] = serde_json::json!(cert::one_click_mac(&s, &f.account, &asked))
                        }
                        (Add::Link, None) => {}
                    }
                    Json(v)
                }),
            )
            .route(
                "/api/daemon/leave",
                post(move || async move {
                    f3.lock().unwrap().left += 1;
                    Json(serde_json::json!({}))
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        (url, fake)
    }

    /// aru-141: a machine that made a join secret takes a one-click Add
    /// only with the Add's answer to it, which only the whole link makes.
    /// The code alone, or a wrong answer, ends the join: nothing saved, the
    /// key dropped and control told. With the link's answer it joins on
    /// control's word, asking nobody. A control that doesn't pass the
    /// answer on (an older one) still adds it as before.
    #[tokio::test]
    async fn a_one_click_add_needs_the_links_secret() {
        let dir = std::env::temp_dir().join(format!("arugula-join-one-click-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let key = dir.join(KEY_FILE);
        let (url, fake) = one_click_fake(wire::JOIN_SECRET_ONE_CLICK, &dir).await;

        // The code alone.
        let e = join(&url, "box", None, None, &dir).await.expect_err("refused");
        assert!(e.to_string().contains("without the secret in its link"), "{e}");
        assert!(read_saved(&dir).unwrap().is_none() && !key.exists());
        assert_eq!(fake.lock().unwrap().left, 1, "control is told to drop it");

        // An answer under another secret.
        fake.lock().unwrap().add = Add::Wrong;
        let e = join(&url, "box", None, None, &dir).await.expect_err("refused");
        assert!(e.to_string().contains("doesn't match the secret"), "{e}");
        assert!(read_saved(&dir).unwrap().is_none() && !key.exists());
        assert_eq!(fake.lock().unwrap().left, 2);

        // The whole link.
        fake.lock().unwrap().add = Add::Link;
        join(&url, "box", None, None, &dir).await.unwrap();
        let saved = read_saved(&dir).unwrap().unwrap();
        assert!(saved.by_control().is_some() && saved.trust().is_none());
        assert_eq!(saved.cert.account, "a1b2c3d4e5f60718");
        assert_eq!(fake.lock().unwrap().left, 2);
        let _ = std::fs::remove_dir_all(&dir);

        // An older control, which takes the code alone: as before.
        let (url, _) = one_click_fake(1, &dir).await;
        let a = join_finish(join_start(&url, "box", None, &dir, "a test").await.unwrap()).await.unwrap();
        assert_eq!(a.check, AccountCheck::Control);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// aru-141: `--account` holds for a one-click Add too: added to another
    /// account, the machine refuses, saves nothing and drops its key. The
    /// account is named by its id, or its root device's when it has one.
    #[tokio::test]
    async fn account_names_the_account_a_one_click_add_must_be() {
        let dir = std::env::temp_dir().join(format!("arugula-join-one-click-account-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (url, fake) = one_click_fake(wire::JOIN_SECRET_ONE_CLICK, &dir).await;
        fake.lock().unwrap().add = Add::Link;
        let root = DeviceKeys::generate().id();
        fake.lock().unwrap().root = Some(root.clone());

        let mine = fingerprint(&DeviceKeys::generate().id());
        let e = join(&url, "box", None, Some(&mine), &dir).await.expect_err("refused");
        assert!(e.to_string().contains(&format!("not the account {mine}; not joining")), "{e}");
        assert!(e.to_string().contains("sam's account"), "says where it went: {e}");
        assert!(read_saved(&dir).unwrap().is_none() && !dir.join(KEY_FILE).exists());
        assert_eq!(fake.lock().unwrap().left, 1);

        // Its id, dashed as a fingerprint is; then its root's.
        join(&url, "box", None, Some("a1b2-c3d4-e5f6-0718"), &dir).await.unwrap();
        assert_eq!(read_saved(&dir).unwrap().unwrap().cert.account, "a1b2c3d4e5f60718");
        let _ = std::fs::remove_dir_all(&dir);
        join(&url, "box", None, Some(&fingerprint(&root)), &dir).await.unwrap();
        assert!(read_saved(&dir).unwrap().is_some());
        let _ = std::fs::remove_dir_all(&dir);

        // With no secret to answer (an older control), `--account` still
        // holds.
        let (url, fake) = one_click_fake(0, &dir).await;
        fake.lock().unwrap().root = None;
        let e = join(&url, "box", None, Some(&mine), &dir).await.expect_err("refused");
        assert!(e.to_string().contains("not joining"), "{e}");
        assert!(read_saved(&dir).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A machine joined on control's word (aru-141), as `join --token` and
    /// one-click approval save it.
    fn by_control(team: Option<wire::JoinedTeam>) -> (DeviceKeys, Saved) {
        let keys = DeviceKeys::generate();
        let ask = Cert { account: String::new(), ..Cert::new(&keys, "", Kind::Daemon, "box") };
        let j = wire::Joined { account: "acct1".into(), root: None, login: "sam".into(), machine: keys.id(), team };
        let (saved, joined) = saved_by_control("https://control.example", &ask, &j).unwrap();
        assert_eq!(joined.key, fingerprint(&keys.id()));
        (keys, saved)
    }

    /// A join nobody answered turns typing through control off, on the
    /// account's own machine as on a team's, until the owner turns it on
    /// here; what the owner said before stands (Arugula #2320).
    #[test]
    fn an_unanswered_join_lands_typing_off() {
        use arugula_proto::sharing::{remote_input, remote_input_said, set_remote_input};
        let dir = std::env::temp_dir().join(format!("arugula-join-typing-{}", std::process::id()));
        let join = |team: Option<wire::JoinedTeam>, said: Option<bool>| {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(on) = said {
                set_remote_input(&dir, on).unwrap();
            }
            // As one-click approval saves it.
            let keys = DeviceKeys::generate();
            let ask = Cert { account: String::new(), ..Cert::new(&keys, "", Kind::Daemon, "box") };
            let j = wire::Joined { account: "acct1".into(), root: None, login: "sam".into(), machine: keys.id(), team };
            let (saved, joined) = saved_by_control("https://control.example", &ask, &j).unwrap();
            Approved { saved, joined, check: AccountCheck::Control, control_root: None }.save(&dir).unwrap();
            assert!(read_saved(&dir).unwrap().is_some(), "joined");
            (remote_input_said(&dir), remote_input(&dir))
        };
        let team = || Some(wire::JoinedTeam { id: "tm_1".into(), name: "Acme".into() });
        assert_eq!(join(None, None), (Some(false), false), "the account's own: off");
        assert_eq!(join(team(), None), (Some(false), false), "a team's: off");
        for on in [false, true] {
            assert_eq!(join(None, Some(on)), (Some(on), on), "said before: as it was");
            assert_eq!(join(team(), Some(on)), (Some(on), on), "said before: as it was");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Arugula #1182: whose a machine in a team is, control says at each
    /// refresh; an older control's answer says nothing: its owner's. Not
    /// kept in the file.
    #[test]
    fn whose_a_machine_is_is_controls_word_at_each_refresh() {
        let said = |v: serde_json::Value| serde_json::from_value::<wire::TrustAnswer>(v).unwrap().team_box;
        assert!(said(serde_json::json!({ "certs": [], "revocations": [], "team_box": true })));
        assert!(!said(serde_json::json!({ "certs": [], "revocations": [] })), "an older control");
        let (_, in_team) = by_control(Some(wire::JoinedTeam { id: "tm_1".into(), name: "Acme".into() }));
        let (_, alone) = by_control(None);
        let flag = std::sync::atomic::AtomicBool::new(false);
        assert!(!Control::is_team_box(&in_team, &flag), "its owner's until control says");
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(Control::is_team_box(&in_team, &flag));
        assert!(!Control::is_team_box(&alone, &flag), "in no team");
        assert!(serde_json::to_value(&in_team).unwrap()["by_control"].get("team_box").is_none());
    }

    /// aru-141: a join on control's word saves no root. Its file has no
    /// `trust`, so a daemon from before refuses it rather than read it as
    /// an account with no devices yet; it loads back as it was, its owner
    /// the account control named, its machine id this key's. A file from
    /// before loads and is written exactly as it was. A file that both
    /// pins a root and says control's word, or holds a team or
    /// certificates beside control's word, doesn't load.
    #[test]
    fn a_join_on_controls_word_pins_no_root() {
        let (keys, saved) = by_control(None);
        let v = serde_json::to_value(&saved).unwrap();
        assert!(v.get("trust").is_none(), "{v}");
        assert!(v["by_control"]["at"].as_u64().is_some_and(|at| at > 0), "{v}");
        assert!(v["by_control"].get("team").is_none(), "{v}");

        // What every daemon before this one read the file as: `trust` and
        // `cert` required.
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct Before {
            url: String,
            trust: Trust,
            cert: Cert,
        }
        let e = serde_json::from_value::<Before>(v.clone()).err().expect("an older daemon refuses it");
        assert!(e.to_string().contains("missing field `trust`"), "{e}");

        let back: Saved = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(back.root, saved.root);
        assert!(back.trust().is_none() && back.by_control().is_some());
        assert_eq!((back.cert.account.as_str(), back.cert.device.as_str()), ("acct1", keys.id().as_str()));
        assert!(back.cert.sig.is_empty(), "nobody signed it");
        assert_eq!(back.login, "sam");
        assert_eq!(serde_json::to_value(&back).unwrap(), v, "written as read");
        assert_eq!(back.enrollment(), format!("control:{}:{}", keys.id(), back.by_control().unwrap().at));
        assert_eq!(kind_name(&back), ("account", "sam".to_owned()));

        // A team control named, for what to call it; still nobody checked.
        let (_, team) = by_control(Some(wire::JoinedTeam { id: "t1".into(), name: "Crew".into() }));
        let back: Saved = serde_json::from_value(serde_json::to_value(&team).unwrap()).unwrap();
        assert_eq!(back.team_name().as_deref(), Some("Crew"));
        assert!(back.team().is_none() && matches!(back.kind, MachineKind::Personal));
        assert_eq!(whose(&back), "the team Crew");

        // A file that pinned the account's root (Arugula #2308): loads on
        // control's word, with its key, account and login, and is written
        // back so.
        let old = saved_for("https://control.example", "lex00");
        let ov = serde_json::to_value(&old).unwrap();
        assert!(ov.get("by_control").is_none() && ov.get("trust").is_some(), "{ov}");
        let loaded: Saved = serde_json::from_value(ov.clone()).unwrap();
        assert_eq!(loaded.root, Root::Control(ByControl::new(old.cert.created, None)));
        assert_eq!((&loaded.cert, loaded.login.as_str(), &loaded.url), (&old.cert, "lex00", &old.url));
        assert!(loaded.certs.is_empty() && loaded.peers.is_empty());
        let lv = serde_json::to_value(&loaded).unwrap();
        assert!(lv.get("trust").is_none() && lv["certs"] == serde_json::json!([]), "{lv}");

        // Neither, both, or control's word beside what only a root checks.
        let refused = |v: serde_json::Value| serde_json::from_value::<Saved>(v).expect_err("refused").to_string();
        let mut none = ov.clone();
        none.as_object_mut().unwrap().remove("trust");
        assert!(refused(none).contains("pins no root"));
        let mut both = ov.clone();
        both["by_control"] = v["by_control"].clone();
        assert!(refused(both).contains("both pins a root"));
        let mut certs = v.clone();
        certs["certs"] = serde_json::json!([old.certs[0]]);
        assert!(refused(certs).contains("on control's word also holds"));
        let mut team = v.clone();
        team["team"] = serde_json::json!({ "team": "t1", "founder": "f", "founder_root": "r" });
        let moved: Saved = serde_json::from_value(team.clone()).expect("a team a move on control's word pinned");
        assert_eq!(moved.team_id().as_deref(), Some("t1"));
        team["team_certs"] = serde_json::json!({ "a": [[], []] });
        assert!(refused(team).contains("on control's word also holds"));

        // Control adding some other machine isn't joined.
        let ask = Cert::new(&keys, "", Kind::Daemon, "box");
        let other =
            wire::Joined { account: "a".into(), root: None, login: "".into(), machine: "elsewhere".into(), team: None };
        assert!(saved_by_control("https://c", &ask, &other).is_err());
    }

    /// aru-141 (Arugula #1004): a machine joined on control's word tells
    /// control it lets in everyone a session is shared with and the members
    /// of a team one is shared with (they reach it with machine tokens),
    /// and gives those members their role there, by control's roster.
    #[test]
    fn on_controls_word_it_lets_in_whom_sessions_are_shared_with() {
        let dir = std::env::temp_dir().join(format!("arugula-shared-by-control-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (keys, mut saved) = by_control(None);
        let none = arugula_e2e::team::NO_ROOT.to_owned();
        let m = |account: &str, role| arugula_e2e::team::Member {
            account: account.into(),
            root: none.clone(),
            role,
            name: account.into(),
        };
        let roster = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version: 1,
            at: 1,
            members: vec![
                m("f", TeamRole::Owner),
                m("k", TeamRole::Editor),
                m("v", TeamRole::Viewer),
                m(&saved.cert.account.clone(), TeamRole::Editor),
            ],
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        let pin = TeamPin { team: "t1".into(), founder: "f".into(), founder_root: none.clone() };
        saved
            .shared_teams
            .insert("t1".into(), SharedTeam { roster, names: Default::default(), locked: false, pin: Some(pin) });
        let acl = Acl::open(&dir);
        acl.set_full(1, "team:t1", "Acme", Some(Role::Editor), "owner", None, Some(format!("f.{none}"))).unwrap();
        acl.set_full(1, "account:p", "Pat", Some(Role::Viewer), "owner", None, None).unwrap();
        let e = Enrolled::build(saved, Arc::new(keys), &acl, false, false);
        let roles = &e.shared_roles["t1"];
        assert_eq!(roles.get("account:f"), Some(&Role::Editor));
        assert_eq!(roles.get("account:k"), Some(&Role::Editor));
        assert_eq!(roles.get("account:v"), Some(&Role::Viewer));
        assert_eq!(roles.len(), 3, "not its own account: {roles:?}");
        assert_eq!(let_in(&e, &acl), ["f", "k", "p", "v"]);
        acl.set_shared_teams(e.shared_roles.clone());
        // A team's share counts while the session is in its project
        // (Arugula #1162); a person's wherever it is.
        assert_eq!(acl.role_of("account:v", 1), None, "not in t1's project");
        acl.set_session_teams([(1, "t1".to_owned())]);
        assert_eq!(acl.role_of("account:v", 1), Some(Role::Viewer), "a team share, at their role in it");
        assert_eq!(acl.role_of("account:p", 1), Some(Role::Viewer));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// aru-141: joined on control's word, nobody gets in by a roster or a
    /// grant's pinned root; a read-only link's key does (machine tokens
    /// are `e2e.rs`'s, and no device's key gets in anywhere, Arugula #2308).
    #[tokio::test]
    async fn joined_on_controls_word_admits_only_links() {
        let dir = std::env::temp_dir().join(format!("arugula-by-control-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (keys, saved) = by_control(None);
        let acl = Arc::new(Acl::open(&dir));
        // A session shared with another account, as an older page would.
        let (_, friend) = account_root("friend");
        acl.set_full(1, "account:friend", "Friend", Some(Role::Editor), "owner", None, Some(friend.device.clone()))
            .unwrap();
        let link = [7u8; 32];
        acl.add_link(1, &hex::encode(link), now_ms() + 600_000, None).unwrap();
        let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
        c.install(Some(Enrolled::build(saved, Arc::new(keys), &acl, false, false)));
        let e = c.enrolled().expect("enrolled");
        assert!(e.team_roles.is_empty() && e.accounts().is_empty() && e.agent_accounts().is_empty());
        assert_eq!(c.account().as_deref(), Some("acct1"));
        let noise = |c: &Cert| hex::decode(&c.noise).unwrap();
        assert!(c.link(&noise(&friend)).is_none(), "someone a session is shared with isn't a link");
        let who = c.link(&link).expect("a link's key is let in");
        assert!(matches!(who, Principal::User { .. }) && who.id().starts_with("link:"), "{who:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A control of the test's own (#232). As the real one, it hands a
    /// daemon the subscriptions only of accounts it serves: its own (`a1`),
    /// those the daemon told it about that control routes to it (`b1`,
    /// once `routed`) and those `roles` lists; and it refuses to relay to
    /// anyone else.
    #[derive(Default)]
    struct Fake {
        /// What `/api/daemon/access` was last told.
        published: Vec<String>,
        routed: bool,
        own: Vec<Cert>,
        peer: Option<Cert>,
        subs: Vec<PushSub>,
        /// Pushes relayed: endpoint and body.
        relayed: Vec<(String, Vec<u8>)>,
        /// The trust answer's Labs flags (#347); `None` leaves them out,
        /// as a control from before them did.
        flags: Option<serde_json::Value>,
        /// The trust answer's revocations.
        revocations: Vec<Revocation>,
        /// aru-141: who may reach the machine, as `push-subs` says it.
        /// Their subscriptions are served too. `None`: as today's control
        /// says it, the account's own as `owner` and anyone routed here as
        /// a `guest`.
        roles: Option<serde_json::Value>,
        /// `push-subs` leaves `roles` out, as a control from before it did.
        before_roles: bool,
    }

    struct Rig {
        dir: PathBuf,
        fake: Arc<std::sync::Mutex<Fake>>,
        /// Held, a refresh stops at `/api/daemon/peers` (after it read the
        /// grants); `at_peers` says it got there.
        hold: Arc<tokio::sync::Mutex<()>>,
        at_peers: mpsc::UnboundedReceiver<()>,
        acl: Arc<Acl>,
        bea: DeviceKeys,
        phone: p256::SecretKey,
    }

    /// Enrolled in account `a1` at a [`Fake`]; `b1` (Bea) has an account,
    /// a phone with push on, and no grant yet.
    async fn rig(name: &str) -> Rig {
        use axum::{
            Json, Router,
            extract::{Query, State},
            http::StatusCode,
            routing::{get, post},
        };
        use base64::Engine;
        type St = (Arc<std::sync::Mutex<Fake>>, Arc<tokio::sync::Mutex<()>>, mpsc::UnboundedSender<()>);

        let (akeys, aroot) = device("a1", Kind::Browser);
        let dkeys = DeviceKeys::generate();
        let mut dcert = Cert::new(&dkeys, "a1", Kind::Daemon, "box");
        dcert.sign_with(&akeys);
        let (bea, broot) = device("b1", Kind::Browser);
        let phone = p256::SecretKey::from_slice(&[7; 32]).unwrap();
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let mut sub = PushSub {
            v: 1,
            account: "b1".into(),
            device: String::new(),
            endpoint: "https://push.test/b1".into(),
            p256dh: b64.encode(phone.public_key().to_sec1_bytes()),
            auth: b64.encode([7u8; 16]),
            at: now_ms(),
            sig: String::new(),
        };
        sub.sign_with(&bea);
        let fake = Arc::new(std::sync::Mutex::new(Fake {
            own: vec![aroot.clone(), dcert.clone()],
            peer: Some(broot),
            subs: vec![sub],
            ..Default::default()
        }));
        let hold: Arc<tokio::sync::Mutex<()>> = Default::default();
        let (hit, at_peers) = mpsc::unbounded_channel();

        #[derive(Deserialize)]
        struct Accounts {
            accounts: String,
        }
        let app = Router::new()
            .route(
                "/api/daemon/trust",
                get(|State((f, _, _)): State<St>| async move {
                    let f = f.lock().unwrap();
                    let mut v = serde_json::json!({ "certs": f.own, "revocations": f.revocations });
                    if let Some(flags) = &f.flags {
                        v["flags"] = flags.clone();
                    }
                    Json(v)
                }),
            )
            .route(
                "/api/daemon/peers",
                get(|State((f, hold, hit)): State<St>, Query(q): Query<Accounts>| async move {
                    let _ = hit.send(());
                    drop(hold.lock().await);
                    let f = f.lock().unwrap();
                    let mut out = serde_json::Map::new();
                    for a in q.accounts.split(',') {
                        if a == "b1" && f.routed {
                            out.insert(
                                a.into(),
                                serde_json::json!({ "name": "bea", "certs": [f.peer], "revocations": [] }),
                            );
                        }
                    }
                    Json(serde_json::Value::Object(out))
                }),
            )
            .route(
                "/api/daemon/access",
                post(|State((f, _, _)): State<St>, Json(b): Json<serde_json::Value>| async move {
                    f.lock().unwrap().published = serde_json::from_value(b["accounts"].clone()).unwrap();
                    Json(serde_json::json!({}))
                }),
            )
            .route(
                "/api/daemon/push-subs",
                get(|State((f, _, _)): State<St>| async move {
                    let f = f.lock().unwrap();
                    let listed = |a: &str| f.roles.as_ref().is_some_and(|r| r.get(a).is_some());
                    let served = |a: &str| a == "a1" || (f.routed && f.published.iter().any(|p| p == a)) || listed(a);
                    let subs: Vec<&PushSub> = f.subs.iter().filter(|s| served(&s.account)).collect();
                    let mut v = serde_json::json!({ "subs": subs });
                    if !f.before_roles {
                        v["roles"] = f.roles.clone().unwrap_or_else(|| {
                            let mut r = serde_json::json!({ "a1": "owner" });
                            for a in f.published.iter().filter(|_| f.routed) {
                                r[a.as_str()] = "guest".into();
                            }
                            r
                        });
                    }
                    Json(v)
                }),
            )
            .route(
                "/api/daemon/push",
                post(|State((f, _, _)): State<St>, Json(b): Json<serde_json::Value>| async move {
                    let mut f = f.lock().unwrap();
                    let endpoint = b["endpoint"].as_str().unwrap_or_default().to_owned();
                    let Some(s) = f.subs.iter().find(|s| s.endpoint == endpoint) else {
                        return StatusCode::NOT_FOUND;
                    };
                    let listed = f.roles.as_ref().is_some_and(|r| r.get(&s.account).is_some());
                    if s.account != "a1" && !(f.routed && f.published.contains(&s.account)) && !listed {
                        return StatusCode::FORBIDDEN;
                    }
                    let body = base64::engine::general_purpose::STANDARD
                        .decode(b["body"].as_str().unwrap_or_default())
                        .unwrap();
                    f.relayed.push((endpoint, body));
                    StatusCode::OK
                }),
            )
            .with_state((fake.clone(), hold.clone(), hit));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });

        let dir = std::env::temp_dir().join(format!("arugula-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dkeys.save(&dir.join(KEY_FILE)).unwrap();
        let saved = Saved {
            url,
            root: Root::Control(ByControl::new(1, None)),
            cert: dcert,
            certs: vec![],
            revocations: vec![],
            kind: MachineKind::Personal,
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };
        write_saved(&dir, &saved).unwrap();
        let acl = Arc::new(Acl::open(&dir));
        Rig { dir, fake, hold, at_peers, acl, bea, phone }
    }

    impl Rig {
        /// A daemon on it, its loop running (no relay socket: a socket
        /// would nudge it too, and the test wants only its own pokes), and
        /// its first refreshes over: none left to refresh by chance.
        async fn daemon(&self) -> Arc<Control> {
            let c = Control::new(&self.dir, vec![], String::new(), self.acl.clone(), false);
            c.run(|| {}, |_| crate::task::spawn(std::future::pending()), |_| {});
            assert!(c.refresh_now(REFRESH_WAIT).await, "the first refresh");
            tokio::time::sleep(Duration::from_millis(300)).await;
            c
        }

        /// The owner shares session 1 with Bea, as `account:b1`.
        fn grant(&self) {
            let root = self.bea.id();
            self.acl.set_full(1, "account:b1", "bea", Some(Role::Editor), "owner", None, Some(root)).unwrap();
        }

        /// What Bea's phone got, decrypted as a browser would (RFC 8291).
        fn opened(&self) -> Vec<serde_json::Value> {
            use aes_gcm::{Aes128Gcm, KeyInit, aead::Aead};
            use hkdf::Hkdf;
            use sha2::Sha256;
            let f = self.fake.lock().unwrap();
            f.relayed
                .iter()
                .map(|(_, body)| {
                    let (salt, rest) = body.split_at(16);
                    let id_len = rest[4] as usize;
                    let (as_public, sealed) = rest[5..].split_at(id_len);
                    let shared = p256::ecdh::diffie_hellman(
                        self.phone.to_nonzero_scalar(),
                        p256::PublicKey::from_sec1_bytes(as_public).unwrap().as_affine(),
                    );
                    let mut info = b"WebPush: info\0".to_vec();
                    info.extend_from_slice(&self.phone.public_key().to_sec1_bytes());
                    info.extend_from_slice(as_public);
                    let mut ikm = [0u8; 32];
                    Hkdf::<Sha256>::new(Some(&[7u8; 16]), shared.raw_secret_bytes().as_ref())
                        .expand(&info, &mut ikm)
                        .unwrap();
                    let prk = Hkdf::<Sha256>::new(Some(salt), &ikm);
                    let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
                    prk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).unwrap();
                    prk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
                    let mut plain = Aes128Gcm::new_from_slice(&cek).unwrap().decrypt(&nonce.into(), sealed).unwrap();
                    assert_eq!(plain.pop(), Some(2));
                    serde_json::from_slice(&plain).unwrap()
                })
                .collect()
        }
    }

    fn to_bea(p: &Principal) -> bool {
        p.id() == "account:b1"
    }

    /// #347: the flags control sends for the account and team apply under
    /// this machine's own, follow control's changes, stay when an older
    /// control says nothing of them, and go when the machine leaves.
    #[tokio::test]
    async fn control_pushes_labs_flags_and_the_machine_overrides() {
        use arugula_proto::flags::{self, CHANT_WORKSPACES, SANDBOX_PROVIDERS, STUDIO, Source};
        let r = rig("flags").await;
        // `vms`, the flag's old name (aru-117), as a control from before
        // the rename pushes it.
        r.fake.lock().unwrap().flags =
            Some(serde_json::json!({ "account": { "vms": false }, "team": { "workspaces": true, "vms": true } }));
        let c = r.daemon().await;
        assert!(
            flags::get(&r.dir, CHANT_WORKSPACES)
                && !flags::get(&r.dir, SANDBOX_PROVIDERS)
                && !flags::get(&r.dir, STUDIO)
        );
        let source = |name| flags::explain(&r.dir).into_iter().find(|(f, _)| f.name == name).unwrap().1.source;
        assert_eq!((source(CHANT_WORKSPACES), source(SANDBOX_PROVIDERS)), (Source::Team, Source::Account));

        // The machine forces one off; a team change doesn't move it.
        flags::set(&r.dir, CHANT_WORKSPACES, false).unwrap();
        r.fake.lock().unwrap().flags =
            Some(serde_json::json!({ "team": { "workspaces": true, "studio": true, "vms": true } }));
        assert!(c.refresh_now(REFRESH_WAIT).await);
        assert!(!flags::get(&r.dir, CHANT_WORKSPACES) && flags::get(&r.dir, STUDIO));
        // VMs follow the account's word going away: the team's says on.
        assert!(flags::get(&r.dir, SANDBOX_PROVIDERS) && source(SANDBOX_PROVIDERS) == Source::Team);

        // A control from before flags says nothing: what was sent stays.
        r.fake.lock().unwrap().flags = None;
        assert!(c.refresh_now(REFRESH_WAIT).await);
        assert!(flags::get(&r.dir, STUDIO));

        // Leaving control: only the machine's own word is left.
        std::fs::remove_file(r.dir.join(FILE)).unwrap();
        let t = std::time::Instant::now();
        while r.dir.join(flags::CONTROL_FILE).exists() && t.elapsed() < Duration::from_secs(10) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(
            !flags::get(&r.dir, STUDIO)
                && !flags::get(&r.dir, SANDBOX_PROVIDERS)
                && !flags::get(&r.dir, CHANT_WORKSPACES)
        );
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// #347: control refuses the flags only a machine sets, and the daemon
    /// ignores them; both lists are one list, but for `guest-ssh`, retired
    /// into a sharing setting control never writes (native #205), which
    /// control still refuses for daemons from before it.
    #[test]
    fn controls_local_only_flags_are_the_registrys() {
        let mut registry: Vec<&str> =
            arugula_proto::flags::FLAGS.iter().filter(|f| f.local_only).map(|f| f.name).collect();
        registry.insert(0, arugula_proto::sharing::OLD_FLAG);
        assert_eq!(registry, wire::LOCAL_ONLY_FLAGS);
        assert!(arugula_proto::flags::retired(arugula_proto::sharing::OLD_FLAG).is_some());
    }

    /// aru-117: control's renamed flags are the registry's, so what it
    /// stores, takes and pushes under an old name is what the daemon reads;
    /// but for `forges`, whose flag left Labs (native #523): control keeps
    /// the pair for daemons from before that, which still have the flag.
    #[test]
    fn controls_flag_aliases_are_the_registrys() {
        let mut registry = arugula_proto::flags::ALIASES.to_vec();
        registry.insert(2, ("forges", "additional-forges"));
        assert_eq!(registry, wire::FLAG_ALIASES);
        assert!(arugula_proto::flags::retired("additional-forges").is_some());
    }

    /// Arugula #1284: a hold keeps the relay's next dial until the last
    /// one is dropped.
    #[tokio::test]
    async fn a_hold_keeps_the_dial_until_dropped() {
        let dir = std::env::temp_dir().join(format!("arugula-dialhold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = Control::new(&dir, vec![], String::new(), Arc::new(Acl::open(&dir)), false);
        let quick = Duration::from_millis(50);
        assert!(tokio::time::timeout(quick, c.dial_held()).await.is_ok(), "nothing holds it");
        let (a, b) = (c.hold_dial(), c.hold_dial());
        assert!(tokio::time::timeout(quick, c.dial_held()).await.is_err(), "held");
        drop(a);
        assert!(tokio::time::timeout(quick, c.dial_held()).await.is_err(), "still held by the other");
        let waiting = tokio::spawn({
            let c = c.clone();
            async move { c.dial_held().await }
        });
        drop(b);
        tokio::time::timeout(Duration::from_secs(5), waiting).await.unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #347: a machine with Developer settings says so to control, which
    /// offers Labs flags on its page only to people with one.
    #[test]
    fn a_machine_with_developer_settings_says_so() {
        let dir = std::env::temp_dir().join(format!("arugula-devfeat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = Control::new(&dir, vec![], String::new(), Arc::new(Acl::open(&dir)), false);
        assert!(!has_feature(&c.features(), wire::DEV_SETTINGS));
        arugula_proto::flags::unlock(&dir).unwrap();
        assert!(has_feature(&c.features(), wire::DEV_SETTINGS));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Native #677: a waiting list a daemon before this one left in
    /// `invites.json` is read once into its own file, so an upgrade loses
    /// none. The host list, which once kept its own invites there (removed
    /// since) and opens after control, deletes the old copy only once the
    /// move is done, and a file in its own shape at once.
    #[test]
    fn an_upgrade_keeps_the_waiting_invites_left_in_invites_json() {
        let dir = std::env::temp_dir().join(format!("arugula-invites-677-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Arc::new(Acl::open(&dir));
        let w = |tag: &str| Waiting {
            who: "account:b1".into(),
            session: Some(1),
            pane: 1,
            title: "alex brought you into api".into(),
            body: "b".into(),
            extra: serde_json::json!({ "tag": tag }),
            at: now_ms(),
        };
        // Before: a daemon that kept the waiting list in invites.json.
        std::fs::write(dir.join("invites.json"), serde_json::to_vec(&[w("invite-old")]).unwrap()).unwrap();
        let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
        assert_eq!(c.invites.lock().unwrap().len(), 1, "the old file's waiting list is read once");

        assert!(dir.join("person-invites.json").exists(), "moved into its own file");
        // The host list opens after control: the moved-out copy goes, the
        // waiting invites stay where control put them.
        let hosts = crate::hosts::Hosts::open(&dir, "geek".into());
        assert!(!dir.join("invites.json").exists(), "the old copy is deleted once moved");
        c.wait_invite(w("invite-new"));
        assert_eq!(c.invites.lock().unwrap().len(), 1, "a newer invite into the same session replaced it");
        drop((c, hosts));

        let c = Control::new(&dir, vec![], String::new(), acl, false);
        let tags: Vec<_> = c.invites.lock().unwrap().iter().map(|w| w.extra["tag"].clone()).collect();
        assert_eq!(tags, ["invite-new"], "the waiting invite is in its own file");
        // An upgrade from a daemon whose invites.json held host invites (the
        // list's own shape): nothing waiting is read from it, and it goes.
        let dir2 = std::env::temp_dir().join(format!("arugula-invites-677b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir2);
        std::fs::create_dir_all(&dir2).unwrap();
        std::fs::write(dir2.join("invites.json"), r#"{"invites":[["abcd",9999999999999]]}"#).unwrap();
        let c2 = Control::new(&dir2, vec![], String::new(), Arc::new(Acl::open(&dir2)), false);
        assert!(c2.invites.lock().unwrap().is_empty() && !dir2.join("person-invites.json").exists());
        let _ = crate::hosts::Hosts::open(&dir2, "geek".into());
        assert!(!dir2.join("invites.json").exists(), "spent host invites are deleted");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// #232: someone just granted (whom control routes here) is reachable
    /// once the next refresh is through, not a minute later: the access
    /// list goes to control before the subscriptions are fetched.
    #[tokio::test]
    async fn a_grant_is_reachable_after_one_refresh() {
        let r = rig("reach").await;
        r.fake.lock().unwrap().routed = true;
        let c = r.daemon().await;
        let nobody = c.push_report(1, "t", "b", None, to_bea).await;
        assert_eq!(nobody, Pushed::default(), "not before the grant");

        r.grant();
        let t = std::time::Instant::now();
        assert!(c.refresh_now(REFRESH_WAIT).await);
        assert!(t.elapsed() < Duration::from_secs(5), "no waiting out the minute: {:?}", t.elapsed());
        let got = c.push_report(1, "Waiting", "on you", Some(serde_json::json!({ "tag": "invite-7" })), to_bea).await;
        assert_eq!(got, Pushed { matched: 1, relayed: 1, refused: 0 });
        let got = c.push_report(4, "Waiting", "again", None, to_bea).await;
        assert_eq!(got.relayed, 1);
        let tags: Vec<_> = r.opened().iter().map(|n| n["tag"].as_str().unwrap().to_owned()).collect();
        assert_eq!(tags, ["invite-7", "pane-4"], "the caller's tag, else the pane's");

        // Control stops routing her here (she turned it down, say) before
        // this daemon heard: the push still matched, and was refused.
        r.fake.lock().unwrap().routed = false;
        let got = c.push_report(1, "t", "b", None, to_bea).await;
        assert_eq!(got, Pushed { matched: 1, relayed: 0, refused: 1 });
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A subscription from a browser with no device key (aru-141), as
    /// control stores one: nobody's signature.
    fn unsigned(r: &Rig, account: &str, endpoint: &str) -> PushSub {
        let mut s = r.fake.lock().unwrap().subs[0].clone();
        s.account = account.into();
        s.endpoint = endpoint.into();
        s.device = String::new();
        s.sig = String::new();
        s
    }

    /// aru-141 (#1000): a subscription nobody signed reaches its person
    /// once control says their account may reach this machine, as the role
    /// it says; with no `roles` (a control from before them), it doesn't.
    #[tokio::test]
    async fn unsigned_subscriptions_count_on_controls_word() {
        let r = rig("push-unsigned").await;
        let subs = ["a1", "b1", "c1"].map(|a| unsigned(&r, a, &format!("https://push.test/{a}")));
        r.fake.lock().unwrap().subs = subs.to_vec();
        r.fake.lock().unwrap().before_roles = true;
        let c = r.daemon().await;
        r.grant();
        assert!(c.refresh_now(REFRESH_WAIT).await);
        let owner = |p: &Principal| p.is_owner();
        assert_eq!(c.push_report(1, "t", "b", None, owner).await, Pushed::default(), "a control from before roles");
        assert_eq!(c.push_report(1, "t", "b", None, to_bea).await, Pushed::default());

        // Control lists who may reach the machine: the owner as `owner`,
        // Bea as an editor; `c1` isn't listed, so isn't anyone here.
        r.fake.lock().unwrap().before_roles = false;
        r.fake.lock().unwrap().roles = Some(serde_json::json!({ "a1": "owner", "b1": "editor" }));
        assert!(c.refresh_now(REFRESH_WAIT).await);
        let got = c.push_report(1, "Waiting", "on you", None, owner).await;
        assert_eq!(got, Pushed { matched: 1, relayed: 1, refused: 0 }, "the owner's browser");
        let got = c.push_report(2, "Waiting", "on you", None, to_bea).await;
        assert_eq!(got, Pushed { matched: 1, relayed: 1, refused: 0 }, "Bea's, as account:b1");
        let relayed: Vec<String> = r.fake.lock().unwrap().relayed.iter().map(|(e, _)| e.clone()).collect();
        assert_eq!(relayed, ["https://push.test/a1", "https://push.test/b1"]);
        let e = c.enrolled().unwrap();
        assert!(!e.push.iter().any(|(_, s)| s.account == "c1"), "nobody control didn't list");

        // Control stops listing Bea: the next refresh drops hers.
        r.fake.lock().unwrap().roles = Some(serde_json::json!({ "a1": "owner" }));
        assert!(c.refresh_now(REFRESH_WAIT).await);
        assert_eq!(c.push_report(1, "t", "b", None, to_bea).await, Pushed::default());
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// #2307: waking a hand (S33) finds the owner's subscription by the
    /// device its page named, signed or not; someone else's subscription
    /// naming the same device, which nobody signs now, isn't woken.
    #[tokio::test]
    async fn a_hand_is_woken_through_the_owners_subscription_only() {
        let r = rig("push-hand").await;
        let mut own = unsigned(&r, "a1", "https://push.test/a1-phone");
        own.device = "phone-1".into();
        let mut claimed = unsigned(&r, "b1", "https://push.test/b1-claims");
        claimed.device = "phone-1".into();
        r.fake.lock().unwrap().subs = vec![own, claimed];
        r.fake.lock().unwrap().roles = Some(serde_json::json!({ "a1": "owner", "b1": "editor" }));
        let c = r.daemon().await;
        assert_eq!(c.enrolled().unwrap().push.len(), 2, "both taken, for their own panes");
        assert!(!c.push_device("phone-2", serde_json::json!({ "hand": true })), "no subscription names it");
        assert!(c.push_device("phone-1", serde_json::json!({ "hand": true })));
        let relayed = || -> Vec<String> { r.fake.lock().unwrap().relayed.iter().map(|(e, _)| e.clone()).collect() };
        let t = std::time::Instant::now();
        while relayed().is_empty() && t.elapsed() < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(relayed(), ["https://push.test/a1-phone"]);
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// #2307: a subscription is its person's only on control's word, on a
    /// machine that pinned the account's root too: a signature by a device
    /// it trusts takes nothing without `roles`, and doesn't change whose
    /// it is with them.
    #[test]
    fn a_subscription_is_whoever_control_says() {
        use arugula_control_wire::machine_token::TokenRole;
        let ends = |got: &[(Principal, PushSub)]| -> Vec<(String, String)> {
            got.iter().map(|(p, s)| (p.id().to_owned(), s.endpoint.clone())).collect()
        };
        let (rk, root) = device("a1", Kind::Browser);
        let dk = DeviceKeys::generate();
        let mut dcert = Cert::new(&dk, "a1", Kind::Daemon, "box");
        dcert.sign_with(&rk);
        let saved = Saved {
            url: "http://control.test".into(),
            root: Root::Pinned(Trust { account: "a1".into(), root: root.device.clone() }),
            cert: dcert,
            certs: vec![root.clone()],
            revocations: vec![],
            kind: MachineKind::Personal,
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };
        let dir = std::env::temp_dir().join(format!("arugula-push-signed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let e = Enrolled::build(saved, Arc::new(dk), &Acl::open(&dir), false, false);
        let sub = |account: &str, endpoint: &str| PushSub {
            v: 1,
            account: account.into(),
            device: String::new(),
            endpoint: endpoint.into(),
            p256dh: "AAAA".into(),
            auth: "BBBB".into(),
            at: 1,
            sig: String::new(),
        };
        let mut signed = sub("a1", "https://push.test/signed");
        signed.sign_with(&rk);
        let unsigned = sub("a1", "https://push.test/unsigned");
        let got = Control::taken_subs(
            &e,
            wire::PushSubs { subs: vec![signed.clone(), unsigned.clone()], roles: Default::default() },
        );
        assert!(got.is_empty(), "without roles, none: signed or not");

        let roles = [("a1".to_owned(), TokenRole::Owner)].into();
        let got = Control::taken_subs(&e, wire::PushSubs { subs: vec![signed.clone(), unsigned.clone()], roles });
        assert_eq!(
            ends(&got),
            [
                ("owner".into(), "https://push.test/signed".into()),
                ("owner".into(), "https://push.test/unsigned".into())
            ],
            "signed or not, the owner's"
        );
        let roles = [("a1".to_owned(), TokenRole::Viewer), ("g1".to_owned(), TokenRole::Guest)].into();
        let guest = sub("g1", "https://push.test/guest");
        let got = Control::taken_subs(&e, wire::PushSubs { subs: vec![signed, guest], roles });
        assert_eq!(
            ends(&got),
            [
                ("account:a1".into(), "https://push.test/signed".into()),
                ("account:g1".into(), "https://push.test/guest".into())
            ],
            "the role control gives, whoever signed it; a guest is their account"
        );

        // Joined on control's word, no device is trusted: control's word is all.
        let (bk, bsaved) = by_control(None);
        let be = Enrolled::build(bsaved, Arc::new(bk), &Acl::open(&dir), false, false);
        let subs = vec![sub("acct1", "https://push.test/own"), sub("other", "https://push.test/other")];
        let got = Control::taken_subs(&be, wire::PushSubs { subs: subs.clone(), roles: Default::default() });
        assert!(got.is_empty(), "a control from before roles: none");
        let roles = [("acct1".to_owned(), TokenRole::Owner)].into();
        let got = Control::taken_subs(&be, wire::PushSubs { subs, roles });
        assert_eq!(ends(&got), [("owner".into(), "https://push.test/own".into())]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_role_is_the_principal_a_token_would_be() {
        use arugula_control_wire::machine_token::TokenRole;
        assert!(role_principal(TokenRole::Owner, "a1", false, true).is_owner());
        assert!(role_principal(TokenRole::Editor, "a1", true, false).is_owner(), "a hosted machine's editor (M184)");
        // A team owner on a teammate's machine is a teammate (Arugula #1180).
        assert_eq!(role_principal(TokenRole::Owner, "b1", false, false).id(), "account:b1");
        for r in [TokenRole::Editor, TokenRole::Viewer, TokenRole::Guest] {
            assert_eq!(role_principal(r, "b1", false, true).id(), "account:b1");
        }
    }

    /// The trap (#232): a refresh already under way when `refresh_now` is
    /// called may have read the grants before the new one; it doesn't
    /// count. The one after does.
    #[tokio::test]
    async fn refresh_now_waits_for_a_refresh_that_started_after_it() {
        let mut r = rig("trap").await;
        r.fake.lock().unwrap().routed = true;
        let c = r.daemon().await;
        while r.at_peers.try_recv().is_ok() {}

        // One under way, past reading the grants; then the grant.
        let held = r.hold.clone().lock_owned().await;
        c.poke();
        r.at_peers.recv().await.unwrap();
        r.grant();
        let c2 = c.clone();
        let waiting = crate::task::spawn(async move { c2.refresh_now(REFRESH_WAIT).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!waiting.is_finished());
        drop(held);

        assert!(waiting.await.unwrap());
        assert_eq!(c.push_report(1, "t", "b", None, to_bea).await.matched, 1, "the refresh that saw the grant");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A leave while a refresh is under way is noticed when it's over, and
    /// the refresh doesn't write `control.json` back. The loop used to take
    /// the file's stamp after every refresh, so a removal in the middle of
    /// one looked like nothing changed: the daemon stayed joined until a
    /// restart (the desktop app's join test, whose leave came 3 s after
    /// the join, as the first refresh's retry went out).
    #[tokio::test]
    async fn a_leave_during_a_refresh_is_noticed() {
        let mut r = rig("leave-mid-refresh").await;
        let c = r.daemon().await;
        while r.at_peers.try_recv().is_ok() {}

        let held = r.hold.clone().lock_owned().await;
        c.poke();
        r.at_peers.recv().await.unwrap();
        std::fs::remove_file(r.dir.join(FILE)).unwrap();
        // Something the refresh would save: it mustn't join again by it.
        r.fake.lock().unwrap().routed = true;
        r.grant();
        drop(held);

        let t = std::time::Instant::now();
        while c.enrolled().is_some() && t.elapsed() < Duration::from_secs(10) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(c.enrolled().is_none(), "the daemon noticed it left");
        assert!(!r.dir.join(FILE).exists(), "and the refresh didn't save it again");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A join saved after the daemon read its state, but before the watcher
    /// first ran, is noticed: a hosted box enrolls as it starts, and its
    /// watcher used to take the joined file as where it started, so the
    /// daemon never knew it was in (its runs never pulled, its agents'
    /// turns refused).
    #[tokio::test]
    async fn a_join_saved_before_the_watcher_runs_is_noticed() {
        let r = rig("join-before-watch").await;
        let aside = r.dir.join(format!("{FILE}.aside"));
        std::fs::rename(r.dir.join(FILE), &aside).unwrap();
        let c = Control::new(&r.dir, vec![], String::new(), r.acl.clone(), false);
        assert!(c.enrolled().is_none());
        std::fs::rename(&aside, r.dir.join(FILE)).unwrap();
        c.run(|| {}, |_| crate::task::spawn(std::future::pending()), |_| {});
        let t = std::time::Instant::now();
        while c.enrolled().is_none() && t.elapsed() < Duration::from_secs(10) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(c.enrolled().is_some(), "the daemon noticed it joined");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// A join Getting started saved counts at once (Arugula #284), with no
    /// watcher round in between: Getting started clears its code right
    /// after, and a page that looked then saw neither a code nor a join,
    /// and stopped looking.
    #[tokio::test]
    async fn a_join_this_daemon_saved_counts_at_once() {
        let r = rig("saved-join").await;
        let aside = r.dir.join(format!("{FILE}.aside"));
        std::fs::rename(r.dir.join(FILE), &aside).unwrap();
        let c = Control::new(&r.dir, vec![], String::new(), r.acl.clone(), false);
        // The watcher runs, but never gets a turn before the check.
        c.run(|| {}, |_| crate::task::spawn(std::future::pending()), |_| {});
        assert!(c.enrolled().is_none());
        std::fs::rename(&aside, r.dir.join(FILE)).unwrap();
        c.saved_join();
        assert!(c.enrolled().is_some(), "joined as soon as it's saved");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// Only a refresh that went through counts (#232): not a reload or a
    /// change of trust (`changed`), and not one that failed. With control
    /// unreachable, `refresh_now` gives up after the timeout.
    #[tokio::test]
    async fn only_a_refresh_counts_and_an_unreachable_control_times_out() {
        let r = rig("generation").await;
        let c = Control::new(&r.dir, vec![], String::new(), r.acl.clone(), false);
        let changed = *c.changed.borrow();
        c.reload();
        c.install(c.enrolled().map(|e| Enrolled::build(e.saved.clone(), e.keys.clone(), &r.acl, false, false)));
        assert!(*c.changed.borrow() > changed);
        assert_eq!(*c.refreshed.borrow(), 0, "not by reload or install");
        c.refresh().await.unwrap();
        assert_eq!(*c.refreshed.borrow(), 1, "by a refresh");

        // Control gone: every refresh fails, so none counts.
        let mut saved = read_saved(&r.dir).unwrap().unwrap();
        saved.url = "http://127.0.0.1:1".into();
        write_saved(&r.dir, &saved).unwrap();
        c.reload();
        assert!(c.refresh().await.is_err());
        assert_eq!(*c.refreshed.borrow(), 1);
        c.run(|| {}, |_| crate::task::spawn(std::future::pending()), |_| {});
        let t = std::time::Instant::now();
        assert!(!c.refresh_now(Duration::from_millis(500)).await);
        assert!(t.elapsed() >= Duration::from_millis(500));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// #233: a waiting invite goes out after the refresh that finds its
    /// person reachable, once; one that waited a day stops waiting,
    /// unpushed, as does one whose share is gone. A second invite into the
    /// same session replaces the first. Kept across restarts.
    #[tokio::test]
    async fn waiting_invites_go_once_or_stop_after_a_day() {
        let r = rig("waiting").await;
        let c = r.daemon().await;
        // Shared with session 1 (not yet routed by control); never with 2.
        r.grant();
        let w = |at, session, tag: &str| Waiting {
            who: "account:b1".into(),
            session: Some(session),
            pane: 1,
            title: "alex brought you into api".into(),
            body: "b".into(),
            extra: serde_json::json!({ "tag": tag }),
            at,
        };
        c.wait_invite(w(now_ms() - INVITE_WAIT_MS - 1, 3, "invite-old"));
        c.wait_invite(w(now_ms(), 1, "invite-first"));
        c.wait_invite(w(now_ms(), 1, "invite-new"));
        c.wait_invite(w(now_ms(), 2, "invite-revoked"));
        assert_eq!(c.invites.lock().unwrap().len(), 3, "the second into session 1 replaced the first");
        c.retry_invites().await;
        let left: Vec<_> = c.invites.lock().unwrap().iter().map(|w| w.extra["tag"].clone()).collect();
        assert_eq!(left, ["invite-new"], "the old one and the revoked one stopped waiting");
        let kept = Control::new(&r.dir, vec![], String::new(), r.acl.clone(), false);
        assert_eq!(kept.invites.lock().unwrap().len(), 1, "kept in person-invites.json");

        r.fake.lock().unwrap().routed = true;
        assert!(c.refresh_now(REFRESH_WAIT).await);
        let t = std::time::Instant::now();
        while r.opened().is_empty() && t.elapsed() < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let tags: Vec<_> = r.opened().iter().map(|n| n["tag"].as_str().unwrap().to_owned()).collect();
        assert_eq!(tags, ["invite-new"]);
        assert!(c.invites.lock().unwrap().is_empty());
        assert!(c.refresh_now(REFRESH_WAIT).await);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(r.opened().len(), 1, "once");
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    /// #330: control says this machine's key was removed from its account.
    /// The join sets the old key and enrollment aside, asks with a new key,
    /// and, back in the same account, saves it without asking again.
    #[tokio::test]
    async fn a_removed_key_is_set_aside_and_a_new_one_joins() {
        use axum::{
            Json, Router,
            http::StatusCode,
            routing::{get, post},
        };
        let (root_keys, mut root) = device("a", Kind::Browser);
        root.approver = root.device.clone();
        root.sig = hex::encode(root_keys.signature(root.body().as_bytes()));
        let dir = std::env::temp_dir().join(format!("arugula-join-removed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Joined before, with a key a browser has since removed.
        let old = DeviceKeys::load_or_create(&dir.join(KEY_FILE)).unwrap();
        let mut old_cert = Cert::new(&old, "a", Kind::Daemon, "box");
        old_cert.sign_with(&root_keys);
        let saved = Saved {
            url: String::new(),
            root: Root::Pinned(Trust { account: "a".into(), root: root.device.clone() }),
            cert: old_cert,
            certs: vec![root.clone()],
            revocations: vec![],
            kind: MachineKind::Personal,
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };

        write_saved(&dir, &saved).unwrap();

        let asked: Arc<std::sync::Mutex<Vec<Cert>>> = Default::default();
        let (a1, a2) = (asked.clone(), asked.clone());
        let (old_id, root2, root_keys) = (old.id(), root.clone(), Arc::new(root_keys));
        let gone = |by: Option<&str>| {
            let mut v = serde_json::json!({ "error": "this machine was removed from its account on 2026-10-03 by laptop, so its key can't join again: it needs a new key" });
            if let Some(by) = by {
                v["removed"] = serde_json::json!({ "at": 1_790_000_000_000u64, "by": by });
            }
            (StatusCode::GONE, Json(v))
        };
        let app = Router::new()
            .route("/control.json", get(|| async { Json(serde_json::json!({ "daemon_auth": 2 })) }))
            .route("/api/daemon/trust", get(move || async move { gone(None) }))
            .route("/api/daemon/push-subs", get(move || async move { gone(None) }))
            .route(
                "/api/join",
                post(move |Json(b): Json<serde_json::Value>| async move {
                    let c: Cert = serde_json::from_value(b["cert"].clone()).unwrap();
                    a1.lock().unwrap().push(c.clone());
                    if c.device == old_id {
                        return gone(Some("laptop"));
                    }
                    (
                        StatusCode::OK,
                        Json(serde_json::json!({ "code": join_code(&c), "poll": "p", "expires_in_secs": 60 })),
                    )
                }),
            )
            .route(
                "/api/join/{code}",
                get(move || async move {
                    let mut c = a2.lock().unwrap().last().cloned().unwrap();
                    c.account = "a".into();
                    c.sign_with(&root_keys);
                    Json(serde_json::json!({
                        "approved": true, "cert": c, "trust": { "account": "a", "root": root2.device },
                        "certs": [root2], "revocations": [],
                    }))
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        let mut s = read_saved(&dir).unwrap().unwrap();
        s.url = url.clone();
        write_saved(&dir, &s).unwrap();

        // The old key asks once and is told; the new one gets the code.
        let p = join_start(&url, "box", None, &dir, "a test").await.unwrap();
        let r = p.renewed.clone().expect("renewed");
        assert_eq!(r.by.as_deref(), Some("laptop"));
        assert_eq!(r.at, Some(1_790_000_000_000));
        assert_eq!(r.old_key, fingerprint(&old.id()));
        assert_eq!(r.root.as_deref(), Some("a"));
        let new = DeviceKeys::load(&dir.join(KEY_FILE)).unwrap();
        assert_ne!(new.id(), old.id());
        assert_eq!(r.new_key, fingerprint(&new.id()));
        assert_eq!(p.code, join_code(&Cert::new(&new, "", Kind::Daemon, "box")));
        let ids: Vec<String> = asked.lock().unwrap().iter().map(|c| c.device.clone()).collect();
        assert_eq!(ids, [old.id(), new.id()]);
        // Kept aside, not deleted: the old key and what it was enrolled as.
        assert_eq!(DeviceKeys::load(Path::new(&r.kept)).unwrap().id(), old.id());
        assert!(read_saved(&dir).unwrap().is_none());
        let kept: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".removed-"))
            .collect();
        assert_eq!(kept.len(), 2, "{kept:?}");
        let rejoining = r.root.unwrap();
        let a = join_finish(p).await.unwrap();
        assert!(a.is_account(&rejoining));

        // `arugulad join` does it all, and back in the same account it
        // doesn't ask (stdin has nothing to say here).
        std::fs::write(dir.join(KEY_FILE), std::fs::read(&r.kept).unwrap()).unwrap();
        write_saved(&dir, &s).unwrap();
        join(&url, "box", None, None, &dir).await.unwrap();
        let now = read_saved(&dir).unwrap().unwrap();
        assert_ne!(now.cert.device, old.id());
        assert_eq!(now.cert.account, "a");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #329: one join at a time on a machine. A second way in is told which
    /// code is waiting and where to approve it; a lock whose process is gone
    /// doesn't count.
    #[tokio::test]
    async fn one_join_at_a_time_on_a_machine() {
        use axum::{Json, Router, routing::post};
        let app = Router::new().route(
            "/api/join",
            post(|Json(b): Json<serde_json::Value>| async move {
                let c: Cert = serde_json::from_value(b["cert"].clone()).unwrap();
                Json(serde_json::json!({ "code": join_code(&c), "poll": "p", "expires_in_secs": 900 }))
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        let dir = std::env::temp_dir().join(format!("arugula-join-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let first = join_start(&url, "box", None, &dir, "Getting started").await.unwrap();
        let held = JoinLock::held(&dir).unwrap();
        assert!(held.mine() && held.code.as_deref() == Some(first.code.as_str()));
        let e = join_start(&url, "box", None, &dir, "`arugulad join`").await.err().unwrap().to_string();
        assert!(e.contains("Getting started") && e.contains(&first.code) && e.contains(&first.approve_url()), "{e}");
        // Ended (approved, failed, or given up): the next one may ask.
        drop(first);
        assert!(JoinLock::held(&dir).is_none());
        let second = join_start(&url, "box", None, &dir, "`arugulad join`").await.unwrap();
        drop(second);

        // A CLI stopped with Ctrl-C leaves its lock behind: it doesn't count.
        let gone = JoinLockInfo {
            pid: 999_999_999,
            by: "`arugulad join`".into(),
            code: Some("AAAAA-AAAAA".into()),
            approve: None,
            expires_ms: now_ms() + 600_000,
        };
        std::fs::write(dir.join(JOIN_LOCK), serde_json::to_vec(&gone).unwrap()).unwrap();
        assert!(JoinLock::held(&dir).is_none());
        join_start(&url, "box", None, &dir, "Getting started").await.unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Arugula #2308: a move a device signed isn't taken, the account's own
    /// root's included: nothing here checks a device's signature now. One
    /// on control's word is
    /// (`a_daemon_takes_a_move_on_controls_word`).
    #[test]
    fn a_daemon_takes_no_move_a_device_signed() {
        let (keys, root) = device("a", Kind::Browser);
        let (_, saved) = by_control(None);
        let mut saved = Saved { cert: Cert { account: "a".into(), ..saved.cert.clone() }, ..saved };
        let pin = TeamPin { team: "t1".into(), founder: "a".into(), founder_root: root.device.clone() };
        let d = saved.cert.device.clone();
        assert!(!take_move(&mut saved, mv(&keys, &root, &d, Some(&pin), 5)));
        assert_eq!((saved.team_pin(), saved.moved_at), (None, 0));
    }

    /// aru-141 (Arugula #1004): a move on control's word, which a person
    /// with no device key made, is taken, on a machine that pinned its
    /// account's root and on one that joined on control's word; an older
    /// one of control's is still a replay, and a signed move that isn't
    /// is still refused.
    #[test]
    fn a_daemon_takes_a_move_on_controls_word() {
        let (_, root) = device("a", Kind::Browser);
        let (_, daemon) = device("a", Kind::Daemon);
        let (mkeys, mallory) = device("m", Kind::Browser);
        let pin = TeamPin { team: "t1".into(), founder: "o".into(), founder_root: "r".into() };
        let unsigned =
            |team: Option<&TeamPin>, at| Move { team: team.cloned(), at, by: String::new(), sig: String::new() };
        for root in [
            Root::Pinned(Trust { account: "a".into(), root: root.device.clone() }),
            Root::Control(ByControl::new(1, None)),
        ] {
            let mut saved = Saved {
                url: String::new(),
                root,
                cert: daemon.clone(),
                certs: vec![],
                revocations: vec![],
                kind: MachineKind::Personal,
                peers: Default::default(),
                shared_teams: Default::default(),
                held_teams: Default::default(),
                held_peers: Default::default(),
                login: String::new(),
                moved_at: 0,
            };
            let d = daemon.device.as_str();
            take_move(&mut saved, unsigned(Some(&pin), 5));
            assert_eq!((saved.team_pin(), saved.moved_at), (Some(&pin), 5));
            take_move(&mut saved, mv(&mkeys, &mallory, d, None, 6));
            assert_eq!(saved.team_pin(), Some(&pin), "not a move someone else signed");
            take_move(&mut saved, unsigned(None, 4));
            assert_eq!(saved.team_pin(), Some(&pin), "an older one is a replay");
            take_move(&mut saved, unsigned(None, 7));
            assert_eq!((saved.team_pin(), saved.moved_at), (None, 7));
        }
    }

    /// Arugula issue iss_d8ce0c357cf0902c51dec39378ef7a1b: a move into a
    /// team (from none, or from another) turns typing through control off
    /// before it counts, as a team join does, unless the owner said; a move
    /// out of one, a replay or one refused changes nothing.
    #[test]
    fn a_move_into_a_team_turns_typing_off_unless_the_owner_said() {
        use arugula_proto::sharing::{remote_input, remote_input_said, set_remote_input};
        let (_, daemon) = device("a", Kind::Daemon);
        let (mkeys, mallory) = device("m", Kind::Browser);
        let pin = |team: &str| TeamPin { team: team.into(), founder: "o".into(), founder_root: "r".into() };
        let unsigned = |team: Option<TeamPin>, at| Move { team, at, by: String::new(), sig: String::new() };
        let dir = std::env::temp_dir().join(format!("arugula-move-typing-{}", std::process::id()));
        let fresh = || {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
        };
        // As a refresh takes one: the move, then typing before it's saved.
        let take = |saved: &mut Saved, m: Move| {
            let into = take_move(saved, m);
            if into {
                remote_input_as_moved(&dir).unwrap();
            }
            into
        };
        let mut saved = Saved {
            url: String::new(),
            root: Root::Control(ByControl::new(1, None)),
            cert: daemon.clone(),
            certs: vec![],
            revocations: vec![],
            kind: MachineKind::Personal,
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };
        let personal = saved.clone();
        let d = daemon.device.as_str();

        // A solo machine, joined with typing on as unsaid, moved into a team.
        fresh();
        assert!(!take(&mut saved, mv(&mkeys, &mallory, d, Some(&pin("t1")), 5)), "refused");
        assert_eq!((remote_input_said(&dir), remote_input(&dir)), (None, true));
        assert!(take(&mut saved, unsigned(Some(pin("t1")), 5)));
        assert_eq!((remote_input_said(&dir), remote_input(&dir)), (Some(false), false));
        // The owner turns it on in the team; moving between teams keeps it.
        set_remote_input(&dir, true).unwrap();
        assert!(take(&mut saved, unsigned(Some(pin("t2")), 6)));
        assert_eq!(remote_input_said(&dir), Some(true), "said: as it was");
        // Out of the team, and a replay of the move in: nothing.
        fresh();
        assert!(!take(&mut saved, unsigned(None, 7)), "out of a team");
        assert!(!take(&mut saved, unsigned(Some(pin("t1")), 5)), "a replay");
        assert_eq!(remote_input_said(&dir), None);

        // Said off before the move: off, as it was.
        let mut saved = personal;
        fresh();
        set_remote_input(&dir, false).unwrap();
        assert!(take(&mut saved, unsigned(Some(pin("t1")), 5)));
        assert_eq!(remote_input_said(&dir), Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// M180: on a hosted workspace a team project's editors get in as the
    /// owner (full use, Jake 2026-10-21) and viewers as viewers; on a team
    /// machine an editor stays an editor.
    #[test]
    fn a_hosted_workspaces_editors_have_full_use() {
        let (_, owner) = device("o", Kind::Browser);
        let (_, editor) = device("e", Kind::Browser);
        let (_, viewer) = device("v", Kind::Browser);
        let (_, this) = device("o", Kind::Daemon);
        let member = |account: &str, root: &Cert, role| arugula_e2e::team::Member {
            account: account.into(),
            root: root.device.clone(),
            role,
            name: account.into(),
        };
        let roster = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version: 1,
            at: 1,
            members: vec![
                member("o", &owner, TeamRole::Owner),
                member("e", &editor, TeamRole::Editor),
                member("v", &viewer, TeamRole::Viewer),
            ],
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        let team_saved = Saved {
            url: String::new(),
            root: Root::Pinned(Trust { account: "o".into(), root: owner.device.clone() }),
            cert: this,
            certs: vec![],
            revocations: vec![],
            kind: MachineKind::Team(InTeam {
                pin: TeamPin { team: "t1".into(), founder: "o".into(), founder_root: owner.device.clone() },
                roster: Some(roster),
                names: Default::default(),
                locked: false,
            }),
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };
        let key = arugula_e2e::hosted::HostedKey::generate();
        let d = arugula_e2e::hosted::Delegation {
            project: "prj_1".into(),
            owner: "team:t1".into(),
            key: key.public(),
            at: 1,
            by: owner.device.clone(),
            sig: String::new(),
        };
        let hosted_saved = Saved {
            kind: MachineKind::Hosted(HostedPin {
                cert: arugula_e2e::hosted::HostedCert::new(&d, "hw_1", "box", &"0".repeat(64), &"0".repeat(64), 2),
                delegation: d,
                closed: vec![],
                purpose: Purpose::People,
                team: team_saved.team().cloned(),
                passkey_logs: Default::default(),
                passkey_origins: None,
            }),
            ..team_saved.clone()
        };
        let dir = std::env::temp_dir().join(format!("arugula-hosted-roles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Arc::new(Acl::open(&dir));
        // Its people come with control's tokens (`e2e::token_grant`: an
        // editor's is the owner's here); the roster gives its viewers their
        // role, and has control route them all.
        let roles = |saved: &Saved| {
            let e = Enrolled::build(saved.clone(), Arc::new(DeviceKeys::generate()), &acl, false, false);
            (e.team_roles.clone(), e.accounts())
        };
        let (team_roles, accounts) = roles(&hosted_saved);
        assert_eq!(team_roles, [("account:v".to_owned(), Role::Viewer)].into());
        assert_eq!(accounts, ["e", "v"], "this machine's own account aside");
        // A deploy's box (M219): nobody at all, its owners included.
        let mut deploy_saved = hosted_saved.clone();
        deploy_saved.hosted_mut().unwrap().purpose = Purpose::Deploy;
        let e = Enrolled::build(deploy_saved.clone(), Arc::new(DeviceKeys::generate()), &acl, true, false);
        assert!(e.team_roles.is_empty() && e.accounts().is_empty());
        // Nor by a machine token (aru-141): refused before it's read.
        let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
        c.install(Some(e));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        assert_eq!(rt.block_on(c.check_machine_token("a.b.c")).unwrap_err(), crate::machine_token::Refused::Closed);
        // A team machine: an editor stays an editor.
        let (team_roles, accounts) = roles(&team_saved);
        assert_eq!(team_roles, [("account:e".to_owned(), Role::Editor), ("account:v".to_owned(), Role::Viewer)].into());
        assert_eq!(accounts, ["e", "v"]);
    }

    /// #399: while this machine offers agents, control is told to route the
    /// members of the teams sessions here are shared with for them (only a
    /// locked team's owners), never this account: their machines get in
    /// with `agents` tokens control mints for that (Arugula #1002), as their
    /// account, never as the owner (`e2e.rs`'s `serve_token`). Its own team's
    /// machines get theirs from control without it.
    #[test]
    fn machines_get_in_for_agents_as_their_account_never_the_owner() {
        let (_, saved) = by_control(None);
        let m = |account: &str, role| arugula_e2e::team::Member {
            account: account.into(),
            root: arugula_e2e::team::NO_ROOT.into(),
            role,
            name: account.into(),
        };
        let shared = |team: &str, locked, members| SharedTeam {
            roster: Roster {
                v: 1,
                team: team.into(),
                name: team.into(),
                version: 1,
                at: 1,
                members,
                spent: vec![],
                redeem: None,
                by: String::new(),
                sig: String::new(),
            },
            names: Default::default(),
            locked,
            pin: None,
        };
        let me = saved.cert.account.clone();
        let saved = Saved {
            shared_teams: [
                ("t2".to_owned(), shared("t2", false, vec![m(&me, TeamRole::Editor), m("p", TeamRole::Viewer)])),
                ("t3".to_owned(), shared("t3", true, vec![m("q", TeamRole::Owner), m("r", TeamRole::Editor)])),
            ]
            .into(),
            ..saved
        };
        let dir = std::env::temp_dir().join(format!("arugula-agent-callers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Acl::open(&dir);
        let closed = Enrolled::build(saved.clone(), Arc::new(DeviceKeys::generate()), &acl, false, false);
        assert!(closed.agent_accounts().is_empty(), "only while it offers agents");
        let open = Enrolled::build(saved, Arc::new(DeviceKeys::generate()), &acl, true, false);
        assert_eq!(open.agent_accounts(), ["p", "q"], "never this account, nor a locked team's editor");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_teams_other_owner_is_reachable_by_account() {
        let (keys, root) = device("m", Kind::Browser);
        let (_, daemon) = device("m", Kind::Daemon);
        let (_, owner) = device("o", Kind::Browser);
        let (_, editor) = device("e", Kind::Browser);
        let member = |account: &str, root: &Cert, role| arugula_e2e::team::Member {
            account: account.into(),
            root: root.device.clone(),
            role,
            name: account.into(),
        };
        let roster = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version: 1,
            at: 1,
            members: vec![
                member("m", &root, TeamRole::Owner),
                member("o", &owner, TeamRole::Owner),
                member("e", &editor, TeamRole::Editor),
            ],
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        let saved = Saved {
            url: String::new(),
            root: Root::Pinned(Trust { account: "m".into(), root: root.device.clone() }),
            cert: daemon,
            certs: vec![root.clone()],
            revocations: vec![],
            kind: MachineKind::Team(InTeam {
                pin: TeamPin { team: "t1".into(), founder: "m".into(), founder_root: root.device.clone() },
                roster: Some(roster),
                names: [("o".to_owned(), "Olive".to_owned())].into_iter().collect(),
                locked: false,
            }),
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };
        let dir = std::env::temp_dir().join(format!("arugula-co-owners-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Arc::new(Acl::open(&dir));
        // The team's box (Arugula #1182): its team's owners own it.
        let mut e = Enrolled::build(saved.clone(), Arc::new(keys), &acl, false, true);
        let sub = |account: &str, device: &Cert| PushSub {
            v: 1,
            account: account.into(),
            device: device.device.clone(),
            endpoint: format!("https://push.test/{account}"),
            p256dh: String::new(),
            auth: String::new(),
            at: 0,
            sig: String::new(),
        };
        let editor_is = Principal::User { id: "account:e".into(), name: "e".into(), pic: None };
        e.push = vec![
            (Principal::Owner, sub("m", &root)),
            (Principal::Owner, sub("o", &owner)),
            (editor_is.clone(), sub("e", &editor)),
        ];
        let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
        c.install(Some(e));

        let ids: Vec<_> = c.co_owners().iter().map(|p| (p.id().to_owned(), c_name(p))).collect();
        assert_eq!(ids, [("account:o".to_owned(), "Olive".to_owned())], "not this machine's own, nor an editor");
        assert!(c.owns_here("o") && c.owns_here("m") && !c.owns_here("e"));
        assert!(c.is_me("m") && !c.is_me("o"));

        let to = |f: fn(&Principal) -> bool| -> Vec<String> {
            c.to_push(1, "t", "b", None, f)
                .map(|(_, s, _, _)| s.into_iter().map(|s| s.account).collect())
                .unwrap_or_default()
        };
        assert_eq!(to(|p| p.id() == "account:o"), ["o"], "their own devices, by account");
        assert_eq!(to(|p| p.is_owner()), ["m", "o"], "the owner's pushes still reach them");
        assert_eq!(to(|p| p.id() == "account:e"), ["e"]);
        assert!(to(|p| p.id() == "account:m").is_empty(), "this machine's own account is the owner");

        // M's own machine in the team (Arugula #1180): O is a teammate
        // here, their owner's role the team's, and no co-owner.
        let mine = Enrolled::build(saved, Arc::new(DeviceKeys::generate()), &acl, false, false);
        assert_eq!(mine.team_roles.get("account:o"), Some(&Role::Owner));
        assert!(!mine.owner_role_owns("o") && mine.owner_role_owns("m"));
        let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
        c.install(Some(mine));
        assert!(c.co_owners().is_empty() && c.co_owner_of("o").is_none() && c.as_owner().is_empty());
        assert!(!c.owns_here("o") && c.owns_here("m"));
        let _ = std::fs::remove_dir_all(&dir);

        fn c_name(p: &Principal) -> String {
            match p {
                Principal::User { name, .. } => name.clone(),
                Principal::Owner => "owner".into(),
            }
        }
    }

    /// Native #684 and #705: whom a machine lists as thread readers by the
    /// owner's role (`as_owner`) is exactly whom [`Enrolled::build`]
    /// admits as the owner, less its own account, on every kind of
    /// machine: the roster's other owners on the team's box, locked or
    /// not, and on a hosted one (on a person's machine in the team they're
    /// teammates, Arugula #1180); a hosted workspace's editors too, who get
    /// in as the owner (not on a locked team's, where only its owners get
    /// in); nobody on a deploy's or a both-flags box, which admit nobody;
    /// and on a snapshot's box the same people `build` admits for its
    /// setup. A demoted owner is what the roster now says (an editor:
    /// still the owner on a hosted box), an editor demoted to viewer
    /// watches, and anyone taken out is in no list. A viewer is
    /// `team_people`'s, by their role, never listed twice. The co-owners
    /// (`co_owners`, `co_owner_of`) stay the roster's other owners alone:
    /// a hosted editor is listed, and isn't one.
    #[test]
    fn as_owner_is_whom_the_machine_admits_as_the_owner() {
        use TeamRole::{Editor, Owner, Viewer};
        let (_, root) = device("m", Kind::Browser);
        let (_, daemon) = device("m", Kind::Daemon);
        let (_, owner) = device("o", Kind::Browser);
        let (_, editor) = device("e", Kind::Browser);
        let (_, viewer) = device("v", Kind::Browser);
        let member = |account: &str, root: &Cert, role| arugula_e2e::team::Member {
            account: account.into(),
            root: root.device.clone(),
            role,
            name: account.into(),
        };
        let roster = |version: u64, members: Vec<arugula_e2e::team::Member>| Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version,
            at: version,
            members,
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        let all = |o: TeamRole, e: TeamRole| {
            vec![
                member("m", &root, Owner),
                member("o", &owner, o),
                member("e", &editor, e),
                member("v", &viewer, Viewer),
            ]
        };
        let in_team = |roster: Roster, locked: bool| InTeam {
            pin: TeamPin { team: "t1".into(), founder: "m".into(), founder_root: root.device.clone() },
            roster: Some(roster),
            names: Default::default(),
            locked,
        };
        let personal = Saved {
            url: String::new(),
            root: Root::Pinned(Trust { account: "m".into(), root: root.device.clone() }),
            cert: daemon,
            certs: vec![root.clone()],
            revocations: vec![],
            kind: MachineKind::Personal,
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };
        let team = |r: Roster, locked: bool| Saved { kind: MachineKind::Team(in_team(r, locked)), ..personal.clone() };
        let key = arugula_e2e::hosted::HostedKey::generate();
        let d = arugula_e2e::hosted::Delegation {
            project: "prj_1".into(),
            owner: "team:t1".into(),
            key: key.public(),
            at: 1,
            by: root.device.clone(),
            sig: String::new(),
        };
        let hosted = |r: Roster, locked: bool, purpose: Purpose| Saved {
            kind: MachineKind::Hosted(HostedPin {
                cert: arugula_e2e::hosted::HostedCert::new(&d, "hw_1", "box", &"0".repeat(64), &"0".repeat(64), 2),
                delegation: d.clone(),
                closed: vec![],
                purpose,
                team: Some(in_team(r, locked)),
                passkey_logs: Default::default(),
                passkey_origins: None,
            }),
            ..personal.clone()
        };
        let dir = std::env::temp_dir().join(format!("arugula-co-owner-kinds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Arc::new(Acl::open(&dir));
        let ids = |v: Vec<&str>| v.into_iter().map(|a| format!("account:{a}")).collect::<Vec<String>>();
        // What `build` admits as the owner (less this machine's own
        // account), and what the machine lists: as the owner, and by role.
        // The co-owners are the roster's other owners among them.
        let look_on = |saved: &Saved, team_box: bool, what: &str| -> (Vec<String>, Vec<String>) {
            let e = Enrolled::build(saved.clone(), Arc::new(DeviceKeys::generate()), &acl, false, team_box);
            // Whom control's tokens, as the roster's roles make them, let in
            // as the owner (`e2e::token_owns`), remote input on; a locked
            // team's only its owners, and nobody on a deploy's box.
            let token_role = |r: TeamRole| match r {
                Owner => arugula_control_wire::machine_token::TokenRole::Owner,
                Editor => arugula_control_wire::machine_token::TokenRole::Editor,
                Viewer => arugula_control_wire::machine_token::TokenRole::Viewer,
            };
            let deploys = saved.purpose().is_some_and(Purpose::deploys);
            let mut admitted: Vec<String> = saved
                .team()
                .and_then(|t| Some((t, t.roster.as_ref()?)))
                .map(|(t, r)| {
                    r.members
                        .iter()
                        .filter(|m| !deploys && m.account != saved.cert.account && (!t.locked || m.role == Owner))
                        .filter(|m| {
                            crate::e2e::token_owns(
                                token_role(m.role),
                                saved.is_hosted(),
                                e.owner_role_owns(&m.account),
                                true,
                            )
                        })
                        .map(|m| format!("account:{}", m.account))
                        .collect()
                })
                .unwrap_or_default();
            admitted.sort();
            admitted.dedup();
            let owners: Vec<String> = saved
                .roster()
                .map(|r| {
                    r.members.iter().filter(|m| m.role == Owner).map(|m| format!("account:{}", m.account)).collect()
                })
                .unwrap_or_default();
            let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
            c.install(Some(e));
            let mut listed: Vec<String> = c.as_owner().iter().map(|p| p.id().to_owned()).collect();
            listed.sort();
            let mut co: Vec<String> = c.co_owners().iter().map(|p| p.id().to_owned()).collect();
            co.sort();
            let mut people: Vec<String> = c.team_people().iter().map(|p| p.id().to_owned()).collect();
            people.sort();
            assert_eq!(listed, admitted, "{what}: listed as the owner's role is whom the machine admits as the owner");
            assert!(listed.iter().all(|a| !people.contains(a)), "{what}: nobody is listed twice");
            let listed_owners: Vec<String> = listed.iter().filter(|a| owners.contains(a)).cloned().collect();
            assert_eq!(co, listed_owners, "{what}: the co-owners are the roster's other owners among them");
            for a in &listed {
                let account = a.strip_prefix("account:").unwrap();
                assert_eq!(c.co_owner_of(account).is_some(), owners.contains(a), "{what}: {account} as a co-owner");
            }
            (listed, people)
        };
        let look = |saved: &Saved, what: &str| look_on(saved, false, what);
        assert_eq!(look(&personal, "personal"), (vec![], vec![]), "a personal machine has no roster");
        let r1 = roster(1, all(Owner, Editor));
        // M's own machine in the team: O, an owner of the team, is a
        // teammate here (Arugula #1180); on the team's box, an owner.
        assert_eq!(look(&team(r1.clone(), false), "team"), (vec![], ids(vec!["e", "o", "v"])));
        assert_eq!(look(&team(r1.clone(), true), "locked team"), (vec![], ids(vec!["o"])));
        assert_eq!(look_on(&team(r1.clone(), false), true, "team box"), (ids(vec!["o"]), ids(vec!["e", "v"])));
        assert_eq!(look_on(&team(r1.clone(), true), true, "locked team box"), (ids(vec!["o"]), vec![]));
        // Hosted (#705): the editor gets in as the owner, and is listed as
        // one; the viewer watches, by their role.
        assert_eq!(look(&hosted(r1.clone(), false, Purpose::People), "hosted"), (ids(vec!["e", "o"]), ids(vec!["v"])));
        assert_eq!(look(&hosted(r1.clone(), true, Purpose::People), "locked hosted"), (ids(vec!["o"]), vec![]));
        // Demoted: an owner made an editor is one (on a hosted box, still
        // the owner); an editor made a viewer watches.
        let r2 = roster(2, all(Editor, Viewer));
        assert_eq!(look(&team(r2.clone(), false), "team, demoted"), (vec![], ids(vec!["e", "o", "v"])));
        assert_eq!(look(&hosted(r2, false, Purpose::People), "hosted, demoted"), (ids(vec!["o"]), ids(vec!["e", "v"])));
        // Taken out: in no list.
        let mut r3 = roster(3, all(Owner, Editor));
        r3.members.retain(|m| m.account != "o" && m.account != "e");
        assert_eq!(look(&team(r3.clone(), false), "team, taken out"), (vec![], ids(vec!["v"])));
        assert_eq!(look(&hosted(r3, false, Purpose::People), "hosted, taken out"), (vec![], ids(vec!["v"])));
        // A deploy's box, and one told it's a snapshot's too, admit nobody.
        // A snapshot's box admits its project's people for its setup (it
        // takes no sessions), and lists them as it admits them.
        assert_eq!(look(&hosted(r1.clone(), false, Purpose::Deploy), "a deploy's box"), (vec![], vec![]));
        assert_eq!(look(&hosted(r1.clone(), false, Purpose::Both), "a both-flags box"), (vec![], vec![]));
        assert_eq!(
            look(&hosted(r1, false, Purpose::Snapshot), "a snapshot's box"),
            (ids(vec!["e", "o"]), ids(vec!["v"]))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Native #705: a hosted workspace's editor keeps the owner's full use.
    /// `co_owner_of` is what an HTTP call's `acting` is made of
    /// (`ops::serve`), and `Cx::co_owner` on it is what refuses a team's
    /// other owner the Doc link operations (`DocLinkGet`, `DocLinkDelete`)
    /// and `DocDelete`, whose key is the machine's own account's. So the
    /// editor is no co-owner here, and the roster's other owner still is;
    /// both are listed as the owner. Pushes by account are as they were:
    /// a co-owner's own devices are picked by `account:<id>`, and a hosted
    /// editor's, being the owner's, only by the owner's.
    #[test]
    fn a_hosted_editor_is_no_co_owner_and_the_owner_only_gates_are_as_they_were() {
        let (_, root) = device("m", Kind::Browser);
        let (_, daemon) = device("m", Kind::Daemon);
        let (_, owner) = device("o", Kind::Browser);
        let (_, editor) = device("e", Kind::Browser);
        let member = |account: &str, root: &Cert, role| arugula_e2e::team::Member {
            account: account.into(),
            root: root.device.clone(),
            role,
            name: account.into(),
        };
        let roster = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version: 1,
            at: 1,
            members: vec![
                member("m", &root, TeamRole::Owner),
                member("o", &owner, TeamRole::Owner),
                member("e", &editor, TeamRole::Editor),
            ],
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        let in_team = InTeam {
            pin: TeamPin { team: "t1".into(), founder: "m".into(), founder_root: root.device.clone() },
            roster: Some(roster),
            names: Default::default(),
            locked: false,
        };
        let key = arugula_e2e::hosted::HostedKey::generate();
        let d = arugula_e2e::hosted::Delegation {
            project: "prj_1".into(),
            owner: "team:t1".into(),
            key: key.public(),
            at: 1,
            by: root.device.clone(),
            sig: String::new(),
        };
        let saved = Saved {
            url: String::new(),
            root: Root::Pinned(Trust { account: "m".into(), root: root.device.clone() }),
            cert: daemon,
            certs: vec![root.clone()],
            revocations: vec![],
            kind: MachineKind::Hosted(HostedPin {
                cert: arugula_e2e::hosted::HostedCert::new(&d, "hw_1", "box", &"0".repeat(64), &"0".repeat(64), 2),
                delegation: d,
                closed: vec![],
                purpose: Purpose::People,
                team: Some(in_team),
                passkey_logs: Default::default(),
                passkey_origins: None,
            }),
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };
        let dir = std::env::temp_dir().join(format!("arugula-hosted-editor-gates-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Arc::new(Acl::open(&dir));
        let mut e = Enrolled::build(saved, Arc::new(DeviceKeys::generate()), &acl, false, false);
        let sub = |account: &str, device: &Cert| PushSub {
            v: 1,
            account: account.into(),
            device: device.device.clone(),
            endpoint: format!("https://push.test/{account}"),
            p256dh: String::new(),
            auth: String::new(),
            at: 0,
            sig: String::new(),
        };
        // Their devices subscribe as who they get in as: the owner.
        e.push = vec![(Principal::Owner, sub("o", &owner)), (Principal::Owner, sub("e", &editor))];
        let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
        c.install(Some(e));

        // Listed as the owner, both; a co-owner, the owner alone: the
        // editor's calls aren't `acting`, so the owner-only gates let them
        // through, and the other owner's are, so they don't.
        let mut listed: Vec<String> = c.as_owner().iter().map(|p| p.id().to_owned()).collect();
        listed.sort();
        assert_eq!(listed, ["account:e", "account:o"]);
        assert_eq!(c.co_owner_of("o").map(|p| p.id().to_owned()), Some("account:o".to_owned()));
        assert_eq!(c.co_owner_of("e"), None, "a hosted editor keeps the owner's full use");
        assert_eq!(c.co_owners().iter().map(|p| p.id().to_owned()).collect::<Vec<_>>(), ["account:o"]);

        let to = |f: fn(&Principal) -> bool| -> Vec<String> {
            c.to_push(1, "t", "b", None, f)
                .map(|(_, s, _, _)| s.into_iter().map(|s| s.account).collect())
                .unwrap_or_default()
        };
        assert_eq!(to(|p| p.is_owner()), ["o", "e"], "the owner's pushes reach both");
        assert_eq!(to(|p| p.id() == "account:o"), ["o"], "a co-owner's own devices, by account");
        assert!(to(|p| p.id() == "account:e").is_empty(), "a hosted editor's, by account: none, as before");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #208: a team member is called what they set ("Sam Stranger"), not
    /// the roster's one-word form, once control says it.
    #[test]
    fn team_members_go_by_the_names_they_set() {
        let (keys, root) = device("a", Kind::Browser);
        let (_, daemon) = device("a", Kind::Daemon);
        let (_, sam) = device("s", Kind::Browser);
        let roster = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version: 1,
            at: 1,
            members: vec![arugula_e2e::team::Member {
                account: "s".into(),
                root: sam.device.clone(),
                role: TeamRole::Editor,
                name: "Sam-Stranger".into(),
            }],
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        let mut saved = Saved {
            url: String::new(),
            root: Root::Pinned(Trust { account: "a".into(), root: root.device.clone() }),
            cert: daemon,
            certs: vec![root.clone()],
            revocations: vec![],
            kind: MachineKind::Team(InTeam {
                pin: TeamPin { team: "t1".into(), founder: "a".into(), founder_root: root.device.clone() },
                roster: Some(roster),
                names: Default::default(),
                locked: false,
            }),
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: String::new(),
            moved_at: 0,
        };
        let dir = std::env::temp_dir().join(format!("arugula-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Arc::new(Acl::open(&dir));
        let keys = Arc::new(keys);
        let name = |saved: &Saved| {
            let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
            c.install(Some(Enrolled::build(saved.clone(), keys.clone(), &acl, false, false)));
            c.name_of_account("s").unwrap()
        };
        assert_eq!(name(&saved), "Sam-Stranger");
        saved.team_mut().unwrap().names.insert("s".into(), "Sam Stranger".into());
        assert_eq!(name(&saved), "Sam Stranger");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn saved_for(url: &str, login: &str) -> Saved {
        let (_, root) = device("a", Kind::Browser);
        let (_, daemon) = device("a", Kind::Daemon);
        Saved {
            url: url.into(),
            root: Root::Pinned(Trust { account: "a".into(), root: root.device.clone() }),
            cert: daemon,
            certs: vec![root],
            revocations: vec![],
            kind: MachineKind::Personal,
            peers: Default::default(),
            shared_teams: Default::default(),
            held_teams: Default::default(),
            held_peers: Default::default(),
            login: login.into(),
            moved_at: 0,
        }
    }

    /// #325: joined (connected or not, and why), dropped (what control said,
    /// and when) for this enrollment only, and not joined.
    #[test]
    fn the_state_says_joined_connected_or_dropped() {
        let saved = saved_for("https://control.example", "lex00");
        let none = state_of(None, &Link::default(), false);
        assert_eq!(none.state, "not_joined");
        assert_eq!(none.line(), "Not joined to Arugula cloud");

        let mut link = Link::default();
        let s = state_of(Some(&saved), &link, false);
        assert_eq!((s.state.as_str(), s.kind.as_deref(), s.connected), ("joined", Some("account"), false));
        assert_eq!(s.line(), "In lex00's account on control.example: connecting");

        link.relay_error = Some("can't reach control's relay: refused".into());
        assert_eq!(state_of(Some(&saved), &link, false).error.as_deref(), Some("can't reach control's relay: refused"));
        link.relay = true;
        link.relay_error = None;
        link.seen_ms = Some(5);
        let s = state_of(Some(&saved), &link, false);
        assert!(s.connected && s.error.is_none());
        assert_eq!(s.line(), "In lex00's account on control.example: connected");
        // Behind a provider's proxy there's no relay: a refresh that worked.
        assert!(state_of(Some(&saved), &Link { seen_ms: Some(5), ..Default::default() }, true).connected);

        let mut team = saved.clone();
        team.kind = MachineKind::Team(InTeam::new(TeamPin {
            team: "t1".into(),
            founder: "f".into(),
            founder_root: "r".into(),
        }));
        assert_eq!(state_of(Some(&team), &link, false).place(), "the team t1 on control.example");

        link.dropped = Some(Dropped {
            url: saved.url.clone(),
            kind: "team".into(),
            name: "arugula".into(),
            said: "not an enrolled daemon (left, or revoked?)".into(),
            at_ms: 42,
            cert: saved.cert.sig.clone(),
        });
        let s = state_of(Some(&saved), &link, false);
        assert_eq!((s.state.as_str(), s.dropped_ms, s.connected), ("dropped", Some(42), false));
        assert_eq!(
            s.line(),
            "Dropped by control: no longer in the team arugula on control.example (control says: not an enrolled daemon (left, or revoked?))"
        );
        // control.json set aside too (a removed key, #330): still dropped,
        // so the page offers to join again.
        assert!(state_of(None, &link, false).is_dropped());
        // A new join (another certificate) isn't what control dropped.
        let rejoined = saved_for("https://control.example", "lex00");
        assert!(state_of(Some(&rejoined), &link, false).is_joined());
    }

    /// #325: a 401 that's control having no such machine is dropped; one
    /// that's a signature it won't take (a clock off) isn't; a 410 is a
    /// removed key (#330).
    #[tokio::test]
    async fn forgotten_tells_a_dropped_machine_from_a_refused_signature() {
        use axum::{Json, Router, http::StatusCode, routing::get};
        let said =
            Arc::new(std::sync::Mutex::new((StatusCode::UNAUTHORIZED, "not an enrolled daemon (left, or revoked?)")));
        let s2 = said.clone();
        let app = Router::new()
            .route("/control.json", get(|| async { Json(serde_json::json!({ "daemon_auth": 2 })) }))
            .route(
                "/api/daemon/trust",
                get(move || {
                    let (status, said) = *s2.lock().unwrap();
                    async move { (status, Json(serde_json::json!({ "error": said }))) }
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        crate::task::spawn(async move { axum::serve(l, app).await });
        let saved = saved_for(&url, "");
        let keys = DeviceKeys::generate();
        let said_of = |f: Option<Forgot>| match f {
            Some(Forgot::Said(s)) => Some(s),
            Some(Forgot::Removed) => Some("removed".into()),
            None => None,
        };
        assert_eq!(
            said_of(forgotten(&saved, &keys).await).as_deref(),
            Some("not an enrolled daemon (left, or revoked?)")
        );
        *said.lock().unwrap() = (StatusCode::UNAUTHORIZED, "signature too old");
        assert_eq!(said_of(forgotten(&saved, &keys).await), None);
        *said.lock().unwrap() = (StatusCode::GONE, "this machine was removed from its account");
        assert_eq!(said_of(forgotten(&saved, &keys).await).as_deref(), Some("removed"));
    }

    fn signed_roster(version: u64, members: Vec<arugula_e2e::team::Member>, by: &DeviceKeys) -> Roster {
        let mut r = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version,
            at: version,
            members,
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        r.sign_with(by);
        r
    }

    fn member(account: &str, root: &Cert, role: TeamRole) -> arugula_e2e::team::Member {
        arugula_e2e::team::Member { account: account.into(), root: root.device.clone(), role, name: account.into() }
    }

    /// A team machine takes its team's roster on control's word (Arugula
    /// #2308): a newer version whoever signed it, or nobody; never an
    /// older one, nor another team's; and locked or not as control says.
    #[test]
    fn a_team_machine_takes_its_roster_on_controls_word() {
        let (_, saved) = by_control(None);
        let pin = TeamPin { team: "t1".into(), founder: "o".into(), founder_root: "r".into() };
        let mut s = Saved { kind: MachineKind::Team(InTeam::new(pin.clone())), ..saved };
        let unsigned = |team: &str, version| Roster {
            v: 1,
            team: team.into(),
            name: "Acme".into(),
            version,
            at: version,
            members: [("o", TeamRole::Owner), ("e", TeamRole::Editor)]
                .map(|(a, role)| arugula_e2e::team::Member {
                    account: a.into(),
                    root: arugula_e2e::team::NO_ROOT.into(),
                    role,
                    name: a.into(),
                })
                .into(),
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        let answer = |rosters: Vec<Roster>, locked| wire::TeamAnswer {
            team: Some(pin.clone()),
            locked,
            lock: None,
            rosters,
            certs: Default::default(),
            names: [("e".to_owned(), "Erin".to_owned()), ("x".to_owned(), "X".to_owned())].into(),
        };
        take_team(&mut s, answer(vec![unsigned("t1", 1), unsigned("t1", 3)], false));
        assert_eq!(s.roster().map(|r| r.version), Some(3), "the newest, signed by nobody");
        assert_eq!(s.team().unwrap().names, [("e".to_owned(), "Erin".to_owned())].into(), "members' names only");
        take_team(&mut s, answer(vec![unsigned("t1", 2), unsigned("t2", 9)], true));
        assert_eq!(s.roster().map(|r| r.version), Some(3), "not an older one, nor another team's");
        assert!(s.team().unwrap().locked, "control locks it");
        take_team(
            &mut s,
            wire::TeamAnswer { team: Some(TeamPin { team: "t2".into(), ..pin.clone() }), ..answer(vec![], false) },
        );
        assert!(s.team().unwrap().locked, "an answer for another team changes nothing");
        let acl = Acl::open(&std::env::temp_dir());
        let e = Enrolled::build(s, Arc::new(DeviceKeys::generate()), &acl, false, false);
        assert_eq!(e.team_roles, [("account:o".to_owned(), Role::Owner)].into(), "locked: owners only");

        // Joined into the team on control's word, with no pin (Arugula
        // #2347): it keeps the roster and the lock all the same.
        let (_, mut s) = by_control(Some(wire::JoinedTeam { id: "t1".into(), name: "Acme".into() }));
        assert_eq!(s.team_lock(), (false, None));
        take_team(&mut s, answer(vec![unsigned("t1", 1), unsigned("t1", 3)], true));
        assert_eq!(s.team_lock().1.map(|r| r.version), Some(3), "the newest");
        assert!(s.team_lock().0, "control locks it");
        assert!(s.team().is_none(), "still no pin");
        take_team(&mut s, answer(vec![unsigned("t1", 2), unsigned("t2", 9)], true));
        assert_eq!(s.team_lock().1.map(|r| r.version), Some(3), "not an older one, nor another team's");
        take_team(
            &mut s,
            wire::TeamAnswer { team: Some(TeamPin { team: "t2".into(), ..pin.clone() }), ..answer(vec![], false) },
        );
        assert!(s.team_lock().0, "an answer for another team changes nothing");
    }

    /// Who a locked team's machine lets in by a token (Arugula #2347): its
    /// own account, and the team's owners by the roster held, whatever
    /// role control minted; with no roster held, a person's token that
    /// says owner, and no other machine. Unlocked, the lock keeps nobody out.
    #[test]
    fn a_locked_team_lets_in_its_owners_alone() {
        use arugula_control_wire::machine_token::TokenRole::*;
        let (_, mut s) = by_control(Some(wire::JoinedTeam { id: "t1".into(), name: "Acme".into() }));
        let me = s.cert.account.clone();
        let roster = Roster {
            v: 1,
            team: "t1".into(),
            name: "Acme".into(),
            version: 1,
            at: 1,
            members: [("o", TeamRole::Owner), ("e", TeamRole::Editor)]
                .map(|(a, role)| arugula_e2e::team::Member {
                    account: a.into(),
                    root: arugula_e2e::team::NO_ROOT.into(),
                    role,
                    name: a.into(),
                })
                .into(),
            spent: vec![],
            redeem: None,
            by: String::new(),
            sig: String::new(),
        };
        let acl = Acl::open(&std::env::temp_dir());
        let out = |s: &Saved, account: &str, role| {
            Enrolled::build(s.clone(), Arc::new(DeviceKeys::generate()), &acl, false, false).locked_out(account, role)
        };
        assert!(!out(&s, "e", Editor), "unlocked");
        let Root::Control(b) = &mut s.root else { unreachable!() };
        b.locked = true;
        assert!(out(&s, "e", Editor) && out(&s, "x", Guest), "no roster: a token that says owner only");
        assert!(!out(&s, "e", Owner));
        assert!(out(&s, "o", Agents), "no roster: no other machine");
        assert!(!out(&s, &me, Viewer), "its own account");
        let Root::Control(b) = &mut s.root else { unreachable!() };
        b.roster = Some(Box::new(roster));
        assert!(!out(&s, "o", Owner) && !out(&s, "o", Agents), "an owner, and an owner's machine");
        assert!(out(&s, "e", Owner) && out(&s, "e", Agents), "the roster's editor, whatever the token says");
        assert!(out(&s, "o", Editor), "an owner's token must say owner");
        assert!(out(&s, "x", Owner), "someone not in the roster");
    }

    /// A shared team's answer from control, for `t1`.
    fn shared_answer(
        pin: &TeamPin,
        rosters: Vec<Roster>,
        locked: bool,
        lock: Option<TeamLock>,
    ) -> BTreeMap<String, wire::SharedTeamAnswer> {
        [(
            "t1".to_owned(),
            wire::SharedTeamAnswer {
                team: Some(pin.clone()),
                name: "Acme".into(),
                locked,
                lock,
                rosters,
                certs: Default::default(),
                names: Default::default(),
            },
        )]
        .into()
    }

    /// A roster of `t1` on control's word: signed by nobody.
    fn controls_roster(version: u64, members: Vec<arugula_e2e::team::Member>) -> Roster {
        Roster { by: String::new(), sig: String::new(), ..signed_roster(version, members, &DeviceKeys::generate()) }
    }

    /// A shared team's lock is control's word (aru-141, Arugula #1005,
    /// #2334): it locks and unlocks it with no owner's device signing it,
    /// and an owner's signed lock in the answer changes nothing.
    #[test]
    fn control_says_whether_a_team_is_locked() {
        let (ok, oc) = device("o", Kind::Browser);
        let pin = TeamPin { team: "t1".into(), founder: "o".into(), founder_root: oc.device.clone() };
        let v1 = controls_roster(1, vec![member("o", &oc, TeamRole::Owner)]);
        let mut signed =
            TeamLock { team: "t1".into(), locked: true, version: 1, at: 10, by: String::new(), sig: String::new() };
        signed.sign_with(&ok);
        let pins: BTreeMap<String, TeamPin> = [("t1".to_owned(), pin.clone())].into();
        let none = BTreeMap::new();
        let a = take_shared(&none, &none, &pins, shared_answer(&pin, vec![v1.clone()], true, None)).0;
        assert!(a["t1"].locked, "locked with no owner's word");
        let b = take_shared(&a, &none, &pins, shared_answer(&pin, vec![v1], false, Some(signed))).0;
        assert!(!b["t1"].locked, "control unlocks it, whatever an owner's signed lock says");
    }

    /// A team a session was shared with takes control's newest roster
    /// (Arugula #2334): whoever signed it, or nobody, and with a gap after
    /// the one held. An answer that ends at an older version, or swaps in
    /// another version at the one held, leaves it, as does one for another
    /// team or one with no owner.
    #[test]
    fn a_shared_teams_roster_only_moves_forward() {
        let (ok, oc) = device("o", Kind::Browser);
        let (_, ec) = device("e", Kind::Browser);
        let pin = TeamPin { team: "t1".into(), founder: "o".into(), founder_root: oc.device.clone() };
        let pins: BTreeMap<String, TeamPin> = [("t1".to_owned(), pin.clone())].into();
        let both = |role| vec![member("o", &oc, TeamRole::Owner), member("e", &ec, role)];
        let v1 = controls_roster(1, both(TeamRole::Owner));
        // e is made a viewer, then taken out.
        let v2 = controls_roster(2, both(TeamRole::Viewer));
        let v3 = signed_roster(3, vec![member("o", &oc, TeamRole::Owner)], &ok);
        let answer = |rosters: Vec<Roster>| shared_answer(&pin, rosters, false, None);
        let none = BTreeMap::new();
        let take = |prev: &BTreeMap<String, SharedTeam>, got| take_shared(prev, &none, &pins, got).0;
        let at2 = take(&none, answer(vec![v1.clone(), v2.clone()]));
        assert_eq!(at2["t1"].roster, v2, "a first look takes the newest");
        // An older history, ending before e was made a viewer: v2 stays.
        let older = take(&at2, answer(vec![v1.clone()]));
        assert_eq!(older["t1"].roster, v2, "an older roster from control");
        // Control leaving the team out: nobody gets in through it, and it's
        // held; an older history after that still leaves v2.
        let (left_out, held) = take_shared(&older, &none, &pins, BTreeMap::new());
        assert!(left_out.is_empty(), "a team control left out still lets people in");
        assert_eq!(held["t1"].roster, v2);
        let back = take_shared(&left_out, &held, &pins, answer(vec![v1.clone()])).0;
        assert_eq!(back["t1"].roster, v2, "an older roster after the team was left out");
        // v3, a device's: taken as control sent it, and e is gone.
        let at3 = take(&back, answer(vec![v1.clone(), v2.clone(), v3.clone()]));
        assert_eq!(at3["t1"].roster, v3);
        // Another v3, not the one held: refused.
        let other3 = controls_roster(3, both(TeamRole::Owner));
        assert_eq!(take(&at3, answer(vec![v1.clone(), other3]))["t1"].roster, v3, "another version 3");
        // Another team's, or one with no owner: not taken.
        let theirs = Roster { team: "t2".into(), ..controls_roster(4, both(TeamRole::Owner)) };
        let ownerless = controls_roster(5, vec![member("e", &ec, TeamRole::Editor)]);
        assert_eq!(take(&at3, answer(vec![theirs, ownerless]))["t1"].roster, v3, "not well formed, or not t1's");
        // A newer one after a gap: taken.
        let v6 = controls_roster(6, both(TeamRole::Editor));
        assert_eq!(take(&at3, answer(vec![v6.clone()]))["t1"].roster, v6, "a gap in the versions");
        // A pin no longer held drops the team, held or not.
        let (a, h) = take_shared(&at3, &held, &BTreeMap::new(), BTreeMap::new());
        assert!(a.is_empty() && h.is_empty());
    }

    /// A team whose history begins with versions owners' devices signed,
    /// before device keys went (Arugula #2310), and whose devices'
    /// certificates control no longer sends: a machine that looks at it
    /// for the first time takes its newest version (Arugula #2334), as a
    /// shared team and as its own team, with no walk from version 1.
    #[test]
    fn a_first_look_takes_the_newest_of_a_device_signed_history() {
        let (ok, oc) = device("o", Kind::Browser);
        let (ek, ec) = device("e", Kind::Browser);
        let pin = TeamPin { team: "t1".into(), founder: "o".into(), founder_root: oc.device.clone() };
        let v1 = signed_roster(1, vec![member("o", &oc, TeamRole::Owner)], &ok);
        let v2 = signed_roster(2, vec![member("o", &oc, TeamRole::Owner), member("e", &ec, TeamRole::Owner)], &ok);
        let v3 = signed_roster(3, vec![member("o", &oc, TeamRole::Owner), member("e", &ec, TeamRole::Owner)], &ek);
        let v4 = controls_roster(4, vec![member("o", &oc, TeamRole::Owner), member("e", &ec, TeamRole::Editor)]);
        for history in [vec![v1.clone(), v2.clone(), v3.clone()], vec![v1, v2, v3, v4]] {
            let newest = history.last().unwrap().clone();
            let pins: BTreeMap<String, TeamPin> = [("t1".to_owned(), pin.clone())].into();
            let none = BTreeMap::new();
            let shared = take_shared(&none, &none, &pins, shared_answer(&pin, history.clone(), false, None)).0;
            assert_eq!(shared["t1"].roster, newest, "a shared team");
            let (_, saved) = by_control(None);
            let mut s = Saved { kind: MachineKind::Team(InTeam::new(pin.clone())), ..saved };
            let t = wire::TeamAnswer {
                team: Some(pin.clone()),
                locked: false,
                lock: None,
                rosters: history,
                certs: Default::default(),
                names: Default::default(),
            };
            take_team(&mut s, t);
            assert_eq!(s.roster(), Some(&newest), "its own team");
        }
    }

    /// Where `control.json` files are kept as the code on `origin/main`
    /// before #672 wrote them, one per kind and purpose, with what that
    /// code decided from each beside it (`<name>.who.json`, and
    /// `<name>.accept.json` for other hosted machines' certificates).
    /// Their README says how they were made.
    pub(crate) const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/control-json");

    /// The accounts the fixtures name, asked about one by one.
    const ACCOUNTS: [&str; 11] = ["a", "o", "e", "v", "s", "x", "p", "q", "r", "m", "acct1"];

    /// What a saved enrollment decides, as JSON: who it trusts and lets
    /// in, who drives it and calls its agents, who may sign for its
    /// project, and what it says of itself and of each account. The same
    /// function, on the types before #672, wrote each fixture's
    /// `<name>.who.json` (see the README there); this one has to agree.
    /// That code made every team machine its team's, so a team's owners
    /// owned it: as the team's box does now (Arugula #1182, #1180).
    pub(crate) fn outcomes(saved: &Saved, dir: &Path) -> serde_json::Value {
        use serde_json::json;
        let acl = Arc::new(Acl::open(dir));
        let c = Control::new(dir, vec![], String::new(), acl.clone(), false);
        let e = Enrolled::build(saved.clone(), Arc::new(DeviceKeys::generate()), &acl, true, true);
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        let mut team_roles: Vec<(String, String)> =
            e.team_roles.iter().map(|(k, v)| (k.clone(), format!("{v:?}"))).collect();
        team_roles.sort();
        let mut shared_roles: Vec<(String, Vec<(String, String)>)> = e
            .shared_roles
            .iter()
            .map(|(t, m)| {
                let mut m: Vec<(String, String)> = m.iter().map(|(k, v)| (k.clone(), format!("{v:?}"))).collect();
                m.sort();
                (t.clone(), m)
            })
            .collect();
        shared_roles.sort();
        let owners = crate::hosted::runs::owners(saved).map(|o| match o {
            arugula_e2e::hosted::Owners::Team { roster, certs } => json!({
                "kind": "team",
                "team": roster.team,
                "version": roster.version,
                "members": roster.members.iter().map(|m| format!("{}:{:?}:{}", m.account, m.role, m.root)).collect::<Vec<_>>(),
                "certs": certs.iter().map(|(a, (c, r))| (a.clone(), json!([c.len(), r.len()]))).collect::<BTreeMap<_, _>>(),
            }),
            arugula_e2e::hosted::Owners::Account { trust, certs, revocations } => json!({
                "kind": "account",
                "account": trust.account,
                "root": trust.root,
                "certs": sorted(certs.iter().map(|c| c.device.clone()).collect()),
                "revocations": sorted(revocations.iter().map(|r| r.device.clone()).collect()),
            }),
        });
        let signers = crate::hosted::runs::owners(saved).map(|o| {
            let s = crate::hosted::runs::signers(saved, &o);
            json!({
                "passkey_logs": s.pinned.passkey_logs.iter().map(|(a, l)| (a.clone(), l.events.len())).collect::<BTreeMap<_, _>>(),
                "origins": s.pinned.origins,
            })
        });
        let per_account = |f: &dyn Fn(&str) -> serde_json::Value| {
            ACCOUNTS.iter().map(|a| (a.to_string(), f(a))).collect::<BTreeMap<_, _>>()
        };
        let co_owner = per_account(&|a| json!(e.co_owner(a).map(|p| format!("{p:?}"))));
        c.install(Some(Enrolled::build(saved.clone(), Arc::new(DeviceKeys::generate()), &acl, true, true)));
        let owns_here = per_account(&|a| json!(c.owns_here(a)));
        let is_me = per_account(&|a| json!(c.is_me(a)));
        let name_of_account = per_account(&|a| json!(c.name_of_account(a)));
        let co_owner_of = per_account(&|a| json!(c.co_owner_of(a).map(|p| format!("{p:?}"))));
        let reaches = per_account(&|a| json!(c.reaches(&format!("account:{a}"))));
        let mut known: Vec<String> = c.known().iter().map(|k| format!("{k:?}")).collect();
        known.sort();
        let state = c.state();
        json!({
            "agent_accounts": e.agent_accounts(),
            "accounts": e.accounts(),
            "team_roles": team_roles,
            "shared_roles": shared_roles,
            "kind_name": kind_name(saved),
            "whose": whose(saved),
            "already_in": [already_in(saved, None), already_in(saved, Some("t1")), already_in(saved, Some("t2"))],
            "state": [state.kind, state.name],
            "is_team": c.is_team(),
            "hosted": saved.is_hosted(),
            "owners": owners,
            "signers": signers,
            "co_owner": co_owner,
            "owns_here": owns_here,
            "is_me": is_me,
            "name_of_account": name_of_account,
            "co_owner_of": co_owner_of,
            "reaches": reaches,
            "known": known,
            "team_people": sorted(c.team_people().iter().map(|p| format!("{p:?}")).collect()),
            "co_owners": sorted(c.co_owners().iter().map(|p| format!("{p:?}")).collect()),
        })
    }

    /// A read-only link's key on each kind of machine: a personal and a
    /// team machine (just joined), a workspace and a snapshot's box let it
    /// in; a deploy's box, of an account's project or a team's, and one
    /// that is both, don't, and say they admit no guests either. A link
    /// made while the box was a workspace stops working when it's told it's
    /// a deploy's: the relay's channel, which waits on `changed` and then
    /// asks `link` again, closes, and the link stays in `acl.json`.
    #[test]
    fn a_deploys_box_admits_no_links() {
        let load = |name: &str| -> Saved {
            let text = std::fs::read_to_string(Path::new(FIXTURES).join(format!("{name}.json"))).unwrap();
            serde_json::from_str(&text).unwrap()
        };
        let noise = [7u8; 32];
        let key = hex::encode(noise);
        let admitted = |saved: &Saved, tag: &str| {
            let dir = std::env::temp_dir().join(format!("arugula-deploy-links-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let acl = Arc::new(Acl::open(&dir));
            acl.add_link(1, &key, now_ms() + 600_000, None).unwrap();
            let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
            c.install(Some(Enrolled::build(saved.clone(), Arc::new(DeviceKeys::generate()), &acl, false, false)));
            let got = c.link(&noise);
            (c, acl, dir, got)
        };
        for (name, want) in [
            ("personal-joined", true),
            ("team-joined", true),
            ("hosted-team", true),
            ("hosted-snapshot", true),
            ("hosted-deploy", false),
            ("hosted-deploy-team", false),
            ("hosted-both", false),
        ] {
            let (c, _, dir, got) = admitted(&load(name), name);
            assert_eq!(got.is_some(), want, "{name}: {got:?}");
            assert_eq!(c.admits_links_and_guests(), want, "{name}: links and guests");
            if let Some(p) = got {
                assert!(p.id().starts_with("link:"), "{name}: {}", p.id());
            }
            let _ = std::fs::remove_dir_all(&dir);
        }

        // Made on a workspace, then the box is told it's a deploy's.
        let mut saved = load("hosted-team");
        let (c, acl, dir, before) = admitted(&saved, "switch");
        let was = before.expect("a workspace lets the link in");
        let mut changed = c.changed.subscribe();
        changed.mark_unchanged();
        saved.hosted_mut().unwrap().purpose = saved.purpose().unwrap().or(Purpose::Deploy);
        c.install(Some(Enrolled::build(saved, Arc::new(DeviceKeys::generate()), &acl, false, false)));
        assert!(changed.has_changed().unwrap(), "the channel's loop is woken");
        let now = c.link(&noise);
        assert!(now.is_none(), "the same key, once it's a deploy's box");
        assert_eq!(crate::e2e::no_longer(now, &was), Some(crate::e2e::UNTRUSTED), "its open channel closes");
        assert!(!c.admits_links_and_guests(), "nor a guest's invite");
        assert!(acl.list().iter().any(|g| g.key.as_deref() == Some(key.as_str())), "the link stays in acl.json");
        let _ = std::fs::remove_dir_all(&dir);

        // Not enrolled: with no control.json, a machine of its own admits
        // guests as it always has; with one that won't load, it doesn't.
        let dir = std::env::temp_dir().join(format!("arugula-deploy-links-{}-unloaded", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Arc::new(Acl::open(&dir));
        let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
        assert!(c.enrolled().is_none() && c.admits_links_and_guests(), "no control.json");
        std::fs::write(dir.join(FILE), "not json").unwrap();
        let c = Control::new(&dir, vec![], String::new(), acl, false);
        assert!(c.enrolled().is_none(), "the file doesn't load");
        assert!(!c.admits_links_and_guests(), "a control.json that won't load");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The access view (Arugula #681) says exactly whom [`Enrolled::build`]
    /// admits through control, as what, on every kind of machine and every
    /// purpose the fixtures cover: the owner's account, the roster's people
    /// by the role the machine gives them (a hosted editor as the owner,
    /// nobody on a deploy's box, everyone on a snapshot's), and no one else.
    #[test]
    fn the_access_view_admits_whom_the_enrollment_admits() {
        let names = std::fs::read_dir(FIXTURES).unwrap().filter_map(|e| {
            let n = e.unwrap().file_name().into_string().unwrap();
            n.strip_suffix(".json").filter(|n| !n.ends_with(".who")).map(str::to_owned)
        });
        let mut seen = 0;
        for name in names {
            let dir = std::env::temp_dir().join(format!("arugula-access-fixtures-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let text = std::fs::read_to_string(Path::new(FIXTURES).join(format!("{name}.json"))).unwrap();
            let saved: Saved = serde_json::from_str(&text).unwrap();
            let acl = Arc::new(Acl::open(&dir));
            let e = Enrolled::build(saved.clone(), Arc::new(DeviceKeys::generate()), &acl, true, false);
            // Whom control's tokens admit, by account, as what (Arugula
            // #2308): the machine's own account as the owner, and its team
            // by the roles the roster control sent gives them here (a
            // locked team's owners alone; nobody on a deploy's box): the
            // owner, or their role.
            let mut admits: BTreeMap<String, &str> = BTreeMap::new();
            if !saved.purpose().is_some_and(Purpose::deploys) {
                admits.insert(saved.cert.account.clone(), "owner");
                if let Some(t) = saved.team()
                    && let Some(r) = &t.roster
                {
                    for m in r.members.iter().filter(|m| !t.locked || m.role == TeamRole::Owner) {
                        let role = match e.team_roles.get(&format!("account:{}", m.account)) {
                            None => "owner",
                            // A team owner on a person's machine: a
                            // teammate, who watches (#1180).
                            Some(Role::Owner | Role::Viewer) => "viewer",
                            Some(Role::Editor) => "editor",
                        };
                        admits.insert(m.account.clone(), role);
                    }
                }
            }
            let c = Control::new(&dir, vec![], String::new(), acl.clone(), false);
            c.install(Some(e));
            // What the machine holds of its own, on every kind alike: a
            // tailnet share, a session link, a pane link, an ssh guest and
            // trust. None of them goes through `build`, so each is listed
            // whatever the kind.
            let link = crate::acl::Grant {
                session: 1,
                principal: "link:abc".into(),
                name: "someone with a link".into(),
                role: Role::Viewer,
                by: "owner".into(),
                at: 5,
                from: None,
                root: None,
                key: Some("ab".repeat(32)),
                expires: Some(u64::MAX),
            };
            let share = crate::acl::Grant {
                session: 1,
                principal: "tailnet:friend@example.com".into(),
                name: "friend@example.com".into(),
                role: Role::Editor,
                key: None,
                expires: None,
                ..link.clone()
            };
            // Shares with an account and with a team: both admitted through
            // `build` alone (the account's devices from `peers`, the team's
            // members from its checked roster), so a deploy's box, which
            // admits no one, must not list them.
            let account_share = crate::acl::Grant {
                principal: "account:z9".into(),
                name: "zed".into(),
                role: Role::Viewer,
                root: Some("0".repeat(16)),
                ..share.clone()
            };
            let team_share =
                crate::acl::Grant { principal: "team:t9".into(), name: "Nine".into(), ..account_share.clone() };
            let view = crate::ops::access::compose(crate::ops::access::Pieces {
                name: "box".into(),
                owner: "owner".into(),
                roster: c.roster_view(),
                grants: vec![share, account_share, team_share, link],
                shares: vec![arugula_proto::api::Share {
                    id: 1,
                    pane: 1,
                    created_ms: 1,
                    expires_ms: u64::MAX,
                    token: None,
                    path: None,
                    url: None,
                }],
                guests: Some(vec![
                    serde_json::from_value(serde_json::json!({ "id": 1, "pane": 1, "expires_ms": u64::MAX })).unwrap(),
                ]),
                guest_ssh: true,
                trust: vec![(1, "tailnet:friend@example.com".into(), u64::MAX)],
                panes: vec![],
            });
            let mut says: BTreeMap<String, &str> = BTreeMap::new();
            let mut held: Vec<&str> = Vec::new();
            for r in &view.rows {
                if !matches!(r.kind.as_str(), "owner" | "team_owner" | "team_role") {
                    held.push(r.kind.as_str());
                    continue;
                }
                let account = r
                    .principal
                    .as_deref()
                    .and_then(|p| p.strip_prefix("account:"))
                    .unwrap_or_else(|| panic!("{name}: {r:?}"));
                says.insert(account.to_owned(), r.role.as_str());
            }
            assert_eq!(says, admits, "{name}: the view and the enrollment disagree");
            let expect_held: &[&str] = if saved.purpose().is_some_and(Purpose::deploys) {
                &["share", "link", "link", "guest", "trust"]
            } else {
                &["share", "share", "team_share", "link", "link", "guest", "trust"]
            };
            assert_eq!(held, expect_held, "{name}: what the machine holds");
            let _ = std::fs::remove_dir_all(&dir);
            seen += 1;
        }
        assert_eq!(seen, 12, "every fixture was read");
    }

    /// #672: `control.json` files written by the code before the kind was
    /// one type, one per kind and purpose (`tests/fixtures/control-json`),
    /// load, and decide as recorded beside each (`<name>.who.json`): who
    /// gets in and as what, who may sign for its project, and what it says
    /// of itself and of each account. Since device keys went (Arugula
    /// #2308) a personal or team machine loads joined on control's word,
    /// and nobody gets in by a device: the records were made again then.
    #[test]
    fn control_json_from_before_the_kind_was_one_type_loads_and_decides_the_same() {
        let mut names: Vec<String> = std::fs::read_dir(FIXTURES)
            .unwrap()
            .filter_map(|e| {
                let n = e.unwrap().file_name().into_string().unwrap();
                n.strip_suffix(".json").filter(|n| !n.ends_with(".who")).map(str::to_owned)
            })
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "hosted-account",
                "hosted-both",
                "hosted-deploy",
                "hosted-deploy-team",
                "hosted-snapshot",
                "hosted-team",
                "hosted-team-locked",
                "personal",
                "personal-joined",
                "team",
                "team-joined",
                "team-locked"
            ]
        );
        for name in names {
            let dir = std::env::temp_dir().join(format!("arugula-control-fixtures-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let read =
                |suffix: &str| std::fs::read_to_string(Path::new(FIXTURES).join(format!("{name}{suffix}"))).unwrap();
            let text = read(".json");
            let saved: Saved = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            let kind = |s: &Saved| match &s.kind {
                MachineKind::Personal => "personal".to_owned(),
                MachineKind::Team(t) => format!("team {} {}", t.roster.is_some(), t.locked),
                MachineKind::Hosted(h) => format!(
                    "hosted {:?} {}",
                    h.purpose,
                    h.team.as_ref().map_or("account".to_owned(), |t| format!("team {}", t.locked))
                ),
            };
            let want = match name.as_str() {
                "personal" | "personal-joined" => "personal",
                "team-joined" => "team false false",
                "team" => "team true false",
                "team-locked" => "team true true",
                "hosted-account" => "hosted People account",
                "hosted-team" => "hosted People team false",
                "hosted-team-locked" => "hosted People team true",
                "hosted-deploy" => "hosted Deploy account",
                "hosted-deploy-team" => "hosted Deploy team false",
                "hosted-snapshot" => "hosted Snapshot team false",
                "hosted-both" => "hosted Both account",
                _ => unreachable!(),
            };
            assert_eq!(kind(&saved), want, "{name}");
            // Since device keys went (Arugula #2308) a personal or team
            // machine loads joined on control's word, and every file is
            // written back without what nobody gets in by now; what's
            // written reads back the same.
            let hosted = name.starts_with("hosted");
            assert_eq!(saved.by_control().is_some(), !hosted, "{name}");
            let written = serde_json::to_value(&saved).unwrap();
            let again: Saved = serde_json::from_value(written.clone()).unwrap();
            assert_eq!(serde_json::to_value(&again).unwrap(), written, "{name}: written differently");
            // The same decisions.
            let got = outcomes(&saved, &dir);
            if std::env::var_os("ARUGULA_WRITE_FIXTURES").is_some() {
                let path = Path::new(FIXTURES).join(format!("{name}.who.json"));
                std::fs::write(path, serde_json::to_vec_pretty(&got).unwrap()).unwrap();
            }
            let who: serde_json::Value = serde_json::from_str(&read(".who.json")).unwrap();
            for (k, v) in who.as_object().unwrap() {
                assert_eq!(&got[k], v, "{name}: {k} decided differently");
            }
            assert_eq!(
                got.as_object().unwrap().len(),
                who.as_object().unwrap().len(),
                "{name}: a decision not recorded"
            );
        }
    }

    /// #672: a `control.json` that says something no kind can be doesn't
    /// load (the daemon logs why and what to do, and runs as not joined,
    /// letting nobody in): a roster, members' certificates or a lock with
    /// no team pinned, a team that isn't the hosted delegation's owner, or
    /// no team where the delegation names one. One with both `deploy` and
    /// `builder` set does load, as [`Purpose::Both`], and is written back
    /// with both.
    #[test]
    fn control_json_that_no_kind_can_be_doesnt_load() {
        let read = |name: &str| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(Path::new(FIXTURES).join(format!("{name}.json"))).unwrap()).unwrap()
        };
        let refused = |v: serde_json::Value| serde_json::from_value::<Saved>(v).err().map(|e| e.to_string());
        let said = |v: serde_json::Value, what: &str| {
            let e = refused(v).unwrap_or_else(|| panic!("loaded: {what}"));
            assert!(e.contains("not loading it"), "{what}: {e}");
            assert!(
                e.contains("`arugulad leave`") || e.contains("rebuild the workspace"),
                "{what}: says what to do: {e}"
            );
            e
        };
        // A machine that pinned its account's root loads on control's word
        // (Arugula #2308) with no team's roster, lock or members'
        // certificates when it pins no team, however they were written.
        let mut team = read("team-locked");
        team.as_object_mut().unwrap().remove("team");
        let mut pinless = read("personal-joined");
        pinless["locked"] = true.into();
        let mut certs = read("personal-joined");
        certs["team_certs"] = read("team")["team_certs"].clone();
        for v in [team, pinless, certs, read("personal-joined")] {
            let s: Saved = serde_json::from_value(v).unwrap();
            assert!(s.by_control().is_some() && s.team().is_none(), "{s:?}");
        }
        // Joined on control's word, members' certificates are something
        // else's.
        let mut by_control = serde_json::to_value(serde_json::from_value::<Saved>(read("team")).unwrap()).unwrap();
        assert!(refused(by_control.clone()).is_none(), "the file itself loads");
        by_control["team_certs"] = read("team")["team_certs"].clone();
        assert!(said(by_control, "members' certificates on control's word").contains("certificates"));
        let mut hosted = read("hosted-team");
        hosted.as_object_mut().unwrap().remove("team");
        let e = said(hosted, "a hosted roster with no pin");
        assert!(e.contains("no team pinned") && e.contains("rebuild the workspace"), "a hosted machine's advice: {e}");

        let mut no_team = read("hosted-team");
        for f in ["team", "roster", "team_certs", "team_names", "former_members"] {
            no_team.as_object_mut().unwrap().remove(f);
        }
        assert!(said(no_team, "a team's delegation with no team").contains("isn't the hosted delegation's owner"));
        let mut other_team = read("hosted-team");
        other_team["team"]["team"] = "t2".into();
        assert!(said(other_team, "another team than the delegation's").contains("isn't the hosted delegation's owner"));
        let mut with_team = read("hosted-account");
        for f in ["team", "roster", "team_certs"] {
            with_team[f] = read("team")[f].clone();
        }
        assert!(said(with_team, "an account's delegation with a team").contains("isn't the hosted delegation's owner"));
        let mut no_owner = read("hosted-account");
        no_owner["hosted"]["delegation"]["owner"] = "nobody".into();
        assert!(said(no_owner, "a delegation naming no owner").contains("names no owner"));

        // Both flags: what the code before could write, loaded as it decided.
        let both: Saved = serde_json::from_value(read("hosted-both")).unwrap();
        assert_eq!(both.purpose(), Some(Purpose::Both));
        let back = serde_json::to_value(&both).unwrap();
        assert_eq!((back["hosted"]["deploy"].as_bool(), back["hosted"]["builder"].as_bool()), (Some(true), Some(true)));
    }

    /// #672: a purpose only closes. A deploy's box (nobody in) stays one
    /// whatever it's told next; one told it's a snapshot's too is both, and
    /// still lets nobody in. `arugulad leave` works on a file that doesn't
    /// load, so a machine can get out of one.
    #[test]
    fn a_hosted_boxs_purpose_only_closes() {
        use Purpose::*;
        for (held, told, want) in [
            (People, People, People),
            (People, Deploy, Deploy),
            (People, Snapshot, Snapshot),
            (Deploy, People, Deploy),
            (Deploy, Snapshot, Both),
            (Snapshot, Deploy, Both),
            (Snapshot, People, Snapshot),
            (Both, People, Both),
            (Both, Deploy, Both),
            (Both, Snapshot, Both),
        ] {
            assert_eq!(held.or(told), want, "{held:?} told {told:?}");
        }
        assert!(Both.deploys() && Both.builds_snapshot() && Deploy.deploys() && !Deploy.builds_snapshot());
        assert!(Snapshot.builds_snapshot() && !Snapshot.deploys() && !People.deploys() && !People.builds_snapshot());
        let both: Saved =
            serde_json::from_slice(&std::fs::read(Path::new(FIXTURES).join("hosted-both.json")).unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("arugula-both-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let acl = Acl::open(&dir);
        let e = Enrolled::build(both, Arc::new(DeviceKeys::generate()), &acl, true, false);
        assert!(e.team_roles.is_empty() && e.accounts().is_empty() && e.agent_accounts().is_empty());
    }

    /// #672: `arugulad leave` on a file that doesn't load still forgets
    /// it, telling the control the file names.
    #[tokio::test]
    async fn leave_forgets_a_file_that_doesnt_load() {
        let dir = std::env::temp_dir().join(format!("arugula-leave-unloadable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        DeviceKeys::load_or_create(&dir.join(KEY_FILE)).unwrap();
        std::fs::write(dir.join(FILE), r#"{"url": "http://127.0.0.1:9", "locked": true}"#).unwrap();
        leave(&dir, "127.0.0.1:7681").await.unwrap();
        assert!(!dir.join(FILE).exists());
        // Nothing to leave, then.
        assert!(leave(&dir, "127.0.0.1:7681").await.is_err());
        // No control named, and no key: the file still goes.
        std::fs::remove_file(dir.join(KEY_FILE)).unwrap();
        std::fs::write(dir.join(FILE), r#"{"locked": true}"#).unwrap();
        leave(&dir, "127.0.0.1:7681").await.unwrap();
        assert!(!dir.join(FILE).exists());
    }
}
