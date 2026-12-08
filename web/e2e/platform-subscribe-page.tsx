// The fixture page for the shell's platform api's `subscribe` (Arugula
// #2018): one subscriber, added before the fleet or who's signed in is
// set, counts what it hears. platform-subscribe.spec.ts sets either with
// `window.__fx.set("fleet" | "signedIn", name)`, announces a change with
// `__fx.emit(name)`, reads `__fx.heard()` and `__fx.listeners(name)`, and
// lets go with `__fx.off()`. No daemon is involved.

import type { Client } from "../src/shell/client";
import type { Fleet } from "../src/shell/fleet";
import { shellPlatformApi } from "../src/shell/platform-api";
import { setSignedIn, type SignedIn } from "../src/shell/signed-in";
import { setFleet } from "../src/shell/ui/hosts";

type Store = { fns: Set<() => void>; subscribe(fn: () => void): () => void };
const store = (): Store => ({
  fns: new Set(),
  subscribe(fn) {
    this.fns.add(fn);
    return () => void this.fns.delete(fn);
  },
});
const stores: Record<string, Store> = { f1: store(), f2: store(), s1: store() };

const api = shellPlatformApi({ toast() {} } as unknown as Client);
let heard = 0;
const off = api.subscribe(() => heard++);

(window as unknown as { __fx: unknown }).__fx = {
  set: (what: "fleet" | "signedIn", name: string) =>
    what === "fleet" ? setFleet(stores[name] as unknown as Fleet) : setSignedIn({ ...stores[name]!, teams: [] } as unknown as SignedIn),
  emit: (name: string) => [...stores[name]!.fns].forEach((fn) => fn()),
  heard: () => heard,
  listeners: (name: string) => stores[name]!.fns.size,
  off,
};
