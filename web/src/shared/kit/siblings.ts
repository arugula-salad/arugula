// A row of the work sections' list (./work.tsx): one of the thing's
// siblings. No Preact here, so the node tests read the order.

import type { JSX } from "preact";
import type { State } from "./state-mark";

export interface Sibling {
  /** Unique in its list: the thing's id. */
  key: string;
  title: string;
  /** Where it opens. */
  href: string;
  mark?: State | JSX.Element;
  /** Its kind, a word ("#12", "ask"). */
  label?: string;
  meta?: string[];
  /** It wants you: drawn as a need, and first. */
  need?: boolean;
  /** Opens it in place instead of following `href` (an Inbox ask, a
   * Settings section): a plain click only. */
  onOpen?: (e: MouseEvent) => void;
}

/** The ones that want you first (P9), each part in the order it came. */
export const needsFirst = <T extends { need?: boolean }>(items: T[]): T[] => [...items.filter((i) => i.need), ...items.filter((i) => !i.need)];
