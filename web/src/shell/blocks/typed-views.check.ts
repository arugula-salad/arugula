// The typecheck is the test (Arugula #1798): a typed view's state and calls
// are the daemon's (`BlockWire`, from `just proto-ts`), so a field the
// daemon doesn't send, or a method its type doesn't have, fails `tsc`. Each
// line below must stay an error; if one stops being one, the types drifted.
// Types only: nothing here is bundled.

import type { CallOf, StateOf } from "./view";

// @ts-expect-error: a file's state has no `lines`.
export type NoSuchField = StateOf<"file">["lines"];

// @ts-expect-error: a board's state is its board's id, a string.
export const boardIsAString: StateOf<"board"> = { board: 7 };

// @ts-expect-error: a file block has no method `save`.
export const noSuchMethod: CallOf<"file"> = { method: "save" };

// @ts-expect-error: `open` needs its path.
export const openNeedsAPath: CallOf<"file"> = { method: "open" };

// @ts-expect-error: a board block has no methods but `state`, which the wrapper doesn't call.
export const boardHasNoCalls: CallOf<"board"> = { method: "state" };
