// The fixture page for useSubscribe over a store that arrives late or is
// swapped (Arugula #2017): a count of what the component sees, its store
// set by subscribe.spec.ts with `window.__fx.use("a" | "b" | null)`.
// `__fx.emit(name, n)` changes a store's count and announces it;
// `__fx.listeners(name)` says how many listen to it; `__fx.unmount()`.

import { render } from "preact";
import { useSubscribe } from "../src/shared/ui/hooks";

type Store = { n: number; fns: Set<() => void>; subscribe(fn: () => void): () => void };
const store = (): Store => ({
  n: 0,
  fns: new Set(),
  subscribe(fn) {
    this.fns.add(fn);
    return () => void this.fns.delete(fn);
  },
});
const stores: Record<string, Store> = { a: store(), b: store() };

function Seen({ s }: { s: Store | null }) {
  useSubscribe((fn) => s?.subscribe(fn) ?? (() => {}), [s]);
  return <p data-seen>{s ? s.n : "none"}</p>;
}

const root = document.createElement("div");
document.body.append(root);
const draw = (s: Store | null) => render(<Seen s={s} />, root);
draw(null);
(window as unknown as { __fx: unknown }).__fx = {
  use: (name: string | null) => draw(name ? stores[name]! : null),
  // Announced without a render from above: only a subscription redraws it.
  emit: (name: string, n: number) => {
    stores[name]!.n = n;
    for (const fn of stores[name]!.fns) fn();
  },
  listeners: (name: string) => stores[name]!.fns.size,
  unmount: () => render(null, root),
};
