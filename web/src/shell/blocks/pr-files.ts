// A pull request's changed files by directory (Arugula #1789), for the
// PR block's Files tab (./pr-review.tsx).

import type { PrFile } from "../../shared/proto";

/** A directory's changed files, and what they add and remove. */
export interface DirGroup {
  dir: string;
  files: PrFile[];
  add: number;
  del: number;
}

/** The changed files by directory (Arugula #1789), directories and files in path order; the top level is "". */
export function byDir(files: PrFile[]): DirGroup[] {
  const groups = new Map<string, DirGroup>();
  for (const f of [...files].sort((a, b) => a.path.localeCompare(b.path))) {
    const dir = f.path.slice(0, Math.max(f.path.lastIndexOf("/"), 0));
    const g = groups.get(dir) ?? { dir, files: [], add: 0, del: 0 };
    g.files.push(f);
    g.add += f.add;
    g.del += f.del;
    groups.set(dir, g);
  }
  return [...groups.values()].sort((a, b) => a.dir.localeCompare(b.dir));
}
