//! What each block type is, said once (Arugula #1794): [`KINDS`], one
//! [`KindSpec`] per [`BlockType`], which the daemon, the mux, telemetry and
//! the web client (`KINDS` in `web/src/shared/proto.gen.ts`, written by
//! `just proto-ts`) read instead of each keeping its own `match`. Only the
//! facts about a kind live here; what a block does stays in its `Block`
//! and its web view. Adding a type adds its row, or a test fails
//! (docs/block-types.md).
//!
//! Who may call a block's methods is said here too (#1796): each row's
//! [`KindSpec::methods`], and [`KindSpec::answers`] for the cards any block
//! can hold. The daemon's `call` reads them.

use crate::{BlockType, WorkKind};

/// The facts about one block type. Later fields (how the phone draws it)
/// are added here as rows grow them; each has a default a row can leave
/// out with `..KindSpec::DEFAULT`.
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
    /// The place pane kind that shows one on a board or the Overview
    /// (`PaneKind` in control-wire's layout, by its wire name; #1799):
    /// `block` draws it by its `%N` with its own view, as on its machine;
    /// another kind shows what it stands for (a browser's port as a
    /// `preview`). None: a place doesn't show it.
    pub place: Option<&'static str>,
    /// Its own methods (`arugula call %N METHOD`) and who may call each.
    /// A method that isn't here is logged as one that would be refused
    /// (#1796), and will be refused. The card verbs aren't listed: see
    /// [`answers`](Self::answers).
    pub methods: &'static [Method],
    /// Who answers a card on it ([`CARDS`]): any block can hold one, so
    /// every kind takes them.
    pub answers: May,
}

/// One method of a block type, and who may call it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Method {
    /// `merge`, as `arugula call %N merge` names it.
    pub name: &'static str,
    pub may: May,
    /// Whoever calls it is named: in the block's log, its card, the pane's
    /// history and the audit log.
    pub records_by: bool,
}

/// Who may call a method. Anyone else is refused. A guest's role on the
/// session (viewer or editor) is checked by `authz` before `call`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum May {
    /// Anyone who may see the pane: a viewer too.
    Read,
    /// The owner, and an editor of its session.
    Write,
    /// The owner, and an editor the owner trusts to drive its panes
    /// (typing, prompting an agent, answering for it: #959).
    Drive,
    /// The owner, from any client: an agent on their CLI, and a team's
    /// other owner (who is the owner to this machine) too.
    Owner,
    /// The owner, but not an agent on their CLI (which says so); a team's
    /// other owner may.
    OwnerNotAgent,
    /// This machine's own account: not a team's other owner. An agent on
    /// its CLI may.
    Account,
    /// This machine's own account, and not an agent on its CLI.
    AccountNotAgent,
}

/// The verbs that answer a card (a question, an approval, a gate): any
/// block can hold one, so each kind says who answers them with
/// [`KindSpec::answers`] rather than listing them.
pub const CARDS: [&str; 5] = ["answer", "decline", "terminal", "approve", "deny"];

/// A method, its `may`, and whether it's recorded as whoever called it.
const fn m(name: &'static str, may: May, records_by: bool) -> Method {
    Method { name, may, records_by }
}

use May::*;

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
        place: None,
        methods: &[],
        answers: Drive,
    };

    /// `name`'s row: one of [`methods`](Self::methods), or a card verb
    /// ([`CARDS`]) answered as [`answers`](Self::answers) says. None for a
    /// method the kind doesn't list.
    pub fn method(&self, name: &str) -> Option<Method> {
        if let Some(m) = self.methods.iter().find(|m| m.name == name) {
            return Some(*m);
        }
        CARDS.iter().find(|c| **c == name).map(|c| Method { name: c, may: self.answers, records_by: true })
    }
}

// Each kind's methods, as `call` allowed them before they were declared
// (#1796). The daemon's tests pin who may call each.

/// A terminal (no block): `api::call` types into it and reads its screen.
const TERMINAL: &[Method] = &[m("send", Drive, true), m("keys", Drive, false), m("capture", Write, false)];

const BROWSER: &[Method] =
    &[m("navigate", Write, false), m("reload", Write, false), m("back", Write, false), m("state", Write, false)];

/// An agent block's and a chat's (one `Block`).
const AGENT: &[Method] = &[
    m("send", Drive, true),
    m("cancel", Write, false),
    // Send now on a queued message: stops the turn for it (Arugula #2279),
    // so cancel's `may`.
    m("interrupt", Write, true),
    m("continue", Drive, false),
    // Each starts its process, as `continue` does (#1796).
    m("start", Drive, false),
    m("resume", Drive, false),
    m("fork", Drive, false),
    // Its process stopped and started again on its conversation (Arugula
    // #2289): recorded as whoever asked, in its transcript.
    m("restart", Drive, true),
    // Signs in to one of its MCP servers (Arugula #2392): the sign-in is
    // kept in the owner's Claude Code, so it's theirs to start.
    m("mcp_sign_in", Owner, true),
    // Hides its MCP servers from every block's strip on the machine, or
    // shows them again (Arugula #2414): the person's setting, never an
    // agent's (one mustn't hide its own sign-in prompts) or a guest's.
    m("mcp_hide", OwnerNotAgent, false),
    m("mcp_show", OwnerNotAgent, false),
    m("forget", Write, false),
    m("set_title", Write, false),
    m("set_work", Write, false),
    m("set_model", Write, false),
    // Which character its talker is on a call (Arugula #2140): the
    // daemon's, from control's answer, never a viewer's.
    m("set_call_character", AccountNotAgent, false),
    // Which recipe a character's block was given last (Arugula #2167):
    // the daemon's, never a viewer's.
    m("set_recipe_mark", AccountNotAgent, false),
    m("state", Write, false),
    m("spend", Write, false),
    m("turn_result", Write, false),
    // A kept picture its transcript names (#85): a viewer's page shows it.
    m("image", Read, false),
];

const EDITOR: &[Method] = &[
    m("report", Write, false),
    m("continue", Drive, false),
    m("start", Write, false),
    m("state", Write, false),
    m("theme", Write, false),
];

const DIFF: &[Method] =
    &[m("refresh", Write, false), m("file", Write, false), m("base", Write, false), m("state", Write, false)];

const FILE: &[Method] = &[
    m("goto", Write, false),
    // Pointing it at another file reads anything of the owner's.
    m("open", Owner, true),
    m("refresh", Write, false),
    m("state", Write, false),
];

const WORKSPACE: &[Method] = &[
    m("refresh", Write, false),
    m("expire", Write, true),
    m("env", Write, false),
    // Who chant records a gate as approved by (#302).
    m("principals", Owner, false),
    m("member", Write, false),
    m("why", Write, false),
    m("hud", Owner, false),
    // Starts behold on the owner's host (#620).
    m("graph", Owner, false),
    m("state", Write, false),
];

const APP: &[Method] = &[
    m("send", Drive, true),
    // A way into the box, signed in as the owner.
    m("enter", Owner, false),
    m("reload", Write, false),
    m("state", Write, false),
];

const FORGE: &[Method] = &[
    m("refresh", Write, false),
    m("login", Owner, false),
    m("comment", Write, true),
    m("review", Write, true),
    // A comment on a line of the diff, held until the next review (#1800).
    m("line_comment", Write, true),
    m("unpend", Write, true),
    m("pending", Write, false),
    // The PR's changed files, from the forge.
    m("files", Write, false),
    // The PR's review threads, and a person's reply in one (Arugula #1789).
    m("threads", Write, false),
    m("reply", Write, true),
    // A file marked viewed, at its blob (Arugula #1789).
    m("viewed", Write, false),
    m("merge", Write, true),
    m("rerun_checks", Write, true),
    // A webhook on the repository.
    m("live", Owner, false),
    m("hold", Write, false),
    m("release", Write, false),
    // An agent on the issue, in the owner's clone, as them.
    m("agent", Owner, false),
    m("revise", Write, true),
    m("redraft", Write, false),
    m("drop", Write, true),
    m("diff", Owner, false),
    m("checkout", Owner, false),
    m("drafts", Write, false),
    m("state", Write, false),
    // A project's own issue, as this machine read it for its owner (M203).
    m("native_issue", Account, false),
];

/// An agent's invite (#234): this machine's own account's, and not an
/// agent's on its CLI (#1796: not a team's other owner's).
const INVITE: &[Method] =
    &[m("draft", AccountNotAgent, false), m("drafts", AccountNotAgent, false), m("state", AccountNotAgent, false)];

const AGENTS: &[Method] = &[
    m("refresh", Write, false),
    m("recipes", Owner, false),
    m("offer", Owner, false),
    m("unoffer", Owner, false),
    // A recipe on the owner's host, with their secrets.
    m("run_here", Owner, false),
    // An agent on another of this account's machines, as this daemon.
    m("run_there", Account, false),
    // Taking a grant back (M79).
    m("revoke", Account, false),
];

/// A Doc is written by the agent that builds it and the owner's CLI
/// (#963); its link is the machine's own account's, and not an agent's
/// (#1066).
const DOC: &[Method] = &[
    m("doc_share_ask", Owner, false),
    m("doc_outline", Owner, false),
    m("doc_fill", Owner, false),
    m("doc_add_section", Owner, false),
    m("doc_rename", Owner, false),
    m("doc_asset_put", Owner, false),
    // Its pictures, which a viewer's page shows (#965).
    m("doc_asset", Read, false),
    m("doc_share", AccountNotAgent, false),
    m("doc_share_update", AccountNotAgent, false),
    m("doc_shares", AccountNotAgent, false),
    m("doc_unshare", AccountNotAgent, false),
    m("state", Write, false),
];

const TEAM_CHAT: &[Method] = &[m("route", Write, false), m("state", Write, false)];

const BOARD: &[Method] = &[m("state", Write, false)];

/// A frame on a provider's page. `state` is `Write`, as on every kind:
/// `authz` lets a viewer reach a method by its name alone, and a viewer's
/// page gets the state pushed anyway.
const EMBED: &[Method] = &[m("state", Write, false)];

/// Every block type's facts, in [`BlockType`]'s order. `Unknown`, a newer
/// daemon's type, has no row: [`BlockType::spec`] answers
/// [`KindSpec::DEFAULT`] for it.
pub static KINDS: &[KindSpec] = &[
    KindSpec {
        kind: BlockType::Terminal,
        word: "shell",
        telemetry: "terminal",
        methods: TERMINAL,
        place: Some("terminal"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Browser,
        word: "web",
        glyph: "browser",
        work: WorkKind::Server,
        view: true,
        telemetry: "browser",
        methods: BROWSER,
        answers: Write,
        place: Some("preview"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Agent,
        word: "agent",
        glyph: "agent",
        work: WorkKind::Agent,
        only_shown: true,
        telemetry: "agent",
        methods: AGENT,
        place: Some("prompt"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Editor,
        word: "editor",
        glyph: "editor",
        telemetry: "editor",
        methods: EDITOR,
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Diff,
        word: "changes",
        glyph: "diff",
        view: true,
        closes_with_agent: true,
        telemetry: "review",
        methods: DIFF,
        place: Some("block"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::File,
        word: "file",
        glyph: "file",
        view: true,
        closes_with_agent: true,
        telemetry: "files",
        methods: FILE,
        place: Some("block"),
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
        methods: WORKSPACE,
        answers: Write,
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::App,
        word: "app",
        glyph: "app",
        work: WorkKind::App,
        flag: Some(crate::flags::STUDIO),
        telemetry: "studio",
        methods: APP,
        answers: Write,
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
        methods: FORGE,
        answers: Write,
        place: Some("block"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Invite,
        word: "invite",
        glyph: "invite",
        methods: INVITE,
        answers: AccountNotAgent,
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Agents,
        word: "agents",
        glyph: "agents",
        view: true,
        flag: Some(crate::flags::AGENT_DELEGATION),
        methods: AGENTS,
        // A task's consent card (M79).
        answers: Account,
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Doc,
        word: "doc",
        glyph: "doc",
        view: true,
        closes_with_agent: true,
        only_shown: true,
        methods: DOC,
        // Its share card (#1067): an agent's answer would publish.
        answers: AccountNotAgent,
        place: Some("doc"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Chat,
        word: "chat",
        glyph: "chat",
        only_shown: true,
        telemetry: "chat",
        methods: AGENT,
        place: Some("prompt"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::TeamChat,
        word: "chat",
        glyph: "team_chat",
        view: true,
        methods: TEAM_CHAT,
        place: Some("room"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Board,
        word: "board",
        glyph: "board",
        view: true,
        only_shown: true,
        methods: BOARD,
        place: Some("block"),
        ..KindSpec::DEFAULT
    },
    KindSpec {
        kind: BlockType::Embed,
        word: "embed",
        glyph: "embed",
        view: true,
        place: Some("block"),
        methods: EMBED,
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
            TeamChat, Board, Embed, Unknown,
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
                Embed => 16,
                Unknown => 17,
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

    /// A place draws a typed kind's own view (#1799): board and file are
    /// placed as `block`; a kind a place can't draw isn't placed.
    #[test]
    fn a_place_shows_the_drawn_kinds_as_blocks() {
        let blocks: Vec<BlockType> = KINDS.iter().filter(|k| k.place == Some("block")).map(|k| k.kind).collect();
        assert_eq!(blocks, [BlockType::Diff, BlockType::File, BlockType::Forge, BlockType::Board, BlockType::Embed]);
        assert_eq!(BlockType::Agent.spec().place, Some("prompt"));
        assert_eq!(BlockType::Invite.spec().place, None, "the owner's alone");
        assert_eq!(BlockType::Unknown.spec().place, None);
    }

    /// A `Call` enum's variants, as serde names them: from the words it
    /// refuses a method none of them is with.
    fn variants<C: serde::de::DeserializeOwned>() -> Vec<String> {
        let Err(e) = serde_json::from_value::<C>(serde_json::json!({ "method": "\u{1}" })) else {
            panic!("a call no method is named was taken");
        };
        let e = e.to_string();
        if e.contains("there are no variants") {
            return Vec::new();
        }
        let list = e.split("expected ").nth(1).unwrap_or_else(|| panic!("serde said {e}"));
        let list = list.split(" at line").next().unwrap_or(list);
        list.split('`').skip(1).step_by(2).map(str::to_owned).collect()
    }

    /// A typed block's methods (#1798) are its `KINDS` row's (#1796): each
    /// `Call` variant is declared, with who may call it, and each declared
    /// method but `state` (every typed kind's) is a variant.
    #[test]
    fn typed_calls_are_its_declared_methods() {
        use crate::block_wire::KindWire;
        let mut seen = 0;
        macro_rules! check {
            ($w:ty) => {{
                let kind = <$w as KindWire>::KIND;
                let mut calls = variants::<<$w as KindWire>::Call>();
                calls.sort();
                let mut declared: Vec<String> =
                    kind.spec().methods.iter().map(|m| m.name.to_owned()).filter(|m| m != "state").collect();
                declared.sort();
                assert_eq!(calls, declared, "{kind:?}'s Call variants and its declared methods");
                seen += 1;
            }};
        }
        crate::every_typed_block!(check);
        assert!(seen >= 3, "board, file and embed are typed");
        assert_eq!(variants::<crate::block_wire::FileCall>(), ["goto", "open", "refresh"]);
    }

    #[test]
    fn each_method_is_listed_once_and_cards_come_from_answers() {
        for k in KINDS {
            for (i, x) in k.methods.iter().enumerate() {
                assert!(!x.name.is_empty(), "{:?} lists a method with no name", k.kind);
                assert!(!k.methods[..i].iter().any(|y| y.name == x.name), "{:?} lists {} twice", k.kind, x.name);
                assert!(!CARDS.contains(&x.name), "{:?} lists the card verb {}: `answers` says who", k.kind, x.name);
            }
        }
        let forge = BlockType::Forge.spec();
        assert_eq!(forge.method("merge"), Some(Method { name: "merge", may: May::Write, records_by: true }));
        assert_eq!(forge.method("approve"), Some(Method { name: "approve", may: May::Write, records_by: true }));
        assert_eq!(BlockType::Agent.spec().method("approve").map(|m| m.may), Some(May::Drive));
        assert_eq!(
            forge.method("line_comment"),
            Some(Method { name: "line_comment", may: May::Write, records_by: true })
        );
        assert_eq!(forge.method("octopus"), None);
        assert_eq!(BlockType::Unknown.spec().method("state"), None);
        // Only the owner answers an invite's or a Doc's card.
        let owners: Vec<BlockType> = every().into_iter().filter(|t| t.owner_answers()).collect();
        assert_eq!(owners, [BlockType::Invite, BlockType::Doc]);
    }
}
