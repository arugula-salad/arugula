//! What each block type is, said once (Arugula #1794): [`KINDS`], one
//! [`KindSpec`] per [`BlockType`], which the daemon, the mux, telemetry and
//! the web client (`KINDS` in `web/src/shared/proto.gen.ts`, written by
//! `just proto-ts`) read instead of each keeping its own `match`. Only the
//! facts about a kind live here; what a block does stays in its `Block`
//! and its web view. Adding a type adds its row, or a test fails
//! (docs/block-types.md).

use crate::{BlockType, WorkKind};

/// The facts about one block type. Later fields (its methods and who may
/// call them, #1796; where a place pane puts it and how the phone draws
/// it) are added here as rows grow them; each has a default a row can
/// leave out with `..KindSpec::DEFAULT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindSpec {
    /// The type, its wire name: `board`.
    pub kind: BlockType,
    /// What its header and lists call it, in a word: `changes` for a diff.
    pub word: &'static str,
    /// Its glyph's name in the web client's `PANE_GLYPH`: a type with no
    /// glyph of its own names one it shares.
    pub glyph: &'static str,
    /// How the fleet and the swarm group it when the pane says nothing
    /// more (a terminal's `kind` does).
    pub work: WorkKind,
    /// No process behind it (a page, a Doc, a PR): Machines' Reset may
    /// close one an agent opened (#1589).
    pub view: bool,
    /// Closed with the agent block that opened it: what it shows is that
    /// agent's work (a PR, changes, a Doc, a file).
    pub closes_with_agent: bool,
    /// Its state goes to a page only while the page shows it (#739): it's
    /// heavy, and nothing off screen reads it.
    pub only_shown: bool,
    /// The Labs flag it needs (`flags::FLAGS`): without it the daemon
    /// refuses to make one and the web client shows a note instead.
    pub flag: Option<&'static str>,
    /// Telemetry's word for it (`BlockKind` in control-wire's telemetry,
    /// kebab-case); the daemon tells a conversation and an issue apart by
    /// their config.
    pub telemetry: &'static str,
}

impl KindSpec {
    /// What a row leaves out: a shell's glyph and work, none of the flags.
    pub const DEFAULT: KindSpec = KindSpec {
        kind: BlockType::Unknown,
        word: "block",
        glyph: "terminal",
        work: WorkKind::Shell,
        view: false,
        closes_with_agent: false,
        only_shown: false,
        flag: None,
        telemetry: "other",
    };
}

/// Every block type's facts, in [`BlockType`]'s order. `Unknown`, a newer
/// daemon's type, has no row: [`BlockType::spec`] answers
/// [`KindSpec::DEFAULT`] for it.
pub static KINDS: &[KindSpec] = &[
    KindSpec { kind: BlockType::Terminal, word: "shell", telemetry: "terminal", ..KindSpec::DEFAULT },
    KindSpec {
        kind: BlockType::Browser,
        word: "web",
        glyph: "browser",
        work: WorkKind::Server,
        view: true,
        telemetry: "browser",
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Agent,
        word: "agent",
        glyph: "agent",
        work: WorkKind::Agent,
        only_shown: true,
        telemetry: "agent",
        ..KindSpec::DEFAULT
    },
    KindSpec { kind: BlockType::Editor, word: "editor", glyph: "editor", telemetry: "editor", ..KindSpec::DEFAULT },
    KindSpec {
        kind: BlockType::Diff,
        word: "changes",
        glyph: "diff",
        view: true,
        closes_with_agent: true,
        telemetry: "review",
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::File,
        word: "file",
        glyph: "file",
        view: true,
        closes_with_agent: true,
        telemetry: "files",
        ..KindSpec::DEFAULT
    },
    KindSpec { kind: BlockType::Remote, word: "remote", glyph: "remote", ..KindSpec::DEFAULT },
    KindSpec {
        kind: BlockType::Workspace,
        word: "workspace",
        glyph: "workspace",
        view: true,
        flag: Some(crate::flags::CHANT_WORKSPACES),
        telemetry: "workspace",
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::App,
        word: "app",
        glyph: "app",
        work: WorkKind::App,
        flag: Some(crate::flags::STUDIO),
        telemetry: "studio",
        ..KindSpec::DEFAULT
    },
    // A PR's glyph; the header draws an issue's or a project issue's from
    // its state.
    KindSpec {
        kind: BlockType::Forge,
        word: "forge",
        glyph: "pr",
        work: WorkKind::Pr,
        view: true,
        closes_with_agent: true,
        telemetry: "pr",
        ..KindSpec::DEFAULT
    },
    KindSpec { kind: BlockType::Invite, word: "invite", glyph: "invite", ..KindSpec::DEFAULT },
    KindSpec {
        kind: BlockType::Agents,
        word: "agents",
        glyph: "agents",
        view: true,
        flag: Some(crate::flags::AGENT_DELEGATION),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Doc,
        word: "doc",
        glyph: "doc",
        view: true,
        closes_with_agent: true,
        only_shown: true,
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Chat,
        word: "chat",
        glyph: "chat",
        only_shown: true,
        telemetry: "chat",
        ..KindSpec::DEFAULT
    },
    KindSpec { kind: BlockType::TeamChat, word: "chat", glyph: "team_chat", view: true, ..KindSpec::DEFAULT },
    KindSpec {
        kind: BlockType::Board,
        word: "board",
        glyph: "board",
        view: true,
        only_shown: true,
        ..KindSpec::DEFAULT
    },
];

impl BlockType {
    /// Its row in [`KINDS`]; [`KindSpec::DEFAULT`] for `Unknown`.
    pub fn spec(self) -> &'static KindSpec {
        KINDS.iter().find(|k| k.kind == self).unwrap_or(&KindSpec::DEFAULT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every type there is: the match fails to compile when a type is
    /// added, and the list is checked against it.
    fn every() -> Vec<BlockType> {
        use BlockType::*;
        let all = [
            Terminal, Browser, Agent, Editor, Diff, File, Remote, Workspace, App, Forge, Invite, Agents, Doc, Chat,
            TeamChat, Board, Unknown,
        ];
        for (i, t) in all.iter().enumerate() {
            let at = match t {
                Terminal => 0,
                Browser => 1,
                Agent => 2,
                Editor => 3,
                Diff => 4,
                File => 5,
                Remote => 6,
                Workspace => 7,
                App => 8,
                Forge => 9,
                Invite => 10,
                Agents => 11,
                Doc => 12,
                Chat => 13,
                TeamChat => 14,
                Board => 15,
                Unknown => 16,
            };
            assert_eq!(at, i, "{t:?} is out of place in every()");
        }
        all.to_vec()
    }

    #[test]
    fn every_block_type_has_exactly_one_row() {
        for t in every() {
            let rows = KINDS.iter().filter(|k| k.kind == t).count();
            let want = usize::from(t != BlockType::Unknown);
            assert_eq!(rows, want, "{t:?} has {rows} rows in KINDS: add one (docs/block-types.md)");
        }
        assert_eq!(KINDS.len(), every().len() - 1);
        // In BlockType's order, so the table reads like the enum.
        let order: Vec<BlockType> = KINDS.iter().map(|k| k.kind).collect();
        assert_eq!(order, every()[..KINDS.len()]);
    }

    #[test]
    fn every_row_is_filled_in() {
        for k in KINDS {
            assert!(!k.word.is_empty() && !k.glyph.is_empty(), "{:?} needs a word and a glyph", k.kind);
            if let Some(f) = k.flag {
                assert!(crate::flags::FLAGS.iter().any(|x| x.name == f), "{:?}'s flag {f} isn't in FLAGS", k.kind);
            }
        }
        assert_eq!(BlockType::Unknown.spec(), &KindSpec::DEFAULT);
        assert_eq!(BlockType::Board.spec().glyph, "board");
    }
}
