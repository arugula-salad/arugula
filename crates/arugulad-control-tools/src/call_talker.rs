//! A character's talker on a call (Arugula #2002), as the base's calls
//! need it ([`arugulad_base::calls::Talkers`]): its pack ([`call_pack`],
//! #2004), its reads ([`call_reads`], #2005) and its hand-offs to the
//! character's session ([`call_acts`], #2006), each made as the talker with
//! the call's read-only credential. The base runs the worker and
//! hands it what these answer; it never holds a control credential.

use std::sync::Arc;

use arugula_control_wire::chat::agent_messages;
use arugulad_base::{
    acting::{Acting, as_character},
    calls::{TalkerSession, Talkers},
    characters::Character,
};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use crate::{
    call_acts::{self, ActAsk, ActDone, Acts},
    call_guided::{self, Guided, MoveAsk},
    call_pack::{self, CallPerson, PackAsk, TalkerPack, talker_session},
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
            let (machine, id) =
                app.control.enrolled().map(|e| (e.saved.cert.name.clone(), e.keys.id())).unwrap_or_default();
            let talker = Talker::new(ask, arugula_e2e::now_ms());
            let acts = Acts::new(&machine, &id);
            Ok(Arc::new(Session { talker, acts, guided: Guided::default() }) as Arc<dyn TalkerSession>)
        })
    }

    fn check<'a>(
        &'a self,
        app: &'a App,
        c: &'a Character,
        owner: &'a str,
        room: &'a str,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { call_pack::check(app, &PackAsk::of(c, owner, room, vec![])?).await })
    }

    fn failed<'a>(
        &'a self,
        app: &'a App,
        c: &'a Character,
        owner: &'a str,
        room: &'a str,
        why: &'a str,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let ask = PackAsk::of(c, owner, room, vec![])?;
            post_as_talker(app, &ask, failed_post(&ask, why)).await
        })
    }

    fn post<'a>(
        &'a self,
        app: &'a App,
        c: &'a Character,
        owner: &'a str,
        room: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let ask = PackAsk::of(c, owner, room, vec![])?;
            let body = json!({ "text": text, "session": talker_session(ask.template) });
            post_as_talker(app, &ask, body).await
        })
    }
}

/// Post `body` in the call's thread as the talker.
async fn post_as_talker(app: &App, ask: &PackAsk, body: Value) -> Result<(), String> {
    let path = agent_messages(&ask.room);
    let post = app.control.cloud_now(reqwest::Method::POST, &path, Some(&body));
    as_character(Some(ask.acting()), post).await.map(drop).map_err(|e| e.to_string())
}

/// The post in the call's thread when its talker couldn't join after
/// `calls.talk` answered (Arugula #2088), as the talker.
fn failed_post(ask: &PackAsk, why: &str) -> Value {
    let title = &ask.template.title;
    json!({
        "text": format!("{title} couldn't join the call: {why}"),
        "session": talker_session(ask.template),
    })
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

/// One talker: its reads, its hand-offs and its guided session (#2242).
/// Its pack is read once it's begun ([`TalkerSession::pack`], #2284).
struct Session {
    talker: Talker,
    acts: Acts,
    guided: Guided,
}

/// The worker's pack (`talker.pack`, #2284): what it answers from, what it
/// may call, and the call's names.
fn pack_of(pack: &TalkerPack, lead: bool) -> Value {
    json!({ "prefix": pack.prefix, "tokens": pack.tokens, "tools": tools(lead), "vocab": pack.vocab })
}

/// What the talker may call: its reads (a board's lead's, when `lead`),
/// then [`call_acts::ACT`].
pub fn tools(lead: bool) -> Value {
    let mut all = call_reads::tools(lead);
    if let Value::Array(a) = &mut all {
        a.push(call_acts::tool());
    }
    all
}

impl TalkerSession for Session {
    fn acting(&self) -> Acting {
        self.talker.ask.acting()
    }

    fn pack<'a>(&'a self, app: &'a App) -> BoxFuture<'a, Result<Value, String>> {
        Box::pin(async move {
            let pack = call_pack::build(app, &self.talker.ask).await?;
            Ok(pack_of(&pack, self.talker.ask.is_lead()))
        })
    }

    fn read<'a>(&'a self, app: &'a App, ask: Value) -> BoxFuture<'a, Value> {
        Box::pin(async move {
            let id = ask["id"].as_str().unwrap_or_default().to_owned();
            let done = match serde_json::from_value::<ReadAsk>(ask) {
                Ok(ask) => self.talker.answer(app, ask).await,
                Err(e) => ReadDone::failed(&id, format!("that read isn't one: {e}")),
            };
            serde_json::to_value(done).unwrap_or_default()
        })
    }

    fn act<'a>(&'a self, app: &'a App, ask: Value) -> BoxFuture<'a, Value> {
        Box::pin(async move {
            let id = ask["id"].as_str().unwrap_or_default().to_owned();
            let done = match serde_json::from_value::<ActAsk>(ask) {
                Ok(ask) => self.acts.answer(app, &self.talker.ask, ask).await,
                Err(e) => ActDone {
                    kind: call_acts::ACT_DONE.into(),
                    id,
                    ok: false,
                    say: call_acts::SAY_FAILED.into(),
                    seq: None,
                    error: Some(format!("that hand-off isn't one: {e}")),
                },
            };
            serde_json::to_value(done).unwrap_or_default()
        })
    }

    fn reply<'a>(&'a self, app: &'a App, thread: i64, after: i64) -> BoxFuture<'a, Option<(String, i64)>> {
        Box::pin(self.acts.reply(app, &self.talker.ask, thread, after))
    }

    fn note<'a>(&'a self, app: &'a App, thread: i64, text: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.acts.note(app, &self.talker.ask, thread, text))
    }

    fn guided<'a>(&'a self, app: &'a App, ask: Value) -> BoxFuture<'a, Value> {
        Box::pin(async move {
            let id = ask["id"].as_str().unwrap_or_default().to_owned();
            match serde_json::from_value::<MoveAsk>(ask) {
                Ok(ask) => self.guided.moved(app, &self.talker.ask, ask).await,
                Err(e) => json!({ "type": call_guided::GUIDED_DONE, "id": id, "ok": false,
                                  "error": format!("that move isn't one: {e}") }),
            }
        })
    }

    fn guided_now<'a>(&'a self, app: &'a App) -> BoxFuture<'a, Option<Value>> {
        Box::pin(self.guided.watch(app, &self.talker.ask))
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

    /// The worker is offered its reads and, last, the hand-off.
    #[test]
    fn the_talker_may_read_and_hand_on() {
        let names: Vec<String> =
            tools(false).as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect();
        assert_eq!(names.len(), call_reads::TOOLS.len() + 1);
        assert_eq!(names.last().map(String::as_str), Some(call_acts::ACT));
    }

    /// A talker that couldn't join after `calls.talk` answered says so in
    /// the call's thread, as the talker (Arugula #2088).
    #[test]
    fn a_late_failure_is_posted_in_the_calls_thread() {
        let template = arugula_proto::characters::cos();
        let c = Character {
            session: "Chief of staff · chr_1".into(),
            template,
            project: "prj_p".into(),
            row: Some(("chr_1".into(), "account:a".into())),
            name: None,
            board: None,
        };
        let ask = PackAsk::of(&c, "a", "dm_home", vec![]).unwrap();
        let post = failed_post(&ask, "can't read the zone's digest: timed out");
        assert_eq!(
            post["text"],
            json!("Chief of staff couldn't join the call: can't read the zone's digest: timed out")
        );
        assert_eq!(post["session"], json!(talker_session(template)));
    }
}
