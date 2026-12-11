//! A call's summary run again by hand (Arugula #2173): `arugula calls
//! summarise`, the `calls.summarise` operation. The machine that
//! transcribed a call asks control for a ticket for its room's transcript
//! posts up to a seq, and writes the summary, as it would have when the
//! call ended.

use serde::{Deserialize, Serialize};

/// What to summarise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSummariseRequest {
    /// The call's room: a channel, a DM, a staff room or an issue's thread.
    pub room: String,
    /// Its last transcript post to summarise; without it, the room's last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub to: Option<i64>,
}

/// What came of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSummarised {
    /// The call's first and last transcript posts.
    pub from: i64,
    pub to: i64,
    /// The summary's post in the room; none when the call was too short to
    /// summarise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub seq: Option<i64>,
}

impl CallSummarised {
    /// What the CLI says of it.
    pub fn sentence(&self, room: &str) -> String {
        match self.seq {
            Some(seq) => format!("Posted the summary of {room}'s posts {} to {} at seq {seq}.", self.from, self.to),
            None => format!("{room}'s posts {} to {} are too short to summarise.", self.from, self.to),
        }
    }
}
