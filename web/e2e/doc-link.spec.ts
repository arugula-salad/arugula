// #1066: a shared Doc's snapshot, opened by the web's own code. The daemon
// makes `crates/daemon/tests/fixtures/docs/link-vector.json` (a Rust test
// checks it byte for byte against the code that seals), and these open it
// with `src/doc-link.ts`, as the page does, on WebCrypto alone: no browser.
// Also what the share page may pull in, read from the build.

import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import { Broken, additionalData, fromBase64Url, keyFromHash, layoutOf, openParts, openSnapshot } from "../src/shell/doc-link";
import { sealParts, snapshotBytes, toBase64Url } from "../src/shared/docs/doc-seal";
import { paint, preset, sliders } from "../src/shared/kit/look";

const here = dirname(fileURLToPath(import.meta.url));
const vector = JSON.parse(readFileSync(join(here, "../../crates/daemon/tests/fixtures/docs/link-vector.json"), "utf8")) as {
  id: string;
  ver: number;
  key: string;
  parts: string[];
  manifest: { title: string; entries: { id: string; heading: string; intent: string; body: string | null }[]; assets: { name: string; mime: string; size: number }[] };
  assets: { name: string; b64: string }[];
};

const bytes = (b64: string) => new Uint8Array(Buffer.from(b64, "base64"));
const key = fromBase64Url(vector.key);
const parts = () => vector.parts.map(bytes);

test("the vector made in Rust opens in the web's code", async () => {
  const { manifest, blobs } = await openSnapshot(key, vector.id, vector.ver, parts());
  expect(manifest).toEqual(vector.manifest);
  expect(blobs.map((b) => Buffer.from(b).toString("base64"))).toEqual(vector.assets.map((a) => a.b64));
  expect(vector.parts.length).toBeGreaterThanOrEqual(4);
  // The additional data is the bytes the daemon binds.
  expect(new TextDecoder().decode(additionalData(vector.id, vector.ver, 2, 5))).toBe(`ADL1|${vector.id}|${vector.ver}|2|5`);
});

// Arugula #871: the browser seals a team Doc's link. A round trip in the
// web's code alone would open its own mistakes, so this makes the vector's
// parts from its manifest and assets, with the nonces Rust's test counts
// (0, 1, 2… big-endian, in the last eight bytes), and wants every byte equal.
test("the web's sealer makes the bytes the Rust sealer made", async () => {
  const blobs = vector.assets.map((a) => bytes(a.b64));
  const plain = snapshotBytes(vector.manifest, blobs);
  const counted = (n: number) => {
    const iv = new Uint8Array(12);
    new DataView(iv.buffer).setBigUint64(4, BigInt(n));
    return iv;
  };
  const made = await sealParts(key, vector.id, vector.ver, plain, 64, counted);
  expect(made.map((p) => Buffer.from(p).toString("base64"))).toEqual(vector.parts);
  // What it seals opens, and the key's text is the vector's.
  const opened = await openSnapshot(key, vector.id, vector.ver, made);
  expect(opened.manifest).toEqual(vector.manifest);
  expect(toBase64Url(key)).toBe(vector.key);
  // A part is a fresh nonce each, at the size control takes.
  const random = await sealParts(key, vector.id, 1, new Uint8Array(100), 64);
  expect(random.length).toBe(2);
  expect(Buffer.from(random[0]!.subarray(0, 12)).equals(Buffer.from(random[1]!.subarray(0, 12)))).toBe(false);
  expect((await sealParts(key, vector.id, 1, new Uint8Array(0))).length).toBe(1);
});

test("a manifest with a layout opens as it did before layouts, and an unknown layout reads as a doc (Arugula #827)", async () => {
  const seal = (json: object) => {
    const m = new TextEncoder().encode(JSON.stringify(json));
    const out = new Uint8Array(8 + m.length);
    out.set(new TextEncoder().encode("ADL1"));
    new DataView(out.buffer).setUint32(4, m.length);
    out.set(m, 8);
    return sealOne(key, vector.id, 1, 0, 1, out).then((p) => openSnapshot(key, vector.id, 1, [p]));
  };
  const base = { title: "T", entries: [], assets: [] };
  const tabs = await seal({ ...base, layout: "tabs" });
  expect(tabs.manifest.title).toBe("T");
  expect(layoutOf(tabs.manifest)).toBe("tabs");
  expect(layoutOf((await seal({ ...base, layout: "prototype" })).manifest)).toBe("prototype");
  expect(layoutOf((await seal({ ...base, layout: "gallery" })).manifest)).toBe("doc");
  expect(layoutOf((await seal(base)).manifest)).toBe("doc");
  // The vector, made without one, is a doc.
  expect(layoutOf((await openSnapshot(key, vector.id, vector.ver, parts())).manifest)).toBe("doc");
});

test("the key is read from the fragment, 32 bytes of base64url, and nothing else", () => {
  expect(keyFromHash(`#k=${vector.key}`)).toEqual(key);
  expect(keyFromHash(`k=${vector.key}`)).toEqual(key);
  // A tab named after the key (Arugula #829) is not part of it.
  expect(keyFromHash(`#k=${vector.key}&s=s2`)).toEqual(key);
  for (const bad of ["", "#", "#k=", `#k=${vector.key}&s=`, `#k=${vector.key}&s=a b`, "#k=AAAA", `#k=${vector.key}x`, `#k=${vector.key}=`, `#k=${vector.key.replace(/.$/, "!")}`, `#key=${vector.key}`, `#k=${vector.key}&x=1`]) {
    expect(keyFromHash(bad), bad).toBeNull();
  }
});

test("swapped parts, parts of another version, another link, a dropped end or a wrong key don't open", async () => {
  const open = (k = key, id = vector.id, ver = vector.ver, p = parts()) => openSnapshot(k, id, ver, p);
  await open();

  const swapped = parts();
  [swapped[1], swapped[2]] = [swapped[2]!, swapped[1]!];
  await expect(open(key, vector.id, vector.ver, swapped)).rejects.toBeInstanceOf(Broken);
  // The decryption itself refuses, not just the snapshot's checks after it.
  await expect(openParts(key, vector.id, vector.ver, swapped)).rejects.toBeInstanceOf(Broken);

  // Part 0 of another version: sealed by the same key, bound to ver+1.
  await expect(open(key, vector.id, vector.ver + 1, parts())).rejects.toBeInstanceOf(Broken);
  const other = await sealOne(key, vector.id, vector.ver + 1, 0, parts().length, new Uint8Array(40));
  const mixed = parts();
  mixed[0] = other;
  await expect(open(key, vector.id, vector.ver, mixed)).rejects.toBeInstanceOf(Broken);

  await expect(open(key, "f".repeat(32))).rejects.toBeInstanceOf(Broken);
  await expect(open(key, vector.id, vector.ver, parts().slice(0, -1))).rejects.toBeInstanceOf(Broken);
  await expect(open(key, vector.id, vector.ver, [...parts(), parts()[0]!])).rejects.toBeInstanceOf(Broken);
  await expect(open(key, vector.id, vector.ver, [])).rejects.toBeInstanceOf(Broken);

  const wrong = key.slice();
  wrong[0]! ^= 1;
  await expect(open(wrong)).rejects.toBeInstanceOf(Broken);
  await expect(open(key.slice(0, 16))).rejects.toBeInstanceOf(Broken);

  const flipped = parts();
  flipped[3]![20]! ^= 1;
  await expect(open(key, vector.id, vector.ver, flipped)).rejects.toBeInstanceOf(Broken);
});

/** Seal `plain` as part `n` of `of` under `key`, as the daemon does. */
async function sealOne(k: Uint8Array, id: string, ver: number, n: number, of: number, plain: Uint8Array): Promise<Uint8Array> {
  const iv = new Uint8Array(12).fill(9);
  const ck = await crypto.subtle.importKey("raw", k as BufferSource, "AES-GCM", false, ["encrypt"]);
  const ct = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: additionalData(id, ver, n, of) as BufferSource, tagLength: 128 }, ck, plain as BufferSource));
  return new Uint8Array([...iv, ...ct]);
}

test("a snapshot with a bad magic, manifest or asset length is broken, though its parts open", async () => {
  const seal = (plain: Uint8Array) => sealOne(key, vector.id, 1, 0, 1, plain).then((p) => [p]);
  const manifest = new TextEncoder().encode(JSON.stringify({ title: "T", entries: [], assets: [] }));
  const frame = (magic: string, len: number, body: Uint8Array, tail = new Uint8Array(0)) => {
    const out = new Uint8Array(8 + body.length + tail.length);
    out.set(new TextEncoder().encode(magic));
    new DataView(out.buffer).setUint32(4, len);
    out.set(body, 8);
    out.set(tail, 8 + body.length);
    return out;
  };
  const open = async (plain: Uint8Array) => openSnapshot(key, vector.id, 1, await seal(plain));
  expect((await open(frame("ADL1", manifest.length, manifest))).manifest.title).toBe("T");
  await expect(open(frame("ADL2", manifest.length, manifest))).rejects.toBeInstanceOf(Broken);
  await expect(open(frame("ADL1", manifest.length + 5, manifest))).rejects.toBeInstanceOf(Broken);
  await expect(open(frame("ADL1", manifest.length, manifest, new Uint8Array(3)))).rejects.toBeInstanceOf(Broken);
  const notJson = new TextEncoder().encode("{nope");
  await expect(open(frame("ADL1", notJson.length, notJson))).rejects.toBeInstanceOf(Broken);
  const shape = new TextEncoder().encode(JSON.stringify({ title: 3, entries: [], assets: [] }));
  await expect(open(frame("ADL1", shape.length, shape))).rejects.toBeInstanceOf(Broken);
  const cut = new TextEncoder().encode(JSON.stringify({ title: "T", entries: [], assets: [{ name: "a.png", mime: "image/png", size: 10 }] }));
  await expect(open(frame("ADL1", cut.length, cut, new Uint8Array(4)))).rejects.toBeInstanceOf(Broken);
  await expect(openParts(key, vector.id, 1, [new Uint8Array(10)])).rejects.toBeInstanceOf(Broken);
});

// The page behind a link must not pull in the app (#1064, decision 5): no
// client, telemetry, service worker or socket. Read from the build: the
// chunks `dist/doc.html` loads, and every chunk those import, by name and by
// what they contain.
test("the share page's chunks are the Doc renderer and nothing of the app", async () => {
  const dist = join(here, "../dist");
  test.skip(!existsSync(join(dist, "doc.html")), "needs the web build (just web)");
  const html = readFileSync(join(dist, "doc.html"), "utf8");
  const direct = [...html.matchAll(/(?:src|href)="\/(assets\/[^"]+\.js)"/g)].map((m) => m[1]!);
  const seen = new Set<string>();
  const walk = (f: string) => {
    if (seen.has(f)) return;
    seen.add(f);
    const js = readFileSync(join(dist, f), "utf8");
    for (const m of js.matchAll(/(?:from|import)\s*["']\.\/([^"']+\.js)["']/g)) walk(`assets/${m[1]}`);
    expect(js, f).not.toMatch(/WebSocket|serviceWorker|sendBeacon|XMLHttpRequest|EventSource|localStorage|import\(/);
    expect(js, f).not.toContain("/api/");
  };
  direct.forEach(walk);
  const names = [...seen].map((f) => f.replace(/^assets\//, "").replace(/-[\w-]{8}\.js$/, ""));
  console.log(`doc.html loads: ${[...seen].join(", ")}`);
  // The entry and the renderer (and the modulepreload polyfill Vite adds),
  // and the two chunks it shares with the app: Preact (`hooks`, its own
  // since kit/win.ts brought preact/hooks more importers, #1688), and
  // shared/ui's icons, time and block states (named for the last, since
  // Lift 6a left fewer importers).
  expect(names.sort()).toEqual(["block-states", "doc", "doc-render", "hooks", "modulepreload-polyfill"]);
  // Styles only: the page's own, with the app's stylesheet inside it (a
  // chunk of its own would be shared with the app and reorder its cascade).
  expect([...html.matchAll(/rel="stylesheet"[^>]*href="([^"]+)"/g)].map((m) => m[1]!.replace(/-[\w-]{8}\.css$/, ""))).toEqual(["/assets/doc"]);
  const index = readFileSync(join(dist, "index.html"), "utf8");
  expect(index, "the app's own CSS stays the app's").not.toMatch(/assets\/style-/);
  // No icon request (the leaf is a data: URL, #255), no beacon, no other page's script.
  expect(html).toContain('<link rel="icon" type="image/svg+xml" href="data:image/svg+xml,');
  expect(html).toContain('<meta name="referrer" content="no-referrer"');
  expect(html.match(/<script/g)).toHaveLength(1);
});

// #1679: the page round a shared Doc is Calm, as the Doc is, not the app's
// default Look (Lagoon since Joy), in dark and light.
test("the share page's house pair is Calm's, not the default Look's", () => {
  const dist = join(here, "../dist");
  test.skip(!existsSync(join(dist, "doc.html")), "needs the web build (just web)");
  const html = readFileSync(join(dist, "doc.html"), "utf8");
  const css = readFileSync(join(dist, html.match(/rel="stylesheet"[^>]*href="\/([^"]+\.css)"/)![1]!), "utf8");
  const calm = preset("calm");
  for (const dark of [true, false]) {
    const own = paint(dark, sliders(dark, calm), calm);
    expect(own.canvas, "Calm isn't the default Look").not.toBe(paint(dark, sliders(dark)).canvas);
    // (The app's tokens.css, inside it, has the default's dark: Calm's is the house pair's.)
    expect(css, dark ? "dark" : "light").toMatch(new RegExp(`--canvas: ?${own.canvas}`));
  }
});
