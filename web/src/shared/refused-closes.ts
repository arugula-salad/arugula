// The closes a place's layout sent for a pane whose shell is gone (Arugula
// #1863) and control refused (Arugula #2111). Refused, the page reads the
// record again, which runs the shell check again: without this it sent the
// same close at once, forever. A refused close isn't sent again until the
// record's rev moves, and then not before its wait, which doubles with each
// refusal. Its shell back on its machine forgets it.

/** The wait after a pane's first refused close, in ms. */
export const RETRY_MS = 10_000;
/** The longest wait between a pane's refused closes, in ms. */
export const MAX_RETRY_MS = 10 * 60_000;

interface Refusal {
  /** The record's rev the close was sent at. */
  rev: number;
  tries: number;
  /** Not sent again before this. */
  until: number;
  why: string;
  said: boolean;
}

export class RefusedCloses {
  private all = new Map<string, Refusal>();

  /** Control refused closing `pane`, the record at `rev`. */
  refused(pane: string, rev: number, why: string, now = Date.now()) {
    const was = this.all.get(pane);
    const tries = (was?.tries ?? 0) + 1;
    this.all.set(pane, { rev, tries, until: now + Math.min(MAX_RETRY_MS, RETRY_MS * 2 ** (tries - 1)), why, said: was?.said ?? false });
  }

  /** A close of `pane` was refused and not forgotten. */
  has(pane: string): boolean {
    return this.all.has(pane);
  }

  /** Whether to send `pane`'s close now, the record at `rev`. */
  may(pane: string, rev: number, now = Date.now()): boolean {
    const r = this.all.get(pane);
    return !r || (r.rev !== rev && now >= r.until);
  }

  /** Why `pane`'s close was refused, once: to say to the person. */
  toSay(pane: string): string | null {
    const r = this.all.get(pane);
    if (!r || r.said) return null;
    r.said = true;
    return r.why;
  }

  forget(pane: string) {
    this.all.delete(pane);
  }

  clear() {
    this.all.clear();
  }
}
