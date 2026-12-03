# Adding a block type

A block is a pane that isn't a terminal: a Doc, a pull request, a diff, a
file, a board, a browser on a port. This page walks through adding one, on
today's code, with a small example kind, and ends with a checklist of every
file a new kind touches and the tests to run.

Read [data-model.md](data-model.md) first if the block shows a new noun:
most kinds are a view of something that exists already (a PR, a file, a
board) and shouldn't add one. Read [design/language.md](design/language.md)
before drawing it.

## What a block is

Every block has:

- a **type**, `BlockType` in `crates/proto/src/lib.rs`, its wire name in
  snake_case (`"board"`, `"team_chat"`);
- a **config**: JSON that `layout.json` keeps, enough to make the block
  again after a restart;
- a **state**: JSON the daemon pushes to clients whenever it changes, which
  the web renderer draws and `GET /api/blocks/N` returns;
- a **text**: plain text for `capture`, history and search;
- **methods**, called as `arugula call %N <method> [json]`, `POST
  /api/blocks/N/call/<method>`, or by the renderer;
- **attention** (working, needs you, done) and a **summary**, through the
  same notices terminals use, so badges, Needs you and push work for free.

A new kind is a **typed block** (#1798): its config, state and methods are
Rust types in `crates/proto/src/block_wire.rs`, which `just proto-ts` gives
the web client too, so the daemon and the renderer can't drift apart. The
daemon side implements `TypedBlock` (`crates/mux/src/block.rs`) and
registers with `kinds.typed::<T>()`; the web side registers a Preact `Body`
with `registerView` (`web/src/shell/blocks/view.tsx`), which gets the state
and calls as those types. A type the page has no renderer for shows "This
client can't show … blocks yet".

Under them are two older traits, `Block` (one block) and `BlockKind` (how
to make one from its config, and check a config before it's placed), and
`registerBlock` on the web. A typed block is both for free. Implement
`Block` yourself only for what `TypedBlock` doesn't offer (an agent's
transcript patches, an editor's link), and `registerBlock` only for a
terminal-like renderer that owns its element.

The smallest real kinds to copy from are the board block
(`crates/daemon/src/board_block.rs` and `web/src/shell/blocks/board.tsx`),
the embed block (`crates/daemon/src/embed_block.rs` and
`web/src/shell/blocks/embed.tsx`, the first kind built on this guide alone,
whose view takes no `client`), and the file block
(`crates/arugulad-review/src/file.rs` and `web/src/shell/blocks/file.tsx`),
a kind registered by a feature crate with methods of its own.

## A worked example: a note block

The example is a block that shows one line of text and has one method,
`set`, that changes it. It's here to teach the steps; don't send it as a
pull request.

### 1. Declare the type

Add a variant to `BlockType` in `crates/proto/src/lib.rs`, before `Unknown`,
with a doc comment that says what it is and its config:

```rust
    /// A line of text (the guide's example). Config `{text}`.
    Note,
```

Then regenerate the web client's types, which CI checks:

```sh
just proto-ts
```

Then give it a row in `KINDS`, in `crates/proto/src/block_kind.rs`: the
facts every surface reads about a kind, said once (#1794). Rows are in
`BlockType`'s order, and fields you leave out take `KindSpec::DEFAULT`:

```rust
    KindSpec { kind: BlockType::Note, word: "note", glyph: "note", view: true, ..KindSpec::DEFAULT },
```

| Field | What reads it | Default |
|---|---|---|
| `word` | the pane header and lists (`paneType`) | `block` |
| `glyph` | the header's glyph: a key of `PANE_GLYPH` in `web/src/shared/ui/icons.tsx`, which you add | a terminal's |
| `work` | how the fleet and swarm group it (`kindOf`) | `Shell` |
| `view` | no process behind it: Machines' Reset closes one an agent opened and no person moved | `false` |
| `closes_with_agent` | closed with the agent block that opened it (`opened_by_agent` in the mux): what it shows is that agent's work, like a PR, changes or a Doc | `false` |
| `only_shown` | its state goes to a page only while the page shows it (`only_shown` in the mux): for heavy state | `false` |
| `flag` | the Labs flag it needs: the daemon's `Flagged` registration and the web's Labs chunk read it | none |
| `telemetry` | telemetry's word for it (`BlockKind`, kebab-case): `other` unless telemetry should count it on its own, which is a change to `arugula_control_wire::telemetry` and [telemetry.md](telemetry.md) | `other` |
| `methods` | who may call each of its methods, and whether it's recorded as theirs: `call` in the daemon (step 5) | none |
| `answers` | who answers a card on it (step 5) | `Drive` |

`view` and `closes_with_agent` are two sets on purpose: a page or a board is
Reset's to close, but stays when the agent that opened it closes.

Nothing fails quietly now. The test's list of every type (`every()` in
`block_kind.rs`'s tests) doesn't compile until it names the new one, at
its place. Without a row, `every_block_type_has_exactly_one_row` (proto) fails, and so does the web's
typecheck: `just proto-ts` writes `KINDS` into `proto.gen.ts` as a
`Record<BlockType, …>`, and `PANE_GLYPH` must draw every glyph a row names.
Two more checks make you list the type: `every_type_the_daemon_makes_has_a_kind`
in `crates/daemon/src/lib.rs` (both lists) and the pinned telemetry words in
`what_it_names` (`crates/daemon/src/telemetry/tests.rs`), which dashboards
key on.

### 2. Say its config, state and methods

In `crates/proto/src/block_wire.rs`, beside `Board` and `File`: the types,
and a `KindWire` that ties them to the kind. Add it to
`every_typed_block!` at the bottom, then `just proto-ts` again: it writes
the types and a `BlockWire` row (`note: { config; state; call }`) into
`proto.gen.ts`.

```rust
/// The note block (`note_block.rs` in the daemon).
pub struct Note;

impl KindWire for Note {
    const KIND: BlockType = BlockType::Note;
    type Config = NoteConfig;
    type State = NoteState;
    type Call = NoteCall;
}

/// A note block's config: its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NoteConfig {
    #[serde(default, skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub version: u32,
    pub text: String,
}

/// A note block's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NoteState {
    pub text: String,
}

/// A note block's methods, one variant each (`state` is every kind's).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum NoteCall {
    /// Change the text.
    Set { text: String },
}
```

- **`version`** stays 0 (and out of `layout.json`) until the config's shape
  changes. Then bump `KindWire::VERSION` and keep reading the older shape. A
  saved block with a newer version than the build knows comes back as a
  broken block (below) instead of being read wrong.
- **A call's variant name is its method name**: `arugula call %N set
  '{"text":"hi"}'` arrives as `NoteCall::Set`. A method that isn't a variant
  is refused with `no_method`'s words, and arguments that don't fit are
  refused with serde's words. Each variant is a method its `KINDS` row
  declares, with who may call it (step 5), and each declared method but
  `state` is a variant: `typed_calls_are_its_declared_methods` checks.

### 3. Implement the block

A new file, `crates/daemon/src/note_block.rs`, declared in
`crates/daemon/src/lib.rs` beside `board_block`. If the kind belongs to a
feature crate (`arugulad-forge`, `arugulad-review`, `arugulad-docs`, …), it
goes there instead; see step 4.

```rust
//! A line of text as a block (the guide's example). Config `{text}`.
//!
//! Methods: `state`, `set {text}`.

use std::sync::{Arc, Mutex};

use arugula_proto::block_wire::{Note, NoteCall, NoteConfig, NoteState};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use crate::block::{BlockCtx, Summary, TypedBlock};

/// The longest note kept.
const MAX: usize = 500;

fn checked(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX {
        return Err(format!("a note is at most {MAX} characters"));
    }
    Ok(())
}

pub struct NoteBlock {
    ctx: BlockCtx,
    text: Mutex<String>,
}

impl TypedBlock for NoteBlock {
    type Wire = Note;

    fn create(ctx: BlockCtx, config: NoteConfig) -> Result<Arc<Self>, String> {
        let b = Arc::new(NoteBlock { ctx, text: Mutex::new(config.text) });
        // Pages already connected hear of a new block's state only when it
        // changes: say it once.
        b.ctx.changed();
        Ok(b)
    }

    fn check(config: &NoteConfig) -> Result<(), String> {
        checked(&config.text)
    }

    fn config(&self) -> NoteConfig {
        NoteConfig { version: 0, text: self.text.lock().unwrap().clone() }
    }

    fn state(&self) -> NoteState {
        NoteState { text: self.text.lock().unwrap().clone() }
    }

    fn text(&self) -> String {
        format!("{}\n", self.text.lock().unwrap())
    }

    fn call(&self, call: NoteCall, _by: Option<&str>) -> BoxFuture<'static, Result<Value, String>> {
        let out = match call {
            NoteCall::Set { text } => checked(&text).map(|()| {
                *self.text.lock().unwrap() = text;
                // Clients redraw, and layout.json keeps the new config.
                self.ctx.changed();
                json!(self.state())
            }),
        };
        Box::pin(async move { out })
    }

    fn summary(&self) -> Summary {
        Summary { title: Some("Note".into()), ..Summary::default() }
    }
}
```

What to know about the trait:

- **`check` only says yes or no.** It gets `&Config`, so it can't
  change what's saved. A kind that takes a value in more than one form (an
  embed takes a document's link and frames its read-only form) keeps the
  config as given and works out the rest in `create` and `state`, with the
  same function `check` calls, so the two can't disagree.
- **`config` is what comes back after a restart.** Restore checks it with
  your `check`, then calls your `create` with it (`crates/mux/src/mux/mod.rs`,
  `restore`). A saved config that doesn't parse, fails `check`, or has a
  newer `version` comes back as a **broken block**: same kind, same saved
  config (so a build that can read it brings it back), its state
  `{broken: "why"}`, which the web draws as an error. So refuse in `check`
  what's malformed. An error from `create` still drops the block on restore
  (the file block refuses a removed sandbox's file that way, on purpose).
  Keep the config small and keep secrets out of it: `layout.json` is plain
  JSON in the state dir. A block that holds a secret takes it through
  `BlockCtx` (`Secrets`).
- **`state` is pushed whole on every `ctx.changed()`.** Keep it to what the
  renderer draws. A large state (a transcript, a Doc) should be sent only
  while the block is shown: set `only_shown` in its `KINDS` row.
- **`text` is what agents read** through `capture` and `read_output`. Make
  it useful on its own. If it lives elsewhere (the board reads control), see
  the board's special case in `capture` (`crates/arugulad-mcp/src/tools.rs`
  and `crates/daemon/src/api.rs`).
- **Attention:** `ctx.attention(...)` or `ctx.reason(...)` when the block
  waits on someone, and `waiting()` for what it waits on. Who may answer
  its card is its `KINDS` row's `answers` (step 5).
- **`call`'s `by`** is who called, when it isn't the owner (step 5 says
  which methods are told): the file block's `open` refuses anyone else.
- **`close`** stops whatever the block runs. Its directory is retired after.
- Blocks that watch a machine (a file, a repo) should stop while nobody
  draws them: `drawn(false)`.

### 4. Register it

In `kinds()` in `crates/daemon/src/lib.rs`:

```rust
    kinds.typed::<note_block::NoteBlock>();
```

An untyped kind registers its `BlockKind` with `kinds.add(BlockType::Note,
…)`, or `Make(create)` for one with nothing but a `create` function.

A feature crate registers its kinds in its `Feature::kinds`
(`crates/arugulad-docs/src/lib.rs`, `crates/arugulad-review/src/lib.rs`)
instead. A Labs kind wraps itself in `labs::Flagged` so it refuses, not just
hides, with its flag off (AGENTS.md, "Labs").

`every_type_the_daemon_makes_has_a_kind` now passes: it asserts every type
but `Terminal`, `Unknown` and `Remote` has a kind.

### 5. Decide who may call its methods

Each method your block answers in `call_by` gets a row in its `KINDS` row's
`methods` (#1796), with who may call it and whether it's recorded as theirs:

```rust
const NOTE: &[Method] = &[m("set", Write, true), m("state", Write, false)];

    KindSpec { kind: BlockType::Note, /* … */ methods: NOTE, ..KindSpec::DEFAULT },
```

| `May` | Who may call it |
|---|---|
| `Read` | anyone who may see the pane, a viewer too |
| `Write` | the owner, and an editor of its session |
| `Drive` | the owner, and an editor the owner trusts to drive (typing, prompting or answering for an agent, #959) |
| `Owner` | the owner from any client, an agent on their CLI and a team's other owner too |
| `OwnerNotAgent` | the owner, not an agent on their CLI |
| `Account` | this machine's own account, not a team's other owner |
| `AccountNotAgent` | this machine's own account, and not an agent on its CLI |

The design had five (`Read` to `OwnerNotAgent`). `Account` and
`AccountNotAgent` are there because today's rules tell two owners apart: a
team's other owner is the owner to this machine (for `checkout`), but not
for what only this machine's own account may do (the agents catalog's
tasks, a project's own issue, a Doc's link, an agent's invite).

`records_by: true` names whoever called it: the block gets their name
through `call_by` (the owner's is left out, except for a gate or a forge),
and a card it closes says who in the pane's history and the audit log.

`call` in `crates/daemon/src/api.rs` reads the row (through
`crates/daemon/src/block_calls.rs`). Don't add a method name to it. Pick the
narrowest `May` that works: a method that publishes, spends, reaches the
owner's files or machines, or signs in as them is `Owner` or narrower.

- **Cards** (`answer`, `decline`, `terminal`, `approve`, `deny`) aren't
  listed: any block can hold one. `answers` in the row says who answers
  them (`Drive` by default; a Doc's and an invite's are owner-only, which
  is what `BlockType::owner_answers` reads).
- **A guest's role** is also checked by `authz.rs`, by the method's name,
  before `call`: a guest needs to be an editor for anything but its
  `Read` rows (`doc_asset`, `image`), and its `Owner` rows refuse every
  guest. A `Read` method needs a viewer's row there too:
  `authz_agrees_with_the_table` fails until it has one.
- **An unlisted method is logged now and will be refused.** For now it
  goes by the rules `call` had before (`block_calls::today`). When a block
  answers a method its kind doesn't list, the daemon logs a warning and
  counts it in telemetry (`would_refuse`). Once those logs show nothing a
  person needs, unlisted methods are refused. So list every method.

- **`state` is `Write` on every kind**, even one a viewer may see: `authz`
  checks a guest's role by the method's name alone, before it knows the
  kind, so a `Read` `state` on one kind would be one on all of them
  (`authz_agrees_with_the_table` fails). A viewer's page gets the state
  pushed anyway, and `GET /api/blocks/N` gives it.
- **A new kind's rows start as `today` says.** `each_declared_method_is_as_today`
  checks every row against `block_calls::today`, the rules from before methods
  were declared, until unlisted methods are refused. A row that needs
  something narrower than `today` gives it a line there too, as `File`'s
  `open` has.

Add your methods to `who_may_call_each_method` in `block_calls.rs`, which
pins who may call each, and test in an integration test that a guest is
refused what they may not call
(`crates/arugulad/tests/integration/share.rs` calls as someone a session
is shared with).

### 6. Draw it on the web

A new file, `web/src/shell/blocks/note.tsx`, and its import in
`web/src/shell/blocks/index.ts` (the import is what registers it):

```tsx
// A line of text as a block (the guide's example): crates/daemon/src/note_block.rs, config `{text}`.

import { BlockLoading } from "./block-states";
import { registerView, type ViewProps } from "./view";

function NoteBlock({ state, call }: ViewProps<"note">) {
  if (!state) return <BlockLoading what="the note" />;
  return (
    <p class="note-block" onDblClick={() => void call({ method: "set", text: "" }, "couldn't clear it")}>
      {state.text}
    </p>
  );
}

registerView("note", { Body: NoteBlock, title: () => "Note" });
```

`state` is `NoteState` and `call` takes a `NoteCall`, both from
`proto.gen.ts`: reading a field the daemon doesn't send, or calling a method
the kind doesn't have, fails the typecheck
(`web/src/shell/blocks/typed-views.check.ts` pins that). The wrapper does
the rest of a `BlockView`: showing and hiding, updates, `text` (what it
draws, unless you pass `text`), `title` (its `KINDS` word, unless you pass
`title`), focus and disposal, and draws a broken block's error.

A plain view takes `ViewProps<K>` alone, as the note does: `id`, `state`,
`call` and `shown` (some client draws it now). Start there. Everything it
does goes through `call`, so it needs no `client`, and the same `Body` can
draw in a sandboxed frame later (an embed, #1801). Take
`ViewProps<K> & { client: Client }` only when it does something only the
page can (opens a block beside itself, reads Arugula cloud as the person
looking): the board and file views do.

**A view of someone else's page** (the embed block, #1801) is a plain view
whose `Body` is an `<iframe>` on that site's own origin, never the app's:
`sandbox="allow-scripts allow-same-origin allow-popups allow-forms"`,
`referrerpolicy="no-referrer"` and `credentialless` (Preact's types don't
know it yet: spread it, `{...{ credentialless: true }}`, never `""`,
which Chromium's boolean property reads as off; the e2e spec checks the
frame's request carries no cookie). Check in the view
that the URL the state names is on the domain the state says, so a bad state
can't frame anywhere else. Its chrome (a kit `Row` naming the domain, an
Open `Button`) is ours; nothing inside the frame is. The sites it may frame
are a table in proto (`arugula_proto::embed::PROVIDERS`), and the pages'
CSP names them from it (`embed::frame_src()`): see step 8.

A kind whose renderer owns its element (a terminal-like one) uses
`registerBlock` and a `BlockView` instead; the agent and browser blocks do.

The page opens a block through the client (the board's `pinBoard` does):

```ts
await client.openBlock({ type: "note", config: { text }, split: from, from_pane: from });
```

The header's word and glyph, Reset, and the fleet's grouping read the
type's `KINDS` row (step 1) through `kindSpec` (`web/src/shared/kinds.ts`);
its glyph's path goes in `PANE_GLYPH` (`web/src/shared/ui/icons.tsx`), or
the typecheck fails. Two places still know types by name:

| Where | What | Without it |
|---|---|---|
| `web/src/shell/ui/commands.tsx` | an entry in the pane menu, if people open it by hand | — |
| `web/src/shell/blocks/lazy.ts` | a Labs kind: its chunk (its flag comes from `KINDS`) | — |

Styling: use the kit's parts and role tokens (`web/src/shared/kit/`,
[design/language.md](design/language.md)); no new colour, size or shape
without a token. Reuse a block's layout classes before adding CSS (the embed block draws in
the browser block's `.browser` and `.browser-frame`): `check-budget` caps the
web's CSS lines, and the cap only goes down. The phone's web layout draws the same view, so make it
work at a phone's width.

### 7. Let agents and the CLI open it

For `show kind note` in MCP, register a `ShowSpec` (the base's
`mcp/registry.rs`); follow `board`:

1. an args struct (`ShowBoardArgs` in `crates/arugulad-mcp/src/tools.rs`):
   its doc comments are the tool's text;
2. a `ShowSpec` row: its `Kind` (name, description, schema, flag) and how it
   opens. A plain kind is `Open::Block`: a function from its arguments to the
   block's `kind`, `config` and the answer's words (`show_board`), and `show`
   does `beside`, the machine, the open and the answer. That row is the one
   registration. `Open::Run` is the escape hatch, for a kind that does more
   than open a block (`pr` reads the forge, `changes` waits for the diff).

A core kind's row goes in `SHOW` in `crates/arugulad-mcp/src/tools.rs`; a
feature crate's goes through `registry::show(Some("after"), &SPEC)` from its
`register` (`arugulad-control-tools`' `place`). `show`'s table and its
dispatch both read the rows, so there's nothing else to wire.

Then re-bless the tool list, which only main's CI checks:

```sh
ARUGULA_BLESS=1 cargo test -p arugulad --bin arugulad whole_tests
```

Also tell `block_is` in `crates/arugulad-control-tools/src/places.rs` what
to call it in an agent's words (what to show it as comes from `place`).

A CLI verb is optional: `crates/cli/src/cmd/chat.rs` or `diff.rs` are short
ones that post an `OpenRequest`. Without one, `arugula call` still reaches
its methods, and `POST /api/blocks` opens it.

### 8. Places, native and the phone app

- **Overview and board places** read your `KINDS` row's `place`: the
  place pane kind (`PaneKind` in `crates/control-wire/src/layout.rs`) that
  shows one. `Some("block")` places it by its `%N` as a `block` pane, which
  `PaneBody` (`web/src/shared/boards/arranged.tsx`) draws with your own web
  view, the one its machine draws, over the place's live connection to
  that machine: no second renderer, no new `PaneKind` and no cloud change.
  `block_is` and `show kind place` refuse a `block` pane of a kind whose
  `place` isn't `block`. Leave it `None` for a kind a place shouldn't draw
  (an editor's or app's frame, the owner's own panels). Only a kind that
  places as something other than itself (a Doc by its id, a room) needs
  a `PaneKind` of its own, `just contract-schema`, and a cloud pin.
- **A frame on another site** needs the page that draws it to allow it:
  `frame-src` in its CSP. The daemon's own page sets none (a browser block
  frames any web page), but Arugula cloud's app page names each origin it
  frames (`csp` in the cloud's `platform-api/src/page.rs`). A kind that
  frames a third party's site puts its origins in a table in proto
  (`arugula_proto::embed::PROVIDERS` for embeds), the cloud's CSP reads it
  (`embed::frame_src()`), and a pin of the new commit in the cloud repository
  carries it there. Until that pin, the frame is blocked on app.arugula.io.
- **The phone apps** are free: a card from your `KINDS` row. The native
  core (`summary` in `native/core/src/ffi.rs`) sends every block that isn't
  a terminal or an agent in `blocks`, with its row's `word` and `glyph`, the
  pane's `title` (your `summary().title`), a `line` of where it is (the
  file, else the repository and branch, else the folder) and its
  attention. Never its state. The iPhone app draws it as a card with
  **Open on the web**, and a question raised on it is answered like any
  pane's. If your glyph is new, give it an SF Symbol in `BlockCard.symbol`
  (`native/ios/Arugula/WorkLevel.swift`); without one it gets a plain square.
  The card's Open goes to the block on the web: it has no field for a
  link of the kind's own (an embed's Google page) yet.

## Adding a method to a kind that has one

Most new behaviour is a method on an existing kind, not a new kind: a PR is
one block, and reviewing it in place (#1800) is new methods on `forge`. The
forge block's `line_comment` is the worked example:

1. **Its arguments and answer** are proto types beside the kind's state
   (`LineComment`, `Pending`, `PendingList` in `crates/proto/src/forge.rs`).
   A new field on a type the block keeps in `layout.json` or sends to
   clients is additive: `#[serde(default)]`, and skipped when empty, so an
   older daemon's saved config still reads and an older client ignores
   it. Something the renderer reads goes in the kind's state (`ForgeState`
   gains `pending`); something only the method's caller reads doesn't. Run
   `just proto-ts` for the web's copy.
2. **Answer it** in the block's `call_by` (or, for a typed block, as a
   variant of its `Call`). What has to survive a restart goes in the
   block's config (the forge's `Config` keeps `pending`), and the block
   calls `ctx.changed()` after changing it.
3. **Declare it** in the kind's `KINDS` row, as step 5 says. While unlisted
   methods are only logged, `each_declared_method_is_as_today` also checks
   each row against `block_calls::today`, so a method with `records_by:
   true` is added to `today`'s list too. Write it out in
   `who_may_call_each_method`.
4. **Agents:** a method that writes for the person gets its agent path
   (forge: an agent's write is a draft a person sends, so an agent's line
   comments go in its review's draft, `draft kind review` with
   `line_comments`, and its `line_comment` is refused with that pointer).
   Changing MCP's text means re-blessing `mcp-tool-list.json` (below).
5. **Text:** the block's `text()` says what the method left, so `capture`,
   `history` and an agent reading the pane see it ("2 line comments for
   the next review").

## Tests

Add, for the behaviour you ship:

- **Unit tests** in the kind's file: its config's checks, its `text`, and
  each method's errors (`board_block.rs`'s tests are the model).
- **An integration test** in `crates/arugulad/tests/integration/`: open it
  with `POST /api/blocks`, read it with `GET /api/blocks/N`, call a method,
  `capture` it, restart the daemon and see it restored, close it.
  `blocks.rs` does that for the browser block, and
  `typed_blocks_restore_as_saved_and_a_bad_one_says_why` in `review.rs`
  shows a typed kind's saved config coming back unchanged, and a bad one
  coming back broken.
- **A guest test** if a method writes: a guest is refused.
- **A browser spec** in `web/e2e/` if the renderer does more than show
  text: `board-desk.spec.ts` and `doc-*.spec.ts` are examples. Use the
  helpers in `web/e2e/helpers.ts`.

Run the targeted ones locally, not the whole suite:

```sh
cargo test -p arugulad-base --lib note_block
cargo test -p arugulad --test integration blocks::
cd web && npm run typecheck
just e2e-spec e2e/note.spec.ts
```

Some suites run only on main, so run these yourself before the pull request
is ready (AGENTS.md, "Commands"):

```sh
cargo test -p arugulad --bin arugulad whole_tests   # every type has a kind; MCP tool text
cargo test -p arugulad-mcp                          # MCP instructions
cd web && npm run paths                             # only if you added a web path or title
```

and grep `web/e2e` for any menu label or key you changed. Grep the tests
for the new type's name too, `native/` among them: a test may use it as
its example of a type no build knows (`native-check` runs only in the merge
queue and on main, so a pull request's checks won't catch it; `just
native-check` will).

## Checklist

Every kind:

- [ ] `crates/proto/src/lib.rs`: the `BlockType` variant, with its config
  in the doc comment
- [ ] `crates/proto/src/block_kind.rs`: `every()` in its tests, and its `KINDS` row (word, glyph,
  work, view, closes_with_agent, only_shown, flag, telemetry, methods,
  answers). Declare each method in `methods`, with its `May` and
  `records_by`: an unlisted method is logged now and will be refused. This
  replaces the old per-surface maps (`PANE_GLYPH`'s lookup, `paneType`,
  `VIEWS`, `kindOf`, the mux's `only_shown` and an agent's views,
  telemetry's `block_kind`)
- [ ] `crates/proto/src/block_wire.rs`: its config, state and call types,
  its `KindWire`, and its line in `every_typed_block!`
- [ ] `just proto-ts`: `web/src/shared/proto.gen.ts`
- [ ] `web/src/shared/ui/icons.tsx`: `PANE_GLYPH`'s path for its glyph,
  unless it shares one
- [ ] `crates/daemon/src/lib.rs`: both lists in
  `every_type_the_daemon_makes_has_a_kind`
- [ ] `crates/daemon/src/telemetry/tests.rs`: its pinned word in
  `what_it_names`
- [ ] the kind's file: `impl TypedBlock` (or `Block` and `BlockKind` for
  what it doesn't offer), unit tests
- [ ] its registration: `kinds.typed::<T>()` in `kinds()` in
  `crates/daemon/src/lib.rs`, or its feature crate's `Feature::kinds`
- [ ] `web/src/shell/blocks/<kind>.tsx`: `registerView` (or `registerBlock`
  for a terminal-like renderer)
- [ ] `web/src/shell/blocks/index.ts`: its import
- [ ] `crates/daemon/src/block_calls.rs`: its methods in
  `who_may_call_each_method`
- [ ] an integration test in `crates/arugulad/tests/integration/`

When it applies:

- [ ] `crates/daemon/src/authz.rs`: a viewer's row for a `Read` method
- [ ] `crates/mux/src/mux/blocks.rs`: `open_block` defaults
- [ ] `web/src/shell/ui/commands.tsx`: a menu entry
- [ ] MCP `show`: args and a `ShowSpec` row (`Open::Block`), in `SHOW` in
  `crates/arugulad-mcp/src/tools.rs` or a crate's `registry::show`; `block_is` in
  `crates/arugulad-control-tools/src/places.rs`; re-bless
  `mcp-tool-list.json`
- [ ] `capture`'s special case, if its text lives elsewhere
- [ ] a CLI verb in `crates/cli/src/cmd/`
- [ ] a place: its `KINDS` row's `place` (`block` draws your view there)
- [ ] a frame on another site: its origins in a proto table the CSP reads,
  and the cloud pin (step 8)
- [ ] `native/ios/Arugula/WorkLevel.swift`: an SF Symbol for a new glyph
- [ ] a Labs flag: its `KINDS` row's `flag`, its `Flagged` registration
  in `crates/arugulad-labs/src/lib.rs`, and its chunk in
  `web/src/shell/blocks/lazy.ts`
- [ ] a browser spec in `web/e2e/`
- [ ] the main-only tests above, run by hand
