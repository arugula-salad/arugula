// What each block type is (Arugula #1794): the daemon's `KINDS` table,
// generated into proto.gen.ts. The header's word and glyph, Reset's views
// and the fleet's grouping read it; a new type without a row fails the
// typecheck there.

import { KINDS } from "./proto.gen";
import type { BlockType } from "./proto";

export type KindSpec = (typeof KINDS)[BlockType];

/** A glyph some type's row names: `PANE_GLYPH` draws each one. */
export type KindGlyph = KindSpec["glyph"];

/** Its type's row, or none for a newer daemon's type this build doesn't
 * know (its pane says so honestly, by its raw name). */
export function kindSpec(type: string | undefined): KindSpec | undefined {
  return type !== undefined && Object.hasOwn(KINDS, type) ? KINDS[type as BlockType] : undefined;
}
