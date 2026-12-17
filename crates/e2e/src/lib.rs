//! End-to-end encryption between clients and daemons (the control track;
//! design in docs/control-e2e.md).
//!
//! - [`keys`]: a device's two key pairs (X25519 for Noise, Ed25519 for
//!   signing) and their file.
//! - [`cert`]: device certificates and revocations as control still holds
//!   them, a machine's join code and its join's MACs, and Ed25519 checks.
//!   Checking a chain of certificates went with device keys (#1007, #2334).
//! - [`channel`]: the Noise IK channel and what travels inside it.
//! - [`block`]: block channels' grants (M50): a block's frame opening a
//!   channel to one block with a key the device signed for it.
//! - [`deploy`]: a deploy's approval (M218): a project owner's passkey
//!   over the deploy's operation (DK4).
//! - [`hosted`]: hosted machines (M178): project delegations, and the
//!   certificates control signs under them.
//! - [`preview`]: public previews' grants (M187): control opening a
//!   channel to one public port of a hosted machine, for a stranger.
//! - [`run`]: a run's lifecycle (S37's eight states, M210) and the event a
//!   daemon signs when it reports a move.
//! - [`project_grant`]: the standing project grant (M211): an owner's
//!   passkey lets the platform start runs on the project's hosted machines
//!   (DK6).
//! - [`passkey`]: an account's passkey log (DK3), which the hub publishes,
//!   and the one check of a passkey's assertion against it.

pub mod block;
pub mod cert;
pub mod channel;
pub mod deploy;
pub mod drivers;
pub mod hosted;
pub mod keys;
pub mod mux;
pub mod passkey;
pub mod preview;
pub mod project_grant;
pub mod push;
pub mod run;
pub mod session;
pub mod team;

#[cfg(test)]
mod frozen;

pub use cert::{Cert, Kind, Revocation, Trust};
pub use keys::DeviceKeys;

/// Random bytes from the OS.
pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("the OS random source");
    b
}

/// Milliseconds since the epoch.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
