// A poll that rests while the page is hidden (Arugula #1656). A tab left
// in the background read the hub every few seconds for nobody: the
// directory alone was ~20 queries a call. Hidden, the poll stops; shown
// again, it reads at once, then every `ms` as before.

/** Call `fn` every `ms` while the page is visible, and once at once when it
 * comes back into view. The first read is the caller's. The answer stops it. */
export function whileVisible(fn: () => void, ms: number): () => void {
  let t: ReturnType<typeof setInterval> | undefined;
  const run = () => {
    clearInterval(t);
    t = document.visibilityState === "visible" ? setInterval(fn, ms) : undefined;
  };
  const vis = () => {
    if (document.visibilityState === "visible") fn();
    run();
  };
  run();
  document.addEventListener("visibilitychange", vis);
  return () => {
    clearInterval(t);
    t = undefined;
    document.removeEventListener("visibilitychange", vis);
  };
}
