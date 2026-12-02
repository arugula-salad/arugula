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

The daemon side is two traits in `crates/mux/src/block.rs`: `Block` (one
block) and `BlockKind` (how to make one from its config, and check a config
before it's placed). `BlockKinds` is the registry the mux makes blocks from,
when one is opened and when the layout is restored. The web side is one
registry too, `registerBlock` in `web/src/shell/blocks/view.ts`. A type the
page has no renderer for shows "This client can't show … blocks yet".

The smallest real kinds to copy from are the board block
(`crates/daemon/src/board_block.rs` and `web/src/shell/blocks/board.tsx`)
and team chat (`crates/daemon/src/team_chat.rs`,
`web/src/shell/blocks/team-chat.tsx`). The file and diff blocks
(`crates/arugulad-review/`) show a kind registered by a feature crate.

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

`view` and `closes_with_agent` are two sets on purpose: a page or a board is
Reset's to close, but stays when the agent that opened it closes.

Nothing fails quietly now. Without a row,
`every_block_type_has_exactly_one_row` (proto) fails, and so does the web's
typecheck: `just proto-ts` writes `KINDS` into `proto.gen.ts` as a
`Record<BlockType, …>`, and `PANE_GLYPH` must draw every glyph a row names.
Two more checks make you list the type: `every_type_the_daemon_makes_has_a_kind`
in `crates/daemon/src/lib.rs` (both lists) and the pinned telemetry words in
`what_it_names` (`crates/daemon/src/telemetry/tests.rs`), which dashboards
key on.

### 2. Implement the block

A new file, `crates/daemon/src/note_block.rs`, declared in
`crates/daemon/src/lib.rs` beside `board_block`. If the kind belongs to a
feature crate (`arugulad-forge`, `arugulad-review`, `arugulad-docs`, …), it
goes there instead; see step 3.

```rust
//! A line of text as a block (the guide's example). Config `{text}`.
//!
//! Methods: `state`, `set {text}`.

use std::sync::{Arc, Mutex};

use arugula_proto::BlockType;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::block::{Block, BlockCtx, BlockKind, Summary, no_method};

/// The longest note kept.
const MAX: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub text: String,
}

impl Config {
    fn checked(self) -> Result<Self, String> {
        if self.text.chars().count() > MAX {
            return Err(format!("a note is at most {MAX} characters"));
        }
        Ok(self)
    }
}

pub struct NoteKind;

impl BlockKind for NoteKind {
    fn create(&self, ctx: BlockCtx, config: Value) -> Result<Arc<dyn Block>, String> {
        let config: Config = serde_json::from_value(config).map_err(|e| format!("note config: {e}"))?;
        let b = Arc::new(Note { ctx, config: Mutex::new(config.checked()?) });
        // Pages already connected hear of a new block's state only when it
        // changes: say it once.
        b.ctx.changed();
        Ok(b)
    }

    fn check(&self, config: &Value) -> Result<(), String> {
        serde_json::from_value::<Config>(config.clone()).map_err(|e| format!("note config: {e}"))?.checked().map(drop)
    }
}

pub struct Note {
    ctx: BlockCtx,
    config: Mutex<Config>,
}

impl Block for Note {
    fn kind(&self) -> BlockType {
        BlockType::Note
    }

    fn config(&self) -> Value {
        json!(*self.config.lock().unwrap())
    }

    fn state(&self) -> Value {
        self.config()
    }

    fn text(&self) -> String {
        format!("{}\n", self.config.lock().unwrap().text)
    }

    fn call(&self, method: &str, args: Value) -> BoxFuture<'static, Result<Value, String>> {
        let out = match method {
            "state" => Ok(self.state()),
            "set" => serde_json::from_value::<Config>(args)
                .map_err(|e| format!("set: {e}"))
                .and_then(Config::checked)
                .map(|c| {
                    *self.config.lock().unwrap() = c;
                    // Clients redraw, and layout.json keeps the new config.
                    self.ctx.changed();
                    self.state()
                }),
            m => Err(no_method(BlockType::Note, m)),
        };
        Box::pin(async move { out })
    }

    fn close(&self) {}

    fn summary(&self) -> Summary {
        Summary { title: Some("Note".into()), ..Summary::default() }
    }
}
```

What to know about the trait:

- **`config` is what comes back after a restart.** Restore calls your
  `create` with it (`crates/mux/src/mux/mod.rs`, `restore`). Keep it small
  and keep secrets out of it: `layout.json` is plain JSON in the state dir.
  A block that holds a secret takes it through `BlockCtx` (`Secrets`).
- **`state` is pushed whole on every `ctx.changed()`.** Keep it to what the
  renderer draws. A large state (a transcript, a Doc) should be sent only
  while the block is shown: set `only_shown` in its `KINDS` row.
- **`text` is what agents read** through `capture` and `read_output`. Make
  it useful on its own. If it lives elsewhere (the board reads control), see
  the board's special case in `capture` (`crates/arugulad-mcp/src/tools.rs`
  and `crates/daemon/src/api.rs`).
- **Attention:** `ctx.attention(...)` or `ctx.reason(...)` when the block
  waits on someone, and `waiting()` for what it waits on. A card only the
  owner may answer goes in `BlockType::owner_answers`.
- **`close`** stops whatever the block runs. Its directory is retired after.
- Blocks that watch a machine (a file, a repo) should stop while nobody
  draws them: `drawn(false)`.

### 3. Register it

In `kinds()` in `crates/daemon/src/lib.rs`:

```rust
    kinds.add(BlockType::Note, note_block::NoteKind);
```

A kind with nothing but a `create` function needs no `BlockKind` of its
own: `kinds.add(BlockType::TeamChat, Make(team_chat::TeamChat::create))`.

A feature crate registers its kinds in its `Feature::kinds`
(`crates/arugulad-docs/src/lib.rs`, `crates/arugulad-review/src/lib.rs`)
instead. A Labs kind wraps itself in `labs::Flagged` so it refuses, not just
hides, with its flag off (AGENTS.md, "Labs").

`every_type_the_daemon_makes_has_a_kind` now passes: it asserts every type
but `Terminal`, `Unknown` and `Remote` has a kind.

### 4. Decide who may call its methods

There is no per-kind permission declaration yet. Whether a method may be
called, and by whom, is decided in `call` in `crates/daemon/src/api.rs`:

- methods that **write** and should record who called them (`comment`,
  `review`, `merge`, `send`, …) are in the list that calls `who_is`, and the
  block gets the name through `call_by`;
- methods that **drive** an agent (`answer`, `approve`, …) need
  `may_drive` for anyone but the owner;
- kinds whose methods are the **owner's only** (invites, a Doc's share, the
  agents catalog) are refused for anyone else just below.

Anyone who may see the pane may call any other method. So if your kind has a
method that writes, publishes or spends anything, add it to the right list,
and test that a guest is refused (`crates/arugulad/tests/integration/share.rs`
calls as someone a session is shared with). `set` in the example is harmless, so it needs
nothing.

### 5. Draw it on the web

A new file, `web/src/shell/blocks/note.tsx`, and its import in
`web/src/shell/blocks/index.ts` (the import is what registers it):

```tsx
// A line of text as a block (the guide's example): crates/daemon/src/note_block.rs, config `{text}`.

import { render } from "preact";
import type { Client } from "../client";
import type { PaneId } from "../../shared/proto";
import { BlockLoading } from "./block-states";
import { registerBlock, type BlockView } from "./view";

/** The block's state: its layout entry, which the daemon says whole. */
interface NoteState {
  text: string;
}

function NoteBlock({ s }: { s: NoteState | null }) {
  if (!s) return <BlockLoading what="the note" />;
  return <p class="note-block">{s.text}</p>;
}

registerBlock("note", (client: Client, id: PaneId): BlockView => {
  const host = document.createElement("div");
  host.className = "block block-note";
  let state: NoteState | null = null;
  const draw = () => render(<NoteBlock s={state} />, host);
  draw();
  return {
    host,
    setVisible: (v) => (host.style.display = v ? "" : "none"),
    update(s) {
      state = s as NoteState;
      draw();
    },
    title: () => "Note",
    text: () => host.textContent ?? "",
    focus: () => host.focus({ preventScroll: true }),
    dispose() {
      render(null, host);
      host.remove();
    },
  };
});
```

The renderer calls a method, and the page opens a block, through the client
(team chat's `route` and the board's `pinBoard` do):

```ts
await client.request("POST", `/api/blocks/${id}/call/set`, { text });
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
without a token. The phone's web layout draws the same `BlockView`, so make
it work at a phone's width.

### 6. Let agents and the CLI open it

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
to call it in an agent's words.

A CLI verb is optional: `crates/cli/src/cmd/chat.rs` or `diff.rs` are short
ones that post an `OpenRequest`. Without one, `arugula call` still reaches
its methods, and `POST /api/blocks` opens it.

### 7. Places, native and the phone app

- **Overview and board places** show panes of their own kinds
  (`PaneKind` in `crates/control-wire/src/layout.rs`, drawn by `PaneBody` in
  `web/src/shared/boards/arranged.tsx`), not block types. A kind that
  should be placed there needs a `PaneKind` (then `just contract-schema`),
  a branch in `PaneBody`, and a pin of the new commit in the cloud
  repository. Most kinds don't; a Doc, a PR and a board do.
- **The iPhone app** is sent terminals and agent blocks only
  (`native/core/src/ffi.rs`); other kinds don't show there yet. Nothing to
  do, but say so in the pull request if people will look for it on a phone.

## Tests

Add, for the behaviour you ship:

- **Unit tests** in the kind's file: its config's checks, its `text`, and
  each method's errors (`board_block.rs`'s tests are the model).
- **An integration test** in `crates/arugulad/tests/integration/`: open it
  with `POST /api/blocks`, read it with `GET /api/blocks/N`, call a method,
  `capture` it, restart the daemon and see it restored, close it.
  `blocks.rs` does that for the browser block.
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

and grep `web/e2e` for any menu label or key you changed.

## Checklist

Every kind:

- [ ] `crates/proto/src/lib.rs`: the `BlockType` variant, with its config
  in the doc comment
- [ ] `crates/proto/src/block_kind.rs`: its `KINDS` row (word, glyph,
  work, view, closes_with_agent, only_shown, flag, telemetry). This
  replaces the old per-surface maps (`PANE_GLYPH`'s lookup, `paneType`,
  `VIEWS`, `kindOf`, the mux's `only_shown` and an agent's views,
  telemetry's `block_kind`)
- [ ] `just proto-ts`: `web/src/shared/proto.gen.ts`
- [ ] `web/src/shared/ui/icons.tsx`: `PANE_GLYPH`'s path for its glyph,
  unless it shares one
- [ ] `crates/daemon/src/lib.rs`: both lists in
  `every_type_the_daemon_makes_has_a_kind`
- [ ] `crates/daemon/src/telemetry/tests.rs`: its pinned word in
  `what_it_names`
- [ ] the kind's file: `impl Block`, `impl BlockKind` (or `Make`), unit tests
- [ ] its registration: `kinds()` in `crates/daemon/src/lib.rs`, or its
  feature crate's `Feature::kinds`
- [ ] `web/src/shell/blocks/<kind>.tsx`: `registerBlock`
- [ ] `web/src/shell/blocks/index.ts`: its import
- [ ] an integration test in `crates/arugulad/tests/integration/`

When it applies:

- [ ] `crates/daemon/src/api.rs` `call`: write, drive and owner-only methods
- [ ] `crates/mux/src/mux/blocks.rs`: `open_block` defaults
- [ ] `web/src/shell/ui/commands.tsx`: a menu entry
- [ ] MCP `show`: args and a `ShowSpec` row (`Open::Block`), in `SHOW` in
  `crates/arugulad-mcp/src/tools.rs` or a crate's `registry::show`; `block_is` in
  `crates/arugulad-control-tools/src/places.rs`; re-bless
  `mcp-tool-list.json`
- [ ] `capture`'s special case, if its text lives elsewhere
- [ ] a CLI verb in `crates/cli/src/cmd/`
- [ ] a place pane: `PaneKind`, `just contract-schema`, `PaneBody`, the
  cloud pin
- [ ] a Labs flag: its `KINDS` row's `flag`, its `Flagged` registration
  in `crates/arugulad-labs/src/lib.rs`, and its chunk in
  `web/src/shell/blocks/lazy.ts`
- [ ] a browser spec in `web/e2e/`
- [ ] the main-only tests above, run by hand
