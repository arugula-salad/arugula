//! A session's end lets go of its rows (Arugula #1691): a row's hold (#765)
//! is the session's, so once the session's last pane here is gone nothing
//! could release it, and it blocked every other start until a person did.
//! When a pane closes or exits, the daemon tells control the session's name
//! (`AGENT_SESSION_HOLDS_RELEASE`), and control clears every hold of that
//! session on this machine.
//!
//! The name is read while the pane lives (a closed pane has none), so each
//! pane's is kept from its events. Only a session that has a name, and
//! only when this machine has joined control. It's told in the background,
//! once: the close never waits for it and never fails by it. A control that
//! doesn't have the route yet (404 or 405) is no trouble, and a hold it
//! doesn't clear is released by hand as before.

use std::{collections::HashMap, sync::Arc};

use arugula_control_wire::boards::{AGENT_SESSION_HOLDS_RELEASE, ReleaseSessionHolds, SessionHoldsReleased};
use arugula_proto::{EventKind, PaneId};
use reqwest::Method;
use tokio::sync::broadcast::error::RecvError;
use tracing::{debug, warn};

use crate::{control::CloudRefused, server::App};

/// Watch panes, and release a closed pane's session's holds.
pub fn start(app: Arc<App>) {
    crate::task::spawn(async move {
        let mut events = app.mux.events();
        // Each live pane's session name, as it was last read.
        let mut names: HashMap<PaneId, String> = HashMap::new();
        loop {
            let (pane, kind) = match events.recv().await {
                Ok(e) => match e.pane {
                    Some(p) => (p, e.kind),
                    None => continue,
                },
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            };
            if matches!(kind, EventKind::Closed) {
                let Some(name) = names.remove(&pane) else { continue };
                // Another pane of the same session keeps its holds.
                if names.values().any(|n| n.eq_ignore_ascii_case(&name)) {
                    continue;
                }
                let app = app.clone();
                crate::task::spawn(async move { release(&app, &name).await });
            } else if matches!(kind, EventKind::Opened | EventKind::Prompted | EventKind::Attention { .. }) {
                match crate::agent_mentions::session_name(&app, pane).await {
                    Some(name) => {
                        names.insert(pane, name);
                    }
                    None => {
                        names.remove(&pane);
                    }
                }
            }
        }
    });
}

/// Tell control `session` has ended. Nothing waits for it.
pub async fn release(app: &App, session: &str) {
    if app.control.enrolled().is_none() {
        return;
    }
    let Ok(body) = serde_json::to_value(ReleaseSessionHolds { session: session.to_owned() }) else { return };
    match app.control.cloud_patient(Method::POST, AGENT_SESSION_HOLDS_RELEASE, Some(&body)).await {
        Ok(v) => {
            let released = serde_json::from_value::<SessionHoldsReleased>(v).map_or(0, |r| r.released);
            debug!(session, released, "a closed session let go of its rows");
        }
        Err(why) if quiet(&why) => debug!(session, "a closed session's holds weren't released: {why}"),
        Err(why) => warn!(session, "a closed session's holds weren't released: {why}"),
    }
}

/// A refusal that is no trouble: control from before this route (404 or
/// 405), or nobody to tell.
fn quiet(why: &CloudRefused) -> bool {
    matches!(
        why,
        CloudRefused::Said { status: 404 | 405, .. }
            | CloudRefused::NotJoined
            | CloudRefused::Off
            | CloudRefused::OldControl
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A control without the route is debug noise at most; one that is
    /// down or says no is a warning.
    #[test]
    fn a_control_without_the_route_is_quiet() {
        let said = |status| CloudRefused::Said { status, said: String::new(), reason: None };
        assert!(quiet(&said(404)) && quiet(&said(405)) && quiet(&CloudRefused::NotJoined));
        assert!(!quiet(&said(500)) && !quiet(&said(403)) && !quiet(&CloudRefused::Unreachable("x".into())));
    }
}
