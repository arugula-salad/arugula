//! Typed blocks' wire (Arugula #1798): each typed block type's config (what
//! `layout.json` keeps), state (what its renderer draws) and calls (its
//! methods, one variant each), said once here, so the daemon's block and
//! the web client's view (`BlockWire` in `web/src/shared/proto.gen.ts`,
//! written by `just proto-ts`) can't drift apart. The daemon side is
//! `TypedBlock` in the mux (`crates/mux/src/block.rs`).
//!
//! A config carries a `version`, left out while it is 0: a type that
//! changes its config's shape bumps [`KindWire::VERSION`] and reads the
//! older shape too. A saved block of a newer version comes back as a
//! [`Broken`] block rather than being read wrong.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::BlockType;

/// One typed block type's wire.
pub trait KindWire: 'static {
    /// The type, so its facts ([`crate::block_kind::KINDS`]) are one lookup away.
    const KIND: BlockType;
    /// The newest config version this build writes and reads.
    const VERSION: u32 = 0;
    /// What `layout.json` keeps to make it again.
    type Config: Serialize + DeserializeOwned + Send + 'static;
    /// What its renderer draws and `describe` returns.
    type State: Serialize + Send + 'static;
    /// Its methods: `#[serde(tag = "method")]`, one variant each. `state` is
    /// every type's and isn't listed.
    type Call: DeserializeOwned + Send + 'static;
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// A typed block whose saved config this build can't read (malformed, a
/// failed check, or a newer version): its state, in place of the type's
/// own. The block keeps the config as it was saved, so a build that can
/// read it brings it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Broken {
    /// Why, in a sentence.
    pub broken: String,
}

/// The board block (`board_block.rs` in the daemon).
pub struct Board;

impl KindWire for Board {
    const KIND: BlockType = BlockType::Board;
    type Config = BoardConfig;
    type State = BoardState;
    type Call = BoardCall;
}

/// A board block's config: which board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BoardConfig {
    /// Its config's version: a page never writes it.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub version: u32,
    /// The board's id, `brd_…`.
    pub board: String,
}

/// A board block's state: which board, which the page reads from Arugula
/// cloud as the person looking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BoardState {
    pub board: String,
}

/// A board block has no methods but `state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum BoardCall {}

/// The file block (`arugulad-review`'s `file.rs`).
pub struct File;

impl KindWire for File {
    const KIND: BlockType = BlockType::File;
    type Config = FileConfig;
    type State = FileState;
    type Call = FileCall;
}

/// A file block's config: the file, and its marked line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FileConfig {
    /// Its config's version: a page never writes it.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub version: u32,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub line: Option<u32>,
    /// F3's file in a Managoat sandbox, removed: only read, to refuse it.
    #[serde(default, rename = "fountain", skip_serializing)]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub managoat_sandbox: Option<Value>,
}

/// A file block's state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FileState {
    /// As given; `real` once read (symlinks resolved, `~` expanded).
    pub path: String,
    pub real: Option<String>,
    pub name: String,
    /// The marked line (from 1), if any.
    pub line: Option<u32>,
    /// Bumped when someone moves the mark (`goto`, `open`), so clients
    /// scroll to it; following edits doesn't.
    pub jump: u64,
    pub size: u64,
    pub mtime_ms: u64,
    pub text: String,
    /// Bumped when the text changes.
    pub rev: u64,
    /// More than [`crate::fs::READ_MAX`]: only the start is shown.
    pub truncated: bool,
    pub binary: bool,
    pub loading: bool,
    pub error: Option<String>,
    /// Following the file now (someone draws it).
    pub watching: bool,
    pub updated_ms: u64,
}

/// A file block's methods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum FileCall {
    /// Mark this line (none: no mark) and scroll to it.
    Goto {
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(optional))]
        line: Option<u32>,
    },
    /// Show another file on the same host: the owner only.
    Open {
        path: String,
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(optional))]
        line: Option<u32>,
    },
    /// Read it again now.
    Refresh {},
}

/// The embed block (`embed_block.rs` in the daemon, #1801).
pub struct Embed;

impl KindWire for Embed {
    const KIND: BlockType = BlockType::Embed;
    type Config = EmbedConfig;
    type State = EmbedState;
    type Call = EmbedCall;
}

/// An embed block's config: the document's own URL, which a provider in
/// [`crate::embed::PROVIDERS`] claims.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EmbedConfig {
    /// Its config's version: a page never writes it.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub version: u32,
    pub url: String,
}

/// An embed block's state: what its frame loads, and whose it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EmbedState {
    /// The document's own page: where Open goes.
    pub url: String,
    /// What the frame loads: the provider's embed form of `url`.
    pub src: String,
    pub provider: crate::embed::EmbedProvider,
    /// What people call the provider: "Google Docs".
    pub provider_name: String,
    /// The host the frame is on, which the block's chrome names.
    pub domain: String,
}

/// An embed block has no methods but `state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum EmbedCall {}

/// Every typed block type, for `just proto-ts`'s `BlockWire` and the
/// tests: `$m!(Wire)` for each.
#[macro_export]
macro_rules! every_typed_block {
    ($m:ident) => {
        $m!($crate::block_wire::Board);
        $m!($crate::block_wire::File);
        $m!($crate::block_wire::Embed);
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn saved_configs_read_and_write_as_before() {
        let b: BoardConfig = serde_json::from_value(json!({ "board": "brd_ab" })).unwrap();
        assert_eq!(b.version, 0);
        assert_eq!(serde_json::to_value(&b).unwrap(), json!({ "board": "brd_ab" }));
        let f: FileConfig = serde_json::from_value(json!({ "path": "/a", "line": null })).unwrap();
        assert_eq!(serde_json::to_value(&f).unwrap(), json!({ "path": "/a", "line": null }));
        let f: FileConfig = serde_json::from_value(json!({ "path": "/a", "line": 3, "fountain": {} })).unwrap();
        assert!(f.managoat_sandbox.is_some());
        assert_eq!(serde_json::to_value(&f).unwrap(), json!({ "path": "/a", "line": 3 }));
    }

    #[test]
    fn calls_are_tagged_by_method() {
        let c: FileCall = serde_json::from_value(json!({ "method": "goto", "line": 4 })).unwrap();
        assert_eq!(c, FileCall::Goto { line: Some(4) });
        let c: FileCall = serde_json::from_value(json!({ "method": "goto" })).unwrap();
        assert_eq!(c, FileCall::Goto { line: None });
        let c: FileCall = serde_json::from_value(json!({ "method": "refresh", "extra": 1 })).unwrap();
        assert_eq!(c, FileCall::Refresh {});
        assert!(serde_json::from_value::<FileCall>(json!({ "method": "open" })).is_err());
        assert!(serde_json::from_value::<BoardCall>(json!({ "method": "state" })).is_err());
    }
}
