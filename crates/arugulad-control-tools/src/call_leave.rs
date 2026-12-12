//! `leave_call` (Arugula #2230): a character's session asks its talker to
//! hang up, as its owner can ask on the call ("hang up", "that's all"),
//! when the request reached the session as a hand-off instead. The talker
//! says its goodbye at the next gap and leaves; with `end`, the call ends
//! for its owner too, and only while they're the one person on it
//! (`arugulad_base::calls::leave`). The talker runs on this machine with
//! the session, so nothing goes through control but taking it off the
//! call, which the worker does once it's gone.

use arugulad_base::characters::on_calls;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use crate::{
    mcp::tools::{Call, Out, done},
    mux::Api,
};

pub(crate) const TOOL: &str = "leave_call";

pub(crate) const DESCRIPTION: &str = "Take your talker off a voice call it's on, on this machine: it says a short goodbye at the next gap in the talk, then leaves, and the call goes on without it. With end: true the call ends for your person too, as when they hang up, and its summary follows; refused while anyone else is on the call. Use it when a hand-off from the call asks to hang up, end the call or leave it: end only for your person's own request. Call it from your agent block.";

#[derive(Deserialize, JsonSchema)]
pub struct LeaveCallArgs {
    /// The call's room: the room of the hand-off that asked (dm_…, iss_…,
    /// a channel's id).
    pub room: String,
    /// End the call for your person too, when they're alone on it with
    /// you (default false: only you leave).
    #[serde(default)]
    pub end: bool,
}

pub(crate) async fn leave_call(call: &Call<'_>, a: LeaveCallArgs) -> Out {
    let room = a.room.trim();
    if room.is_empty() {
        return Err("leave_call needs the call's room".into());
    }
    // An agent block may hang up its own character's talker only; the
    // owner's own client, any.
    let session = match call.caller.scope.block() {
        Some(pane) => {
            let block = call.app.mux.api(|r| Api::Block(pane, r)).await.flatten();
            let c = block.and_then(|b| on_calls(&call.app.characters, &b.config()));
            Some(c.ok_or("only a character's own session may take its talker off a call")?.session)
        }
        None => None,
    };
    let said = arugulad_base::calls::leave(room, session, a.end).await?;
    done(said, json!({ "room": room, "end": a.end }))
}
