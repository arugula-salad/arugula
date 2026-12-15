//! `arugula login`: this CLI signed in to Arugula cloud from a browser
//! (#1151), or with `--device` as one of the account's devices.

use crate::http::{self};
use crate::{Cli, control, socket, ssh, util};

#[derive(clap::Args)]
pub struct Args {
    /// The control [default: the one this machine's daemon joined, else
    /// https://control.arugula.io].
    url: Option<String>,
    /// What the account calls this terminal [default: Arugula CLI on
    /// <hostname>].
    #[arg(long)]
    name: Option<String>,
    /// Sign in from a browser: the default. Click Allow there, and the CLI
    /// holds a CLI's session of your account, with no key. With it, an
    /// older control that can't tell a CLI's session from a browser's is
    /// refused rather than joined as a device.
    #[arg(long, conflicts_with_all = ["device", "account"])]
    browser: bool,
    /// Join as one of the account's devices instead, with a key and a code
    /// another device approves: for an older control, or a device you
    /// already have that holds a key.
    #[arg(long)]
    device: bool,
    /// With `--device`: the account's fingerprint, as the approving device
    /// shows it (Devices and machines…), checked too. Only needed with an
    /// older control or daemon, whose link has no secret to answer.
    #[arg(long, value_name = "FINGERPRINT")]
    account: Option<String>,
}

pub fn run(args: &Args, cli: &Cli) -> anyhow::Result<i32> {
    let Args { url, name, browser, device, account } = args;
    // This machine's daemon: the control it joined, and its id there.
    let host = http::send_op::<arugula_proto::op::ops::HostGet>(
        &http::Target::Socket(socket(cli)),
        &(),
        &arugula_proto::api::Empty {},
    )
    .and_then(|r| r.json())
    .ok();
    let joined = host.as_ref().and_then(|v| v["control"].as_str()).map(|c| c.trim_end_matches('/').to_owned());
    let url = match url {
        Some(u) => u.clone(),
        None => joined.clone().unwrap_or_else(|| ssh::CONTROL.to_owned()),
    };
    let machine = own_machine(host.as_ref(), joined.as_deref(), &url);
    let name = name.clone().unwrap_or_else(|| {
        let h = util::hostname().unwrap_or_default();
        if h.is_empty() { "Arugula CLI".into() } else { format!("Arugula CLI on {h}") }
    });
    // `--account` is the device flow's alone.
    if *device || account.is_some() {
        control::login_device(&url, &name, account.as_deref())?;
        return Ok(0);
    }
    match control::login(&url, &name, machine.as_deref()) {
        Err(e) if !*browser && e.downcast_ref::<control::OlderControl>().is_some() => {
            println!();
            println!("  {e}: joining this terminal as one of your devices instead (`arugula login --device`).");
            control::login_device(&url, &name, None)?;
        }
        Err(e) if e.downcast_ref::<control::OlderControl>().is_some() => {
            anyhow::bail!("{e}; sign in with `arugula login --device` until it's updated");
        }
        r => r?,
    }
    Ok(0)
}

/// This machine's id in the control at `url` (#1207), from its daemon's
/// `GET /api/host` (`host`): when it joined that control (`joined`). A CLI's
/// login has its full use there; other machines have it for a while after
/// the browser's Allow.
fn own_machine(host: Option<&serde_json::Value>, joined: Option<&str>, url: &str) -> Option<String> {
    if joined? != url.trim_end_matches('/') {
        return None;
    }
    let id = host?[arugula_proto::hosts::CONTROL_STATE_KEY]["id"].as_str()?;
    (!id.is_empty()).then(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::own_machine;

    /// The machine a login names (#1207) is this one's id in the control
    /// it signs in to, and none for another control or none joined.
    #[test]
    fn a_login_names_this_machine_in_the_control_it_joined() {
        let host = json!({ "control": "https://control.example/", "control_state": { "state": "joined", "id": "d1" } });
        let joined = Some("https://control.example");
        assert_eq!(own_machine(Some(&host), joined, "https://control.example").as_deref(), Some("d1"));
        assert_eq!(own_machine(Some(&host), joined, "https://control.example/").as_deref(), Some("d1"));
        assert_eq!(own_machine(Some(&host), joined, "https://other.example"), None);
        assert_eq!(own_machine(Some(&host), None, "https://control.example"), None);
        assert_eq!(own_machine(None, joined, "https://control.example"), None);
        let not_owner = json!({ "control": "https://control.example" });
        assert_eq!(own_machine(Some(&not_owner), joined, "https://control.example"), None);
    }
}
