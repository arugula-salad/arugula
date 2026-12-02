//! A board as a block (boards, step 2): a pin of one project
//! board beside the panes. The block holds only which board it is: the
//! board is Arugula control's, which the page reads as the person looking
//! (`web/src/shell/blocks/board.tsx`, drawing the same view as the
//! platform's board page), so no machine keeps a copy and this daemon
//! never sees a row. What it keeps is the layout entry: `{board}`.
//!
//! Boards are on for everyone (native #191). Methods: `state`.

use std::sync::Arc;

use arugula_control_wire::boards::{BoardView, agent_board, text as board_text};
use arugula_proto::block_wire::{Board, BoardCall, BoardConfig, BoardState};
use futures_util::future::BoxFuture;
use serde_json::Value;

use crate::block::{BlockCtx, Summary, TypedBlock};
use crate::server::App;

/// The longest board id kept: a board's id is `brd_` and 32 hex characters.
const MAX: usize = 64;

/// What `capture` of a board block returns: the board's text, as
/// `board_read` prints it, read from control as this machine's agent (the
/// same call, so the same wait). A board that can't be read (offline, no
/// grant, not the owner's to read) is one line saying why.
pub async fn captured(app: &App, board: &str, owner: bool) -> String {
    if !owner {
        return format!("Board {board}: a board is the owner's to read on this machine\n");
    }
    let read = app.control.cloud(reqwest::Method::GET, &agent_board(board), None).await;
    let view = read.map_err(|e| e.to_string()).and_then(|v| {
        serde_json::from_value::<BoardView>(v).map_err(|e| format!("Arugula cloud sent a board I can't read: {e}"))
    });
    match view {
        Ok(v) => board_text(&v),
        Err(why) => format!("Board {board}: can't read it: {}\n", why.split_whitespace().collect::<Vec<_>>().join(" ")),
    }
}

pub struct BoardBlock {
    ctx: BlockCtx,
    config: BoardConfig,
}

impl TypedBlock for BoardBlock {
    type Wire = Board;

    fn create(ctx: BlockCtx, config: BoardConfig) -> Result<Arc<Self>, String> {
        let b = Arc::new(BoardBlock { ctx, config });
        // Pages already connected hear of a new block's state only when it
        // changes: say it once.
        b.ctx.changed();
        Ok(b)
    }

    fn check(config: &BoardConfig) -> Result<(), String> {
        let rest = config.board.strip_prefix("brd_").unwrap_or_default();
        if config.board.len() > MAX || rest.is_empty() || !rest.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("a board block is named by a board's id, brd_…".into());
        }
        Ok(())
    }

    fn config(&self) -> BoardConfig {
        self.config.clone()
    }

    fn state(&self) -> BoardState {
        // The same: there is nothing here the layout entry doesn't say.
        BoardState { board: self.config.board.clone() }
    }

    fn text(&self) -> String {
        format!("Board {}\n", self.config.board)
    }

    fn call(&self, call: BoardCall, _by: Option<&str>) -> BoxFuture<'static, Result<Value, String>> {
        match call {}
    }

    fn summary(&self) -> Summary {
        Summary { title: Some("Board".into()), ..Summary::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    fn cfg(v: Value) -> Result<BoardConfig, String> {
        let c = serde_json::from_value::<BoardConfig>(v).map_err(|e| e.to_string())?;
        BoardBlock::check(&c).map(|()| c)
    }

    #[test]
    fn a_board_block_is_a_board_id_and_nothing_else() {
        assert!(cfg(json!({ "board": "brd_0123abcd" })).is_ok());
        assert!(cfg(json!({})).is_err());
        assert!(cfg(json!({ "board": "" })).is_err());
        assert!(cfg(json!({ "board": "iss_0123" })).is_err());
        assert!(cfg(json!({ "board": "brd_x/../y" })).is_err());
        assert_eq!(json!(cfg(json!({ "board": "brd_ab" })).unwrap()), json!({ "board": "brd_ab" }));
    }
}
