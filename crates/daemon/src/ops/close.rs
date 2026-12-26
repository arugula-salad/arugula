//! `close`: a pane or block, ending what runs in it; its output stays in
//! history. Over HTTP (`arugula close`, the web) and as MCP's `close`.

use arugula_proto::{
    BlockType, PaneId,
    api::{Closed, Empty, PaneSummary},
    op::ops::ClosePane,
};

use super::{Cx, Handle, OpError};
use crate::{
    machine_sessions::Pane,
    mcp::{
        ops::{McpOp, Surface},
        tools::{Call, CloseArgs, Human, Out, done},
    },
    mux::Api,
    server::App,
};

impl Handle for ClosePane {
    async fn handle(cx: &Cx<'_>, id: arugula_proto::PaneId, _: Empty) -> Result<Closed, OpError> {
        use arugula_proto::op::Op;
        let mut alone = None;
        if let Err(refused) = cx.may(Self::ACCESS, id).await {
            // A board's lead closes the agents its board's starts opened
            // here, in their own tabs (Arugula #1471).
            let me = match &cx.via {
                super::Via::Mcp(call) => call.me(),
                super::Via::Http { .. } => None,
            };
            match me {
                Some(me) if crate::ladder::lead_closes(cx.app, me, id).await => {}
                // A PR or Doc block an agent this caller may close opened
                // goes as it would with that agent (Arugula #1853).
                Some(me) if opener_closes(cx.app, me, id).await => {}
                // A chief of staff closes its own block as its recipe says
                // when it stands down, whoever started it (Arugula #2234).
                Some(me) if me == id && crate::chief::is_chief(cx.app, me).await => {}
                // A chief of staff closes the agents its own cards started,
                // alone (Arugula #1771).
                Some(me) => match crate::chief::closes(cx.app, me, id).await {
                    Ok(Some(chief)) => alone = Some(chief),
                    Ok(None) => return Err(refused),
                    Err(why) => return Err(OpError::Forbidden(why)),
                },
                None => return Err(refused),
            }
        }
        // An agent's invites (#234) are the owner's to close, not an agent's.
        if cx.agent_or_guest() && crate::api::is_invite(cx.app, id).await {
            return Err(OpError::Forbidden(crate::invite::CLOSE_OWNER_ONLY.into()));
        }
        let closed = close(cx.app, id).await.map(|(closed, _)| closed).ok_or(OpError::NoPane(id))?;
        if let Some((chief, did)) = alone {
            crate::chief::record(cx.app, &chief, crate::chief::Alone::Close, &format!("close:%{id}"), &did).await;
        }
        Ok(closed)
    }
}

/// The agents whose close takes display block `id` with it (Arugula #1743):
/// its opener and theirs in turn, nearest first, while they're open.
/// Empty for a block that stays when its agent closes.
pub(crate) fn openers(panes: &[PaneSummary], id: PaneId) -> Vec<PaneId> {
    let of = |p: PaneId| panes.iter().find(|s| s.info.id == p);
    if !of(id).is_some_and(|p| p.info.kind.spec().closes_with_agent) {
        return vec![];
    }
    let (mut out, mut seen, mut at) = (vec![], vec![id], id);
    while let Some(up) = of(at).and_then(|p| p.info.started_by.as_ref()).and_then(|s| s.block) {
        let Some(p) = of(up).filter(|_| !seen.contains(&up)) else { break };
        seen.push(up);
        if p.info.kind == BlockType::Agent {
            out.push(up);
        }
        at = up;
    }
    out
}

/// Whether agent block `me` may close display block `id` because it may
/// close an agent that opened it: one it is, or started, or leads on a
/// board.
async fn opener_closes(app: &App, me: PaneId, id: PaneId) -> bool {
    let panes = app.mux.api(Api::Panes).await.unwrap_or_default();
    for a in openers(&panes, id) {
        let by = panes.iter().find(|p| p.info.id == a).and_then(|p| p.info.started_by.as_ref()).and_then(|s| s.block);
        if a == me || by == Some(me) || crate::ladder::lead_closes(app, me, a).await {
            return true;
        }
    }
    false
}

/// Close block `id`, as `close` does once it's let: its worktree removed
/// only if nothing would be lost. A block a ladder start opened (aru-143)
/// is told to control at once, so its board's grant has the slot back for
/// the next start; the bool says control was told. None: no such pane.
pub(crate) async fn close(app: &App, id: arugula_proto::PaneId) -> Option<(Closed, bool)> {
    // A block that owns a worktree (AR-2), or that a ladder start opened:
    // read it before the block goes.
    let config = app.mux.api(|r| Api::Block(id, r)).await.flatten().map(|b| b.config());
    let owned: Option<crate::worktree::Owned> =
        config.as_ref().and_then(|c| c.get("worktree").cloned()).and_then(|w| serde_json::from_value(w).ok());
    let ladder = config.as_ref().is_some_and(|c| c["work"].get("ladder").is_some_and(|l| !l.is_null()));
    let place = match ladder {
        true => app
            .mux
            .api(Api::Panes)
            .await
            .unwrap_or_default()
            .iter()
            .find(|p| p.info.id == id)
            .map(|p| Pane::of(p).place),
        false => None,
    };
    // An agent block's display blocks go with it (Arugula #1743).
    let opened = app.mux.api(|r| Api::Opened(id, r)).await.unwrap_or_default();
    if app.mux.api(|r| Api::Close(id, r)).await != Some(true) {
        return None;
    }
    let told = match &place {
        Some(place) => crate::board_state::tell_closed(app, id, place).await,
        None => false,
    };
    // The block is closed whatever comes of its worktree, which is
    // removed only if nothing would be lost.
    let worktree = match owned {
        Some(w) => Some(match crate::worktree::local(app).await {
            Ok(runner) => crate::worktree::settle(&runner, &w).await,
            Err(e) => crate::worktree::kept(&w, format!("couldn't check it: {e}")),
        }),
        None => None,
    };
    Some((Closed { worktree, opened }, told))
}

impl McpOp for ClosePane {
    const SURFACE: Surface = Surface::Tool {
        name: "close",
        title: "Close a pane",
        description: "Close a pane or block, ending what runs in it. A block that owns a git worktree (start_agent with worktree, or an agent on an issue) has it removed, with its local branch, only if nothing is uncommitted or unpushed and the branch is merged into its base (or its squash-merged PR's head is exactly HEAD, which gh says); otherwise worktree says kept and why. Never forced. With to: an agent a board's start opened on another of your machines (start_agent with board and to), freeing its slot under the board's grant. A board's lead also closes the agents its board's starts opened on its own machine, in their own tabs, and a chief of staff the agents its own approved cards started (logged in its staff room, within its daily budget) and its own block. An agent may also close a PR, issue, diff, Doc or file block that an agent it may close opened.",
        destructive: true,
        idempotent: false,
        open_world: false,
        human: Human::In("run"),
    };
    type Args = CloseArgs;
    type Answer = crate::mcp::results::ClosedPane;

    // A `to` that isn't this machine went to `ladder::stop` before here.
    async fn args(_: &Call<'_>, a: &CloseArgs) -> Result<(arugula_proto::PaneId, Empty), String> {
        Ok((a.pane.id()?, Empty {}))
    }

    fn answer(_: &Call<'_>, _: &CloseArgs, &pane: &arugula_proto::PaneId, closed: Closed) -> Out {
        let n = closed.opened.len();
        let with = match n {
            0 => String::new(),
            1 => ", and the 1 block it opened".into(),
            n => format!(", and the {n} blocks it opened"),
        };
        let summary = match &closed.worktree {
            Some(w) => format!("Closed %{pane}{with}; {}", crate::worktree::sentence(w)),
            None => format!("Closed %{pane}{with}"),
        };
        done(
            summary,
            crate::mcp::results::ClosedPane { pane, worktree: closed.worktree, opened: closed.opened, machine: None },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arugula_proto::{PaneInfo, StartedBy};

    fn pane(id: PaneId, kind: BlockType, by: Option<PaneId>) -> PaneSummary {
        let mut info: PaneInfo = serde_json::from_value(serde_json::json!({
            "id": id, "epoch": 1, "cwd": null, "command": null, "running": true, "policy": { "kind": "shell" },
        }))
        .unwrap();
        info.kind = kind;
        info.started_by = by.map(|b| StartedBy { by: "mcp:claude".into(), block: Some(b), ..Default::default() });
        PaneSummary { session: 1, session_name: "s".into(), tab: 1, tab_name: None, info }
    }

    /// Arugula #1853: a lead (1) started an agent (2), whose shell (3)
    /// started another agent (4), which opened a PR (5) and a Doc (6). Each
    /// goes with 4, then 2: either's closer may close it alone.
    #[test]
    fn a_display_block_goes_with_each_agent_above_it() {
        let panes = [
            pane(1, BlockType::Agent, None),
            pane(2, BlockType::Agent, Some(1)),
            pane(3, BlockType::Terminal, Some(2)),
            pane(4, BlockType::Agent, Some(3)),
            pane(5, BlockType::Forge, Some(4)),
            pane(6, BlockType::Doc, Some(4)),
            pane(7, BlockType::Doc, Some(9)),
        ];
        assert_eq!(openers(&panes, 5), vec![4, 2, 1]);
        assert_eq!(openers(&panes, 6), vec![4, 2, 1]);
        // A terminal or an agent stays when its agent closes: none.
        assert_eq!(openers(&panes, 3), Vec::<PaneId>::new());
        assert_eq!(openers(&panes, 4), Vec::<PaneId>::new());
        // Its agent closed already: nobody's to close but the person's.
        assert_eq!(openers(&panes, 7), Vec::<PaneId>::new());
    }
}
