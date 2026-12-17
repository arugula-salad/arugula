//! Machine tokens (aru-141): who may reach a machine, said by the hub.
//!
//! A signed-in person asks the hub for a token naming their account, one
//! machine and one role (`POST /api/machines/{id}/token`), and presents it
//! in the first message of a channel to that machine, on the relay or a
//! direct path ([`TokenHello`]). The token is a JWT signed `EdDSA` with the
//! hub's issuer keys, the ones `/.well-known/jwks.json` publishes, and the
//! daemon checks it itself: the signature, the issuer, that it's for this
//! machine, that it's a machine token, its lifetime and that it hasn't been
//! used before.

use serde::{Deserialize, Serialize};

/// The `use` claim every machine token carries, so no other token the hub
/// signs (an ID token, say) passes for one.
pub const USE: &str = "machine";

/// How long the hub makes a machine token last, in seconds.
pub const TOKEN_SECS: u64 = 300;

/// The longest a machine token a daemon accepts may live, issue to expiry.
pub const MAX_LIFETIME_SECS: u64 = 600;

/// How far ahead of the daemon's clock a token's `iat` may be.
pub const CLOCK_SKEW_SECS: u64 = 60;

/// Where the hub publishes the keys it signs with.
pub const JWKS_PATH: &str = "/.well-known/jwks.json";

/// `POST` here for a token to reach machine `id`.
pub fn token_path(id: &str) -> String {
    format!("/api/machines/{id}/token")
}

/// `POST` here, signed as a daemon, for a token for that daemon to reach
/// machine `id` (Arugula #1002): [`TokenRole::Agents`] or
/// [`TokenRole::Drives`], answered [`MachineTokenResponse`]. A daemon older
/// than these roles refuses such a token, since it can't read its role.
pub fn machine_token_path(id: &str) -> String {
    format!("/api/machines/{id}/machine-token")
}

/// What the token lets its holder do on the machine, as the hub saw it when
/// it made the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum TokenRole {
    /// The machine's owner, or an owner of its team.
    Owner,
    /// An editor in the machine's team.
    Editor,
    /// A viewer in the machine's team.
    Viewer,
    /// Anyone else signed in: they reach only sessions shared with them.
    Guest,
    /// Another machine of a person who may call this one's agents (#399,
    /// Arugula #1002): requests under `/api/a2a/` and nothing else, as
    /// their account. Asked for by a daemon ([`machine_token_path`]), never
    /// a person.
    Agents,
    /// Another machine of a person with full use of this hosted one (M184,
    /// Arugula #1002): every request, as its owner. Only a hosted machine
    /// takes it; anywhere else it's [`TokenRole::Agents`].
    Drives,
}

impl TokenRole {
    /// A token another machine asked for, not a person.
    pub fn is_machine(self) -> bool {
        matches!(self, TokenRole::Agents | TokenRole::Drives)
    }
}

/// A machine token's claims.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineClaims {
    /// The hub's public URL.
    pub iss: String,
    /// The account's id.
    pub sub: String,
    /// The machine's id.
    pub aud: String,
    /// Always [`USE`].
    #[serde(rename = "use")]
    pub use_: String,
    pub role: TokenRole,
    /// The account's login, to show.
    pub name: String,
    pub iat: u64,
    pub exp: u64,
    /// Unique to this token: a daemon takes each one once.
    pub jti: String,
    /// The machine that asked, for a machine's token
    /// ([`TokenRole::is_machine`]): its id, to show who called.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The sign-in it was made under: its short id, as the hub lists the
    /// account's sign-ins. None for a signature's token or a machine's.
    /// [`TokensEnded`] names it when that sign-in ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sid: Option<String>,
    /// How that sign-in, or the signature, came in, to show beside `sid`
    /// in the machine's record of who reached it. None from a hub before
    /// it, and for a machine's token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<SignInKind>,
}

/// What a person signed in with, as a machine token says it
/// ([`MachineClaims::via`]): for the machine's owner to tell one of their
/// sign-ins from another in its record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum SignInKind {
    /// A web browser.
    Browser,
    /// The command line, `arugula`.
    Cli,
    /// The desktop app's window.
    App,
    /// The phone app, or its Settings.
    Phone,
    /// A kind this build doesn't know.
    #[serde(other)]
    Other,
}

impl SignInKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SignInKind::Browser => "browser",
            SignInKind::Cli => "cli",
            SignInKind::App => "app",
            SignInKind::Phone => "phone",
            SignInKind::Other => "other",
        }
    }
}

/// `"tokens.ended"`: serializes as it, and parses only from it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokensEndedTag;

impl Serialize for TokensEndedTag {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str("tokens.ended")
    }
}

impl<'de> Deserialize<'de> for TokensEndedTag {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let t = String::deserialize(d)?;
        if t == "tokens.ended" { Ok(TokensEndedTag) } else { Err(serde::de::Error::custom("not a tokens.ended")) }
    }
}

#[cfg(feature = "schema")]
crate::const_schema!(TokensEndedTag = "tokens.ended");

/// `{"t": "tokens.ended", ...}`, hub to daemon, a text frame on its relay
/// socket: what an account's machine tokens let in has ended (a sign-in
/// ended, or its role here changed). The daemon closes the channels those
/// tokens opened and lets no more in with them. A client still let in
/// opens a new channel with a new token, as the hub says it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TokensEnded {
    pub t: TokensEndedTag,
    /// The account's id (a token's `sub`).
    pub account: String,
    /// Only the tokens made under these sign-ins (their `sid`); None: all
    /// of the account's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessions: Option<Vec<String>>,
    /// Tokens issued at or before this (`iat`, the hub's clock, seconds
    /// since the epoch); later ones are the hub's word since.
    pub before: u64,
}

impl TokensEnded {
    pub fn new(account: &str, sessions: Option<Vec<String>>, before: u64) -> Self {
        TokensEnded { t: TokensEndedTag, account: account.to_owned(), sessions, before }
    }

    /// Whether a token with `claims` is one of those that ended.
    pub fn ends(&self, claims: &MachineClaims) -> bool {
        claims.sub == self.account
            && claims.iat <= self.before
            && self.sessions.as_ref().is_none_or(|s| claims.sid.as_ref().is_some_and(|sid| s.contains(sid)))
    }
}

/// The hub's answer to `POST /api/machines/{id}/token`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MachineTokenResponse {
    pub token: String,
    /// When it runs out, in seconds since the epoch.
    pub expires: u64,
    pub role: TokenRole,
}

/// The payload of a channel's first message when it opens with a machine
/// token rather than a device key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TokenHello {
    pub machine_token: String,
}

impl TokenHello {
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("serialize a token hello")
    }

    /// `Some` when the payload is a token hello and nothing else.
    pub fn decode(payload: &[u8]) -> Option<Self> {
        serde_json::from_slice(payload).ok()
    }
}

/// The `use` claim every block grant carries (#1001): never [`USE`], so a
/// block grant can't open a machine's channel and a machine token can't
/// open a block.
pub const BLOCK_USE: &str = "block";

/// `POST` here, with a [`BlockGrantRequest`], for a block grant on machine
/// `id`.
pub fn block_grant_path(id: &str) -> String {
    format!("/api/machines/{id}/block-grant")
}

/// What a page asks the hub for a block grant with: the block, and the
/// one-off key its frame will open the channel with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BlockGrantRequest {
    /// The block's pane id on the machine, in decimal.
    pub block: String,
    /// The frame's one-off X25519 key, the public half, in hex: the static
    /// key of the channel's handshake.
    pub key: String,
}

/// A block grant's claims (#1001): a machine token's, narrowed to one
/// block and bound to one key. A frame on a block's origin shows that
/// block, and nothing else on the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BlockClaims {
    /// The hub's public URL.
    pub iss: String,
    /// The account's id.
    pub sub: String,
    /// The machine's id.
    pub aud: String,
    /// Always [`BLOCK_USE`].
    #[serde(rename = "use")]
    pub use_: String,
    /// The account's role on the machine when the grant was made. A block
    /// shows whatever its port does, so the daemon lets in only a role it
    /// would let in as its owner.
    pub role: TokenRole,
    /// The account's login, to show.
    pub name: String,
    /// The block's pane id, in decimal.
    pub block: String,
    /// The one-off key (X25519, hex) the grant is for: the daemon refuses
    /// it from a handshake with any other static key.
    pub key: String,
    pub iat: u64,
    pub exp: u64,
    pub jti: String,
}

/// The hub's answer to a block grant request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BlockGrantResponse {
    pub token: String,
    /// When it runs out, in seconds since the epoch.
    pub expires: u64,
}

/// The payload of a block channel's first message when its grant is the
/// hub's rather than one a device signed (`{"grant": …}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct BlockTokenHello {
    pub block_token: String,
}

impl BlockTokenHello {
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("serialize a block token hello")
    }

    /// `Some` when the payload is a block token hello and nothing else.
    pub fn decode(payload: &[u8]) -> Option<Self> {
        serde_json::from_slice(payload).ok()
    }
}

/// One public key, as a JWKS lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Jwk {
    pub kty: String,
    pub crv: String,
    pub x: String,
    pub kid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alg: Option<String>,
    #[serde(default, rename = "use", skip_serializing_if = "Option::is_none")]
    pub use_: Option<String>,
}

/// `/.well-known/jwks.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Jwks {
    pub keys: Vec<Jwk>,
}

impl Jwks {
    pub fn find(&self, kid: &str) -> Option<&Jwk> {
        self.keys.iter().find(|k| k.kid == kid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_hello_is_nothing_else() {
        let h = TokenHello { machine_token: "a.b.c".into() };
        assert_eq!(TokenHello::decode(&h.encode()), Some(h));
        // A public preview's hello or a block's grant isn't one.
        assert_eq!(TokenHello::decode(br#"{"machine_token":"a.b.c","port":80}"#), None);
        assert_eq!(TokenHello::decode(br#"{"daemon":"d","port":80}"#), None);
        assert_eq!(TokenHello::decode(b""), None);
    }

    #[test]
    fn hellos_are_never_each_other() {
        let b = BlockTokenHello { block_token: "a.b.c".into() };
        assert_eq!(BlockTokenHello::decode(&b.encode()), Some(b.clone()));
        assert_eq!(TokenHello::decode(&b.encode()), None);
        assert_eq!(BlockTokenHello::decode(&TokenHello { machine_token: "a.b.c".into() }.encode()), None);
        assert_eq!(BlockTokenHello::decode(br#"{"grant":{}}"#), None);
        assert_eq!(block_grant_path("m1"), "/api/machines/m1/block-grant");
        assert_ne!(BLOCK_USE, USE);
    }

    #[test]
    fn claims_spell_use_and_roles_as_the_hub_does() {
        let c = MachineClaims {
            iss: "https://control.arugula.io".into(),
            sub: "acct".into(),
            aud: "machine".into(),
            use_: USE.into(),
            role: TokenRole::Editor,
            name: "someone".into(),
            iat: 1,
            exp: 301,
            jti: "j".into(),
            from: None,
            sid: None,
            via: None,
        };
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["use"], "machine");
        assert_eq!(v["role"], "editor");
        assert_eq!(serde_json::from_value::<MachineClaims>(v.clone()).unwrap(), c);
        assert!(v.get("from").is_none(), "a person's token names no machine");
        assert!(v.get("sid").is_none(), "nor a sign-in, when it has none");
        assert!(v.get("via").is_none());
        for (r, spelt) in [(TokenRole::Agents, "agents"), (TokenRole::Drives, "drives")] {
            assert_eq!(serde_json::to_value(r).unwrap(), spelt);
            assert!(r.is_machine());
        }
        assert!(!TokenRole::Owner.is_machine() && !TokenRole::Guest.is_machine());
        assert_eq!(machine_token_path("m1"), "/api/machines/m1/machine-token");
    }

    #[test]
    fn a_sign_in_kind_is_spelt_and_one_unknown_still_reads() {
        for k in [SignInKind::Browser, SignInKind::Cli, SignInKind::App, SignInKind::Phone] {
            assert_eq!(serde_json::to_value(k).unwrap(), k.as_str());
            assert_eq!(serde_json::from_value::<SignInKind>(k.as_str().into()).unwrap(), k);
        }
        // A kind from a newer hub: the token still reads.
        let v = serde_json::json!({
            "iss": "i", "sub": "a", "aud": "m", "use": USE, "role": "owner", "name": "n",
            "iat": 1, "exp": 301, "jti": "j", "sid": "0123456789abcdef", "via": "watch",
        });
        let c = serde_json::from_value::<MachineClaims>(v).unwrap();
        assert_eq!((c.sid.as_deref(), c.via), (Some("0123456789abcdef"), Some(SignInKind::Other)));
    }

    #[test]
    fn tokens_ended_names_the_tokens_it_ends() {
        let token = |sub: &str, sid: Option<&str>, iat| MachineClaims {
            iss: "i".into(),
            sub: sub.into(),
            aud: "m".into(),
            use_: USE.into(),
            role: TokenRole::Owner,
            name: "n".into(),
            iat,
            exp: iat + TOKEN_SECS,
            jti: "j".into(),
            from: None,
            sid: sid.map(Into::into),
            via: None,
        };
        let all = TokensEnded::new("a", None, 100);
        assert!(all.ends(&token("a", Some("s1"), 100)) && all.ends(&token("a", None, 5)));
        assert!(!all.ends(&token("a", Some("s1"), 101)), "made after: the hub's word since");
        assert!(!all.ends(&token("b", Some("s1"), 5)), "another account's");
        let one = TokensEnded::new("a", Some(vec!["s1".into()]), 100);
        assert!(one.ends(&token("a", Some("s1"), 50)));
        assert!(!one.ends(&token("a", Some("s2"), 50)), "another sign-in's");
        assert!(!one.ends(&token("a", None, 50)), "a signature's: no sign-in to end");
        let v = serde_json::to_value(&one).unwrap();
        assert_eq!(v, serde_json::json!({ "t": "tokens.ended", "account": "a", "sessions": ["s1"], "before": 100 }));
        assert_eq!(serde_json::from_value::<TokensEnded>(v).unwrap(), one);
        assert!(serde_json::to_value(&all).unwrap().get("sessions").is_none());
        // Other frames on the relay socket aren't one.
        assert!(serde_json::from_str::<TokensEnded>("trust").is_err());
        assert!(
            serde_json::from_value::<TokensEnded>(serde_json::json!({ "t": "ops", "account": "a", "before": 1 }))
                .is_err()
        );
    }
}
