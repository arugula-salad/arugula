//! `arugula call-summary ROOM [--to SEQ]` (Arugula #2173): write a call's
//! summary again, on the machine that transcribed it, for a call whose
//! summary never ran (the machine restarted or updated mid-call). Through
//! the daemon (the `calls.summarise` operation), which asks control for
//! the call's ticket: given once per call, and only to a machine of the
//! account that transcribed it.

use super::Ctx;
use crate::http::call_raw;
use crate::util::print_json;
use arugula_proto::{calls::CallSummariseRequest, op::ops::CallSummarise};

#[derive(clap::Args)]
pub struct Args {
    /// The call's room: a channel's, a DM's or a staff room's id, or an
    /// issue's (`iss_…`).
    room: String,
    /// The call's last transcript post (its seq in the room). Without it,
    /// the room's last.
    #[arg(long)]
    to: Option<i64>,
}

pub fn run(args: Args, ctx: Ctx) -> anyhow::Result<i32> {
    let Ctx { sock, json_out } = ctx;
    let req = CallSummariseRequest { room: args.room.trim().to_owned(), to: args.to };
    let (done, v) = call_raw::<CallSummarise>(&sock, &(), &req)?;
    match json_out {
        true => print_json(&v),
        false => println!("{}", done.sentence(&req.room)),
    }
    Ok(0)
}
