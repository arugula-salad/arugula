// A block that isn't a terminal, as the page shows it. Like a terminal's
// view, its element is moved between layout slots rather than recreated, so
// moving a block around never reloads it.

import { render, type VNode } from "preact";
import type { Client } from "../client";
import type { BlockType, BlockWire, Broken, PaneId } from "../../shared/proto";
import { KINDS } from "../../shared/proto.gen";
import { BlockError } from "./block-states";

export interface BlockView {
  /** The element placed in the block's slot. */
  readonly host: HTMLElement;
  setVisible(visible: boolean): void;
  /** The daemon's latest state for the block (whole, not a diff). */
  update(state: unknown): void;
  /** What to call it in tabs and lists. */
  title(): string;
  /** Plain text, as `capture --text` would give (for tests and copying). */
  text(): string;
  focus(): void;
  dispose(): void;
  /** Its place in the layout is `cols`×`rows` cells. */
  layout?(cols: number, rows: number): void;
  /** It's being closed here: close what it stands for. */
  closing?(): void;
}

export type BlockRenderer = (client: Client, id: PaneId) => BlockView;

const renderers = new Map<BlockType, BlockRenderer>();

/** Each block type's module registers how to draw it. */
export function registerBlock(type: BlockType, make: BlockRenderer) {
  renderers.set(type, make);
}

/** A typed block type (`arugula_proto::block_wire`, Arugula #1798). */
export type TypedKind = keyof BlockWire;
/** What a typed block's daemon side sends its view. */
export type StateOf<K extends TypedKind> = BlockWire[K]["state"];
/** One of a typed block's methods, with its arguments: `{ method: "goto", line: 3 }`. */
export type CallOf<K extends TypedKind> = BlockWire[K]["call"];

/** What a typed view's `Body` is given. A sandboxed view (an embed, #1801)
 * declares only these; one in the page also takes `client`. */
export interface ViewProps<K extends TypedKind> {
  id: PaneId;
  /** Null until the daemon has said it. */
  state: StateOf<K> | null;
  /** Calls one of its methods; resolves to whether it went (a failure is toasted as `failure`). */
  call: (call: CallOf<K>, failure?: string) => Promise<boolean>;
  /** Some client draws its tab now. */
  shown: boolean;
}

export interface TypedView<K extends TypedKind> {
  Body: (p: ViewProps<K> & { client: Client }) => VNode | null;
  /** What to call it in tabs and lists. Default: its word (`KINDS`). */
  title?: (state: StateOf<K>) => string;
  /** Plain text, as `capture --text` would give. Default: what it draws. */
  text?: (state: StateOf<K>) => string;
  /** Where focus goes. Default: its first button or field. */
  focus?: (host: HTMLElement) => void;
}

/** A saved block its daemon can't read: it says why instead (`Broken`). */
function brokenWhy(state: unknown): string | null {
  return typeof state === "object" && state !== null && "broken" in state ? (state as Broken).broken : null;
}

/** A typed block type's view (Arugula #1798): a Preact `Body` given its
 * state and calls as `just proto-ts` says they are, so a field the daemon
 * doesn't send fails the typecheck. The wrapper does the rest of a
 * `BlockView`, and draws a block that came back broken. `registerBlock`
 * stays for the terminal-like types. */
export function registerView<K extends TypedKind>(kind: K, view: TypedView<K>) {
  const word = KINDS[kind].word;
  registerBlock(kind, (client, id): BlockView => {
    const host = document.createElement("div");
    host.className = `block block-${kind}`;
    let state: StateOf<K> | null = null;
    let broken: string | null = null;
    let shown = true;
    const call = (c: CallOf<K>, failure?: string) => {
      const { method, ...args } = c as { method: string };
      return client.api(`/api/blocks/${id}/call/${method}`, args, failure);
    };
    const draw = () =>
      render(
        broken !== null ? (
          <BlockError title={`This ${word} can't be shown`} detail={broken} data-block-broken={kind} />
        ) : (
          <view.Body client={client} id={id} state={state} call={call} shown={shown} />
        ),
        host,
      );
    draw();
    return {
      host,
      setVisible(v) {
        host.style.display = v ? "" : "none";
        if (v !== shown) {
          shown = v;
          draw();
        }
      },
      update(s) {
        broken = brokenWhy(s);
        state = broken === null ? (s as StateOf<K>) : null;
        draw();
      },
      title: () => (state && view.title ? view.title(state) : word),
      text: () => broken ?? (state && view.text ? view.text(state) : (host.textContent ?? "")),
      focus: () => (view.focus ? view.focus(host) : host.querySelector<HTMLElement>("button, input")?.focus({ preventScroll: true })),
      dispose() {
        render(null, host);
        host.remove();
      },
    };
  });
}

export function makeBlockView(type: BlockType, client: Client, id: PaneId): BlockView {
  const make = renderers.get(type);
  return make ? make(client, id) : unknownView(type);
}

function unknownView(type: string): BlockView {
  const host = document.createElement("div");
  host.className = "block block-unknown";
  host.textContent = `This client can't show ${type} blocks yet.`;
  return {
    host,
    setVisible: (v) => (host.style.display = v ? "" : "none"),
    update: () => {},
    title: () => type,
    text: () => host.textContent ?? "",
    focus: () => {},
    dispose: () => host.remove(),
  };
}
