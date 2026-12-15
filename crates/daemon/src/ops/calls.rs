//! `calls.summarise` (Arugula #2173): a call's summary, run again by hand
//! on the machine that transcribed it (`arugula calls summarise`), for a call
//! whose summary never ran.

use arugula_proto::{
    calls::{CallSummariseRequest, CallSummarised},
    op::ops::CallSummarise,
};
use axum::http::StatusCode;

use super::{Cx, Handle, OpError};

impl Handle for CallSummarise {
    async fn handle(cx: &Cx<'_>, _: (), req: CallSummariseRequest) -> Result<CallSummarised, OpError> {
        let room = req.room.trim();
        if room.is_empty() {
            return Err(OpError::Status(StatusCode::BAD_REQUEST, "say which room's call".into()));
        }
        crate::calls::summarise_by_hand(cx.app, room, req.to)
            .await
            .map_err(|why| OpError::Status(StatusCode::CONFLICT, why))
    }
}
