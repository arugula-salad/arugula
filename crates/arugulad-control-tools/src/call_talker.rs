//! A character's talker on a call (Arugula #2002), as the base's calls
//! need it ([`arugulad_base::calls::Talkers`]): its pack ([`call_pack`],
//! #2004) and its reads ([`call_reads`], #2005), each made as the talker
//! with the call's read-only credential. The base runs the worker and
//! hands it what these answer; it never holds a control credential.

use std::sync::Arc;

use arugulad_base::{
    acting::Acting,
    calls::{TalkerSession, Talkers},
    characters::Character,
};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use crate::{
    call_pack::{self, CallPerson, PackAsk, TalkerPack},
    call_reads::{self, ReadAsk, ReadDone, Talker},
    server::App,
};

/// What the base asks of talkers here.
pub struct Hooks;

impl Talkers for Hooks {
    fn start<'a>(
        &'a self,
        app: &'a App,
        c: &'a Character,
        owner: &'a str,
        room: &'a str,
        people: Vec<Value>,
    ) -> BoxFuture<'a, Result<Arc<dyn TalkerSession>, String>> {
        Box::pin(async move {
            let ask = PackAsk::of(c, owner, room, people_of(people))?;
            let pack = call_pack::build(app, &ask).await?;
            let talker = Talker::new(ask, arugula_e2e::now_ms());
            Ok(Arc::new(Session { pack, talker }) as Arc<dyn TalkerSession>)
        })
    }
}

/// Who's on the call, as the worker said (`{kind, id, name, identity}`):
/// its own joins left out.
pub fn people_of(people: Vec<Value>) -> Vec<CallPerson> {
    people
        .into_iter()
        .filter_map(|p| serde_json::from_value::<CallPerson>(p).ok())
        .filter(|p| p.kind != "transcriber")
        .collect()
}

/// One talker: its pack, and its reads.
struct Session {
    pack: TalkerPack,
    talker: Talker,
}

impl TalkerSession for Session {
    fn acting(&self) -> Acting {
        self.talker.ask.acting()
    }

    fn pack(&self) -> Value {
        json!({ "prefix": self.pack.prefix, "tokens": self.pack.tokens, "tools": call_reads::tools() })
    }

    fn read<'a>(&'a self, app: &'a App, ask: Value) -> BoxFuture<'a, Value> {
        Box::pin(async move {
            let id = ask["id"].as_str().unwrap_or_default().to_owned();
            let done = match serde_json::from_value::<ReadAsk>(ask) {
                Ok(ask) => self.talker.answer(app, ask).await,
                Err(e) => ReadDone {
                    kind: call_reads::READ_DONE.into(),
                    id,
                    ok: false,
                    text: None,
                    tokens: None,
                    error: Some(format!("that read isn't one: {e}")),
                },
            };
            serde_json::to_value(done).unwrap_or_default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worker's people are read as the pack takes them, without the
    /// transcriber's own join.
    #[test]
    fn the_workers_people_read_as_the_packs() {
        let people = people_of(vec![
            json!({ "kind": "account", "id": "acc_a", "name": "Aaron", "identity": "account:acc_a:00" }),
            json!({ "kind": "transcriber", "id": "m1", "name": "Transcript · dust", "identity": "transcriber:m1:00" }),
            json!({ "kind": "character", "id": "chr_1", "name": "Chief", "identity": "character:chr_1:00" }),
            json!({ "name": "no kind" }),
        ]);
        let kinds: Vec<&str> = people.iter().map(|p| p.kind.as_str()).collect();
        assert_eq!(kinds, ["account", "character"]);
        assert_eq!(people[0].name, "Aaron");
    }
}
