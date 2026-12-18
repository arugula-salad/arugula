// Where you were, per project (Arugula #989): which pages are a project's
// place, what's kept and when, and that a kept path is only ever a page of
// its own project. Run with `node --experimental-strip-types`.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { PROJECT_KEY, SAVED_AT_KEY, SETTLE_MS, savePlaces, keptPath, lastProject, notePane, notePlace, paneKey, paneOf, placeIn, placeKey, placeOf } from "../src/platform/places-kept.ts";
import { parse } from "../src/platform/paths.ts";
import { accountBackend, loadSeen, pref, setSeenBackend } from "../src/shared/seen.ts";

const P = "prj_3e5d802cb4b08d43074df6c32f5344c1";
const Q = "prj_00000000000000000000000000000001";
const D = "da5b786733ac68a9";

test("a project's pages are its places; chat, settings, the inbox and the lists aren't", () => {
  for (const path of [`/p/${P}`, `/p/${P}/boards`, `/p/${P}/docs`, `/p/${P}/sessions`, `/p/${P}/runs`, `/p/${P}/machines/${D}?pane=3`, `/p/${P}/machines/swarm`])
    assert.equal(placeIn(parse(...path.split(/(?=\?)/))), P, path);
  for (const path of ["/", "/inbox", "/boards", "/settings", `/settings/project/${P}`, `/p/${P}/settings`, "/design", `/p/${P}/chat`, `/p/${P}/dm/dm_00aa11bb22cc33dd`, "/machines", "/nowhere"]) assert.equal(placeIn(parse(path)), null, path);
});

test("a kept path is only ever one of this origin's pages of its own project", () => {
  assert.equal(keptPath(`/p/${P}/docs`, P), `/p/${P}/docs`);
  assert.equal(keptPath(`/p/${P}-arugula/machines/${D}?pane=3`, P), `/p/${P}-arugula/machines/${D}?pane=3`);
  for (const v of [`/p/${Q}/docs`, "//evil.example/p/x", "https://evil.example/", "/inbox", 42, null, `/p/${P}/${"x".repeat(400)}`]) assert.equal(keptPath(v, P), null, String(v));
});

test("steps are kept once they settle, as the project and its place; leaving the page saves at once", () => {
  setSeenBackend(null);
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    notePlace(parse(`/p/${P}/boards`), `/p/${P}/boards`);
    notePlace(parse(`/p/${P}/docs`), `/p/${P}/docs`);
    assert.equal(pref(placeKey(P)), null, "not saved before it settles");
    assert.equal(placeOf(P), `/p/${P}/docs`, "but read as it is now");
    mock.timers.tick(SETTLE_MS);
    assert.equal(placeOf(P), `/p/${P}/docs`);
    assert.equal(lastProject(), P);
    // Chat isn't a place: the project and its place stay.
    notePlace(parse(`/p/${Q}/chat`), `/p/${Q}/chat`);
    mock.timers.tick(SETTLE_MS);
    assert.equal(lastProject(), P);
    assert.equal(placeOf(Q), null);
    // Leaving the page saves what waits.
    notePane(P, `/p/${P}/machines/${D}?pane=7`);
    savePlaces();
    assert.equal(paneOf(P), `/p/${P}/machines/${D}?pane=7`);
    // Another project's pane isn't this one's.
    notePane(P, `/p/${Q}/machines/${D}?pane=1`);
    mock.timers.tick(SETTLE_MS);
    assert.equal(pref(paneKey(P)), `/p/${P}/machines/${D}?pane=7`);
    assert.equal(pref(PROJECT_KEY), P);
  } finally {
    mock.timers.reset();
  }
});

test("leaving the page saves what waits as one write that outlives it, and the next page here reads it until a later save (Arugula #2376)", async () => {
  const store = new Map();
  globalThis.localStorage = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => void store.set(k, v), removeItem: (k) => void store.delete(k) };
  const saves = [];
  const fresh = async (hub) => {
    setSeenBackend(accountBackend(async () => ({ ...hub }), async (changes, leaving) => void saves.push({ changes, leaving })));
    await loadSeen();
  };
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: 1000 });
  try {
    await fresh({ [PROJECT_KEY]: P, [SAVED_AT_KEY]: 500 });
    notePlace(parse(`/p/${Q}/docs`), `/p/${Q}/docs`);
    savePlaces(true);
    assert.deepEqual(saves, [{ changes: { [PROJECT_KEY]: Q, [placeKey(Q)]: `/p/${Q}/docs`, [SAVED_AT_KEY]: 1000 }, leaving: true }]);
    // Nothing waiting: nothing sent.
    savePlaces(true);
    assert.equal(saves.length, 1);
    // The next page hears the hub before that save landed: what was left here wins.
    await fresh({ [PROJECT_KEY]: P, [SAVED_AT_KEY]: 500 });
    assert.equal(lastProject(), Q);
    assert.equal(placeOf(Q), `/p/${Q}/docs`);
    // Another device saved since: the hub's wins.
    await fresh({ [PROJECT_KEY]: P, [SAVED_AT_KEY]: 2000 });
    assert.equal(lastProject(), P);
    // A step that settles is saved as the page goes on, and is newer than what was left.
    await fresh({ [PROJECT_KEY]: P, [SAVED_AT_KEY]: 500 });
    mock.timers.tick(1000);
    notePlace(parse(`/p/${P}/boards`), `/p/${P}/boards`);
    mock.timers.tick(SETTLE_MS);
    assert.equal(saves.at(-1).leaving, false);
    assert.equal(lastProject(), P);
  } finally {
    mock.timers.reset();
    setSeenBackend(null);
    delete globalThis.localStorage;
  }
});
