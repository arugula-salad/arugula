// What the PR block's Merge sheet says Merge will do (Arugula #1789): join
// the base branch's merge queue, where the queue merges it its own way, or
// merge it now by the method picked. Merge itself is unchanged: on a branch
// with a queue it always joins it (forge-github's `merge`).

/** The sheet's line: `queue` is whether the base branch has a merge queue
 * (null: not known yet); `how` is the picked method in words. */
export function mergeSays(base: string, queue: boolean | null | undefined, github: boolean, how: string): string {
  if (queue) return `Joins ${base}'s merge queue: it merges when its group passes, by the queue's own method.`;
  if (queue == null && github) return `Checking whether ${base} has a merge queue…`;
  return `Merges into ${base} now (${how}).`;
}
