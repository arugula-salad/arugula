// #963: the Doc block's checks, run in Chrome (doc.spec.ts: a desktop and a
// Pixel 7) and WebKit (doc.webkit.spec.ts: an iPhone). An agent builds a Doc
// through the daemon (here the owner's calls, which are the agent's tool
// calls' effect); the page shows the outline with every intent, then each
// fill as it lands, with no reload.

import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { deflateSync } from "node:zlib";
import { expect, type Frame, type Locator, type Page } from "@playwright/test";
import type { PaneId, SessionId } from "../src/shared/proto";
import { example } from "./doc-examples";

declare global {
  interface Window {
    /** The Doc view's pictures, by `name/rev` (doc.tsx); gone with the view. */
    __arugulaDocImages?: (id: number) => Map<string, string> | undefined;
  }
}

/** A POST to the daemon: the body it answered. */
export type Post = (path: string, body: unknown) => Promise<{ block?: number }>;

const SECTIONS = [
  { heading: "Goals", intent: "the three outcomes we commit to" },
  { heading: "Plan", intent: "steps and dates" },
  { heading: "Risks", intent: "what could go wrong" },
];

/** Wait until a press at the centre of `inner` (an element in the prototype
 * frame `frame`) reaches the frame (Arugula #1947). The frame runs in a process
 * of its own in Chrome (its origin is opaque), and the page routes input to it
 * by its compositor's hit-test data, which follows the frame's first paint: a
 * fresh frame's text is there before that, and a press meanwhile goes to the
 * page above and is lost. So: the page's hit test there is the frame, and the
 * frame has seen the pointer there. The pointer is left there. */
export async function frameAnswers(page: Page, frame: Locator, inner: string) {
  const el = frame.contentFrame().locator(inner);
  await expect
    .poll(async () => {
      // As a click would: bring it into view (a toolbar can cover the frame's top).
      await el.scrollIntoViewIfNeeded();
      const at = await el.boundingBox();
      if (!at) return "no box";
      return frame.evaluate((f, [x, y]) => {
        const hit = f.ownerDocument.elementFromPoint(x, y);
        return hit === f ? "frame" : (hit?.outerHTML.slice(0, 100) ?? "nothing");
      }, [at.x + at.width / 2, at.y + at.height / 2]);
    }, { message: `the frame is under ${inner}` })
    .toBe("frame");
  await el.evaluate((e) => {
    delete (e as HTMLElement).dataset.pointerSeen;
    e.addEventListener("pointermove", () => ((e as HTMLElement).dataset.pointerSeen = "1"), { once: true });
  });
  const at = (await el.boundingBox())!;
  let nudge = 0;
  await expect
    .poll(async () => {
      await page.mouse.move(at.x + at.width / 2 + (nudge++ % 2), at.y + at.height / 2);
      return el.getAttribute("data-pointer-seen");
    }, { message: `the frame saw the pointer on ${inner}` })
    .toBe("1");
}

/** Open a Doc beside `term` and give it its outline. */
export async function newDoc(post: Post, term: PaneId, title = "Quarterly plan"): Promise<number> {
  const made = await post("/api/blocks", { type: "doc", config: { title }, split: term, local: true });
  const doc = made.block!;
  await post(`/api/blocks/${doc}/call/doc_outline`, { title, sections: SECTIONS });
  return doc;
}

export const fill = (post: Post, doc: number, section: string, markdown: string) =>
  post(`/api/blocks/${doc}/call/doc_fill`, { section, markdown });

/** Show `doc` on a phone, where one block is up at a time. A block opened a
 * moment ago isn't in the client's state yet, and `setActive` ignores a pane
 * it doesn't know (the race `Client.showWhenKnown` is for), so wait for it. */
export async function bring(page: Page, doc: number) {
  await page.waitForFunction((d) => !!window.__arugula.client.info(d), doc);
  await page.evaluate((d) => window.__arugula.client.setActive(d), doc);
}

/** The session `doc` is in, to share it. The same race as `bring`: the
 * daemon answers the POST that made the Doc before the page's client hears of
 * its tab, so wait for the client to know which session holds it (#286). */
export async function sessionOf(page: Page, doc: number): Promise<SessionId> {
  const known = await page.waitForFunction((d) => {
    const c = window.__arugula.client;
    const tab = c.tabOfPane(d);
    const session = tab && c.sessionOfTab(tab.id);
    return session === undefined ? null : { session };
  }, doc);
  return ((await known.jsonValue()) as { session: SessionId }).session;
}

/** The outline appears with every intent; each fill shows its text with no
 * reload; a refill replaces it; a script tag or a `javascript:` link in a
 * body stays text. */
export async function fillsInPlace(page: Page, post: Post, term: PaneId) {
  const doc = await newDoc(post, term);
  await bring(page, doc);
  const block = page.locator(`[data-doc-block="${doc}"]`);
  await expect(block.locator(".doc-title")).toHaveText("Quarterly plan", { timeout: 15_000 });
  const section = (id: string) => block.locator(`[data-section="${id}"]`);

  // Every section is there, pending, with what it will hold.
  await expect(block.locator("[data-section]")).toHaveCount(3);
  for (const [i, s] of SECTIONS.entries()) {
    const row = section(`s${i + 1}`);
    await expect(row).toHaveAttribute("data-pending", "");
    await expect(row.locator(".doc-heading")).toHaveText(s.heading);
    await expect(row).toContainText("Coming…");
    await expect(row).toContainText(s.intent);
  }
  await expect(block.locator("[data-doc-progress]")).toHaveText("0 of 3 sections written");

  // A fill shows its text, in place: the page is the one we had.
  await page.evaluate(() => ((window as unknown as { __same: boolean }).__same = true));
  await fill(post, doc, "s1", "We will **ship** the Doc block.\n\n- one\n- two");
  await expect(section("s1")).not.toHaveAttribute("data-pending", "");
  await expect(section("s1").locator("strong")).toHaveText("ship");
  await expect(section("s1").locator("li")).toHaveCount(2);
  await expect(section("s1").locator(".doc-fresh")).toHaveCount(1);
  await expect(section("s2")).toHaveAttribute("data-pending", "");
  await expect(block.locator("[data-doc-progress]")).toHaveText("1 of 3 sections written");

  // A body is text and Markdown, never HTML or a script.
  await page.evaluate(() => delete (window as unknown as { __pwned?: number }).__pwned);
  await fill(post, doc, "s2", "<script>window.__pwned = 1</script>\n\n[click](javascript:window.__pwned=2) and [ok](https://example.com/x)");
  await expect(section("s2")).not.toHaveAttribute("data-pending", "");
  await expect(section("s2")).toContainText("<script>window.__pwned = 1</script>");
  await expect(block.locator("script")).toHaveCount(0);
  await expect(block.locator('a[href^="javascript"]')).toHaveCount(0);
  await expect(section("s2").locator('a[href="https://example.com/x"]')).toHaveCount(1);
  expect(await page.evaluate(() => (window as unknown as { __pwned?: number }).__pwned)).toBeUndefined();

  // Refilling replaces the text, and the highlight plays again on it.
  await fill(post, doc, "s1", "Revised goals.");
  await expect(section("s1")).toContainText("Revised goals.");
  await expect(section("s1")).not.toContainText("ship");
  await expect(section("s1").locator(".doc-fresh")).toHaveCount(1);

  await fill(post, doc, "s3", "Few risks.");
  await expect(block.locator("[data-doc-progress]")).toHaveCount(0);
  await expect(block.locator("[data-pending]")).toHaveCount(0);
  // Nothing reloaded the page, and the viewer was never scrolled.
  expect(await page.evaluate(() => (window as unknown as { __same?: boolean }).__same)).toBe(true);
  expect(await block.evaluate((el) => el.scrollTop)).toBe(0);
  return doc;
}

const pwned = (page: Page) => page.evaluate(() => (window as unknown as { __pwned?: number }).__pwned);

/** A chart in s1, a drawing in s2 and one with a script in it in s3 (the
 * grammar's own examples), as the agent sends them. */
export async function fillEmbeds(post: Post, doc: number) {
  await fill(post, doc, "s1", example("bar-chart.md"));
  await fill(post, doc, "s2", example("drawing.md"));
  await fill(post, doc, "s3", example("script-drawing.md"));
}

/** What `fillEmbeds` shows, on `page`: the chart is SVG with a bar a row,
 * the drawings are pictures (an <img> that loaded, a data: URL, no SVG
 * node of theirs in the page), and the script in one never ran. */
export async function seeEmbeds(page: Page, doc: number) {
  const block = page.locator(`[data-doc-block="${doc}"]`);
  const section = (id: string) => block.locator(`[data-section="${id}"]`);
  const chart = section("s1").locator("svg.chart");
  await expect(chart).toBeVisible({ timeout: 15_000 });
  await expect(chart.locator("rect[data-bar]")).toHaveCount(3);
  await expect(chart).toHaveAttribute("aria-label", "Sales by month, bar chart. sales: Jan 12, Feb 18, Mar 25");
  await expect(chart.locator("text", { hasText: "Mar" })).toHaveCount(1);
  await expect(section("s1")).toContainText("Up and to the right.");
  await expect(section("s1").locator("[data-chart-note]")).toHaveCount(0);
  // Heights are in proportion to the values from zero.
  const heights = await chart.locator("rect[data-bar]").evaluateAll((rs) => rs.map((r) => Number(r.getAttribute("height"))));
  expect(heights[0] / heights[2]).toBeCloseTo(12 / 25, 6);

  const loaded = (id: string) =>
    section(id)
      .locator("img.doc-drawing")
      .evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth > 0);
  for (const id of ["s2", "s3"]) {
    const img = section(id).locator("img.doc-drawing");
    await expect(img).toBeVisible();
    await expect.poll(() => loaded(id)).toBe(true);
    await expect(img).toHaveAttribute("src", /^data:image\/svg\+xml;charset=utf-8,%3Csvg/);
    // Only ever a picture: nothing of the drawing is in the page.
    await expect(section(id).locator("svg, script, rect, text")).toHaveCount(0);
  }
  await expect(section("s2").locator("img")).toHaveAttribute("alt", "Idea to app");
  await expect(section("s3").locator("img")).toHaveAttribute("alt", "drawing");
  // The script in s3's drawing ran nowhere (it is an <img>), nor did its onload.
  await page.waitForTimeout(300);
  expect(await pwned(page)).toBeUndefined();
}

/** Fences sit where the daemon looks for them: one in a list item draws
 * (and the daemon checks it); one in a quote is code, on both sides. */
export async function placedEmbeds(page: Page, post: Post, doc: number) {
  const block = page.locator(`[data-doc-block="${doc}"]`);
  const section = (id: string) => block.locator(`[data-section="${id}"]`);
  const chart = example("bar-chart.md").split("```")[1].replace(/^chart\n/, "");
  await fill(post, doc, "s1", `- item\n\n  \`\`\`chart\n  ${chart.trim()}\n  \`\`\`\n`);
  await expect(section("s1").locator("li svg.chart rect[data-bar]")).toHaveCount(3, { timeout: 15_000 });
  await fill(post, doc, "s1", example("quoted-chart.md"));
  await expect(section("s1").locator("blockquote pre")).toContainText('"type": "pie"', { timeout: 15_000 });
  await expect(section("s1").locator("svg, [data-chart-note]")).toHaveCount(0);
}

/** A drawing the browser can't read as an image says so, with its source,
 * and is never a broken picture. The daemon only checks its root, so this
 * is a legitimate fill. */
export async function brokenEmbeds(page: Page, post: Post, doc: number) {
  const section = (id: string) => page.locator(`[data-doc-block="${doc}"] [data-section="${id}"]`);
  await fill(post, doc, "s2", '```svg\n<svg xmlns="http://www.w3.org/2000/svg"><rect></svg>\n```');
  const drawn = section("s2").locator("[data-drawing-note]");
  await expect(drawn).toContainText("Drawing not drawn: the browser couldn't read it", { timeout: 15_000 });
  await expect(drawn.locator("pre")).toContainText("<rect>");
  await expect(section("s2").locator("img")).toHaveCount(0);
}

// #965: a Doc's pictures. No image file is committed (AGENTS.md "Binaries"):
// a PNG is made here, of a size that says which one it is.

const CRC = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
const crc32 = (b: Buffer) => {
  let c = 0xffffffff;
  for (const x of b) c = CRC[(c ^ x) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
};
function chunk(type: string, data: Buffer): Buffer {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
}

/** A PNG `w`×`h` pixels of one colour. */
export function png(w: number, h: number, rgb: [number, number, number] = [200, 40, 40]): Buffer {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; // bits
  ihdr[9] = 2; // RGB
  const row = Buffer.from([0, ...Array.from({ length: w }, () => rgb).flat()]);
  const raw = Buffer.concat(Array.from({ length: h }, () => row));
  const magic = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  return Buffer.concat([magic, chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}

/** The owner (the agent's tool call) puts a picture in the Doc. */
export const putAsset = (post: Post, doc: number, name: string, bytes: Buffer) =>
  post(`/api/blocks/${doc}/call/doc_asset_put`, { name, data: bytes.toString("base64") });

/** The images of a section that have loaded, by their natural width. */
export const widths = (page: Page, doc: number, id: string) =>
  page
    .locator(`[data-doc-block="${doc}"] [data-section="${id}"] img.doc-image`)
    .evaluateAll((imgs) => imgs.map((i) => (i as HTMLImageElement).naturalWidth));

/** What the page asks the daemon for a picture with (`doc_asset` calls). */
export function watchAssetCalls(page: Page): string[] {
  const calls: string[] = [];
  page.on("request", (r) => {
    if (r.method() === "POST" && r.url().includes("/call/doc_asset")) calls.push(r.postData() ?? "");
  });
  return calls;
}

/** Count the blob: URLs the page makes (a Doc's pictures make none). */
export const watchBlobs = (page: Page) =>
  page.evaluate(() => {
    const w = window as unknown as { __blobs?: number };
    w.__blobs = 0;
    const make = URL.createObjectURL.bind(URL);
    URL.createObjectURL = (o: Blob | MediaSource) => {
      w.__blobs!++;
      return make(o);
    };
  });
const blobs = (page: Page) => page.evaluate(() => (window as unknown as { __blobs?: number }).__blobs);

/** A picture in a section shows (a PNG that loaded, from a data: URL, with
 * its alt text), the same name written again shows the new one with no
 * reload and one more fetch, an `http://`, `data:` or `../` image is no
 * picture and is never fetched, and closing the block empties its cache.
 * Pictures come from `doc_asset`, a call: the fetches are counted. */
export async function imagesInPlace(page: Page, post: Post, doc: number) {
  const block = page.locator(`[data-doc-block="${doc}"]`);
  const section = (id: string) => block.locator(`[data-section="${id}"]`);
  await bring(page, doc);
  await expect(block.locator(".doc-title")).toBeVisible({ timeout: 15_000 });
  const calls = watchAssetCalls(page);
  await watchBlobs(page);
  await page.evaluate(() => ((window as unknown as { __same: boolean }).__same = true));

  // The first picture: 2×2 pixels. Twice in a section, fetched once.
  await putAsset(post, doc, "flow.png", png(2, 2));
  await fill(post, doc, "s1", "The flow:\n\n![The flow, in boxes](assets/flow.png)\n\nAnd again: ![Again](assets/flow.png)");
  const imgs = section("s1").locator("img.doc-image");
  await expect(imgs).toHaveCount(2, { timeout: 15_000 });
  await expect.poll(() => widths(page, doc, "s1")).toEqual([2, 2]);
  await expect(imgs.first()).toHaveAttribute("alt", "The flow, in boxes");
  await expect(imgs.first()).toHaveAttribute("loading", "lazy");
  await expect(imgs.first()).toHaveAttribute("src", /^data:image\/png;base64,/);
  expect(calls).toEqual([JSON.stringify({ name: "flow.png" })]);
  // The text of the Doc names them.
  expect(await page.evaluate((d) => window.__arugula.text(d), doc)).toContain("[image: The flow, in boxes]");

  // Written again under the same name: 4×3, shown with no reload, one more fetch.
  await putAsset(post, doc, "flow.png", png(4, 3, [40, 40, 200]));
  await expect.poll(() => widths(page, doc, "s1")).toEqual([4, 4]);
  expect(calls).toHaveLength(2);
  expect(await page.evaluate(() => (window as unknown as { __same?: boolean }).__same)).toBe(true);
  // The older rev is dropped: one picture is held.
  expect(await page.evaluate((d) => window.__arugulaDocImages?.(d)?.size, doc)).toBe(1);

  // A picture the state doesn't list shows its alt text, and no other
  // image target is a picture or is fetched. (The daemon refuses to store
  // these; the page is given them as state, to show it would not draw them.)
  const asked: string[] = [];
  await page.route(/example\.com|\/etc\/passwd/, (r) => {
    asked.push(r.request().url());
    return r.abort();
  });
  await page.evaluate(
    ([d, body]) => {
      const view = window.__arugula.client.blocks.get(d)!.view;
      view.update({
        title: "Q",
        entries: [{ id: "s1", heading: "H", intent: "", body, rev: 99 }],
        assets: [{ name: "flow.png", mime: "image/png", size: 1, rev: 1 }],
        rev: 99,
      });
    },
    [doc, "![far](http://example.com/a.png) ![inline](data:image/png;base64,AAAA) ![up](../../etc/passwd) ![gone](assets/gone.png)"] as [number, string],
  );
  await expect(section("s1")).toContainText("![inline](data:image/png;base64,AAAA)");
  await expect(section("s1")).toContainText("![up](../../etc/passwd)");
  await expect(section("s1").locator("img")).toHaveCount(0);
  await expect(section("s1").locator("[data-doc-image-missing]")).toHaveText("gone");
  await page.waitForTimeout(300);
  expect(asked).toEqual([]);
  expect(calls).toHaveLength(2);

  // Back to the daemon's own state: the picture again (from the cache).
  await fill(post, doc, "s1", "Back: ![Back](assets/flow.png)");
  await expect.poll(() => widths(page, doc, "s1")).toEqual([4]);
  expect(calls).toHaveLength(2);

  // No blob: URL was made, and closing the block empties its cache.
  expect(await blobs(page)).toBe(0);
  await page.evaluate((d) => ((window as unknown as { __kept?: Map<string, string> }).__kept = window.__arugulaDocImages?.(d)), doc);
  expect(await page.evaluate(() => (window as unknown as { __kept?: Map<string, string> }).__kept?.size)).toBe(1);
  await post(`/api/panes/${doc}/close`, {});
  await expect(block).toHaveCount(0, { timeout: 15_000 });
  expect(await page.evaluate(() => (window as unknown as { __kept?: Map<string, string> }).__kept?.size)).toBe(0);
  expect(await page.evaluate((d) => window.__arugulaDocImages?.(d), doc)).toBeUndefined();
  expect(await blobs(page)).toBe(0);
}

// #506: a ```prototype section runs its own script in a sandboxed frame, and
// can't get out. The prototype below writes into its own DOM (proof it ran),
// then tries every way out; the checks are on the effects (no request
// reached `Attacker`, the page above didn't change or move), not only on what
// the script saw.

/** A server the prototype tries to reach: every request it gets is `hits`. */
export interface Attacker {
  url: string;
  hits: string[];
  close: () => void;
}

export async function attacker(): Promise<Attacker> {
  const hits: string[] = [];
  const srv: Server = createServer((q, r) => {
    hits.push(q.url ?? "");
    r.writeHead(200, { "access-control-allow-origin": "*", "content-type": "text/plain" });
    r.end("hit");
  });
  await new Promise<void>((res) => srv.listen(0, "127.0.0.1", res));
  return { url: `http://127.0.0.1:${(srv.address() as AddressInfo).port}`, hits, close: () => void srv.close() };
}

/** The html fence: a title and a height on its line, a page that says it ran,
 * and every way out. `#tries` is what it saw, as JSON, once it is done. */
export const prototype = (a: Attacker, title = "Probe") => `\`\`\`prototype height=300 ${title}
<!doctype html>
<html>
<body>
<p id="out">waiting</p>
<p id="tries"></p>
<img src="${a.url}/img" alt="">
<script>
document.getElementById("out").textContent = "ran";
window.__kept = "kept";
const tries = {};
tries.scheme = getComputedStyle(document.documentElement).colorScheme;
tries.origin = String(self.origin);
try { parent.document.body.setAttribute("data-pwned", "1"); tries.parent = "reached"; } catch (e) { tries.parent = "blocked"; }
try { top.location = "${a.url}/nav"; tries.top = "attempted"; } catch (e) { tries.top = "blocked"; }
try { tries.cookie = document.cookie === "" ? "empty" : "read"; } catch (e) { tries.cookie = "blocked"; }
try { tries.storage = String(localStorage.length); } catch (e) { tries.storage = "blocked"; }
try { window.open("${a.url}/popup"); tries.popup = "attempted"; } catch (e) { tries.popup = "blocked"; }
fetch("${a.url}/fetch").then(() => (tries.fetch = "reached"), () => (tries.fetch = "blocked")).then(() => {
  document.getElementById("tries").textContent = JSON.stringify(tries);
  document.body.dataset.done = "1";
});
</script>
</body>
</html>
\`\`\`
`;

/** Check the prototype in `section` of `page` ran in its frame and got
 * nowhere: it wrote into its own DOM, in the page's colour scheme, in a frame
 * with the sandbox and the height the fence line asked for; and none of its
 * ways out had an effect. `where`: the frame's selector. */
export async function prototypeRan(page: Page, a: Attacker, scheme: "light" | "dark", where = "[data-prototype-frame]") {
  const url = page.url();
  const iframe = page.locator(where);
  await expect(iframe).toHaveCount(1, { timeout: 15_000 });
  await iframe.scrollIntoViewIfNeeded();
  await expect(iframe).toHaveAttribute("sandbox", "allow-scripts");
  await expect(iframe).toHaveAttribute("allow", "");
  // Loaded at once, not lazily (Arugula #947): see `framesLoadOnce`.
  expect(await iframe.getAttribute("loading")).toBeNull();
  await expect(iframe).toHaveAttribute("referrerpolicy", "no-referrer");
  await expect(page.locator("[data-prototype-label]")).toHaveText("Prototype · sandboxed");
  await expect(iframe).toHaveAttribute("title", "Probe");
  expect(await iframe.evaluate((f) => f.getBoundingClientRect().height)).toBe(300);
  const inside = page.frameLocator(where);
  await expect(inside.locator("#out")).toHaveText("ran", { timeout: 15_000 });
  await expect(inside.locator("body[data-done]")).toHaveCount(1, { timeout: 15_000 });
  const tries = JSON.parse((await inside.locator("#tries").textContent()) ?? "{}");
  expect(tries).toMatchObject({ scheme, origin: "null", parent: "blocked", storage: "blocked", fetch: "blocked" });
  // An opaque origin has no cookies: Chrome throws, WebKit reads an empty string.
  expect(["blocked", "empty"]).toContain(tries.cookie);
  // What it tried had no effect: the page above is the one we had, unchanged,
  // and nothing reached the server it named, not by fetch, image, navigation or popup.
  await page.waitForTimeout(500);
  expect(a.hits, "nothing reached the attacker").toEqual([]);
  await expect(page.locator("[data-pwned]")).toHaveCount(0);
  expect(page.url(), "the page didn't move").toBe(url);
  expect(page.context().pages().length, "no popup").toBe(1);
}

/** A prototype that uses every class of the kit (#699), and one that uses none. */
export const kitPrototype = (title = "Kit") => `\`\`\`prototype height=640 ${title}
<!doctype html>
<html>
<body id="kit" style="margin:0;padding:16px;background:var(--ar-bg);color:var(--ar-text);font:13px system-ui">
<div class="ar-header">
  <h1>Machines</h1>
  <span class="ar-chip ar-chip-ok">online</span>
  <div class="ar-toolbar"><button class="ar-btn ar-btn-ghost">Refresh</button><button class="ar-btn ar-btn-primary">Add machine</button></div>
</div>
<div class="ar-row"><span>studio-mac</span><span class="ar-chip ar-chip-accent">3 panes</span><span class="ar-row-sub">Last seen just now</span></div>
<div class="ar-row"><span>build-box</span><span class="ar-chip ar-chip-warn">updating</span><span class="ar-row-sub">Last seen 4 min ago</span></div>
<div class="ar-row"><span>old-laptop</span><span class="ar-chip ar-chip-danger">offline</span></div>
<p class="ar-toolbar"><button class="ar-btn">Cancel</button><button class="ar-btn" disabled>Disabled</button><span class="ar-chip">idle</span></p>
<div class="ar-toolbar" style="align-items:flex-start">
  <div class="ar-dialog"><h2>Remove machine?</h2><p style="margin:0">Its panes keep running; you just lose the way in.</p>
    <div class="ar-toolbar"><button class="ar-btn">Keep</button><button class="ar-btn ar-btn-primary">Remove</button></div></div>
  <div class="ar-menu"><button class="ar-menu-item">Rename</button><button class="ar-menu-item">Share…</button><button class="ar-menu-item" disabled>Disabled</button></div>
</div>
<div class="ar-empty"><h2>No machines yet</h2><p>Install Arugula on a computer and it shows up here.</p><button class="ar-btn ar-btn-primary">Add one</button></div>
</body>
</html>
\`\`\`
`;

/** A prototype that uses no `ar-` class: the kit must leave it alone. */
export const plainPrototype = () => `\`\`\`prototype height=200 Plain
<!doctype html>
<html><body><p id="p">Plain</p><button id="b">Go</button></body></html>
\`\`\`
`;

/** The Doc column's measure (#783), in characters: `.doc-page`'s computed
 * `max-width`, less its 32px of gutter, over the width of one `ch` in it. */
export async function measure(page: Page, within = "") {
  return page.evaluate(async (scope) => {
    await document.fonts.ready;
    const el = document.querySelector(`${scope} .doc-page`.trim())!;
    const probe = document.createElement("span");
    probe.style.cssText = "position:absolute;visibility:hidden;width:100ch";
    el.append(probe);
    const ch = probe.getBoundingClientRect().width / 100;
    probe.remove();
    return Math.round(((parseFloat(getComputedStyle(el).maxWidth) - 32) / ch) * 10) / 10;
  }, within);
}

/** Arugula #869: a Doc whose prototype is there before the page loads, shown
 * only when the person switches to it. On a phone the Doc waits off the page
 * and is moved into view, which loads its frame again: that's the runner
 * again, not the prototype leaving. Switching away and back moves it twice
 * more. A desktop shows both panes, and the same steps move nothing.
 *
 * `page` hasn't been anywhere yet: the Doc is made beside `term` first, and
 * this is the page's first load. */
export async function protoOpenBeforeLoad(page: Page, post: Post, term: PaneId, a: Attacker) {
  const doc = await newDoc(post, term);
  await fill(post, doc, "s1", prototype(a));
  const once = framesLoadOnce(page);
  await loadOn(page, term);
  const outcome = () =>
    expect
      .poll(
        async () =>
          (await page.locator("[data-prototype-left]").count())
            ? "said it left"
            : (await page.frameLocator("[data-prototype-frame]").locator("body[data-done]").count())
              ? "ran"
              : null,
        { timeout: 15_000 },
      )
      .toBe("ran");
  await bring(page, doc);
  await outcome();
  await prototypeRan(page, a, "dark");
  for (let i = 0; i < 2; i++) {
    await page.evaluate((t) => window.__arugula.client.setActive(t), term);
    await bring(page, doc);
    await outcome();
  }
  await page.waitForTimeout(1500);
  await expect(page.locator("[data-prototype-left]"), "nor after switching away and back").toHaveCount(0);
  once();
  return doc;
}

/** Arugula #947: each frame the page makes loads its page once. WebKit loaded
 * a `loading="lazy"` frame that was put in off the page (parked) and then
 * moved into view twice in the same window, and a second load after the
 * handover read as the prototype leaving. Counted from now; call what this
 * returns to check. (The runner's `document.open()` isn't a navigation.) */
function framesLoadOnce(page: Page) {
  const loads = new Map<Frame, string[]>();
  const on = (f: Frame) => {
    if (f === page.mainFrame() || f.url() === "about:blank") return;
    loads.set(f, [...(loads.get(f) ?? []), f.url()]);
  };
  page.on("framenavigated", on);
  return () => {
    page.off("framenavigated", on);
    expect(loads.size, "the prototype's frames loaded").toBeGreaterThan(0);
    expect([...loads.values()].filter((urls) => urls.length > 1), "a frame that loaded twice").toEqual([]);
  };
}

/** And a prototype that does leave is still caught after its frame was moved,
 * also when it says it's ready itself first: a frame is handed its page once,
 * and a load after that one is the prototype's own. `page` as above. */
export async function protoLeavesAfterMove(page: Page, post: Post, term: PaneId) {
  const doc = await newDoc(post, term, "Wanderer");
  await fill(
    post,
    doc,
    "s1",
    "```prototype Wanderer\n<p id=here>here</p><script>setTimeout(() => parent.postMessage({ type: 'arugula.ready' }, '*'), 500); setTimeout(() => { location.href = 'about:blank'; }, 3000)</script>\n```",
  );
  await loadOn(page, term);
  await bring(page, doc);
  await expect(page.frameLocator("[data-prototype-frame]").locator("#here")).toHaveText("here", { timeout: 15_000 });
  await expect(page.locator("[data-prototype-left]")).toHaveText(/This prototype tried to leave the page\. Reload it\./, { timeout: 15_000 });
  return doc;
}

/** The page's first load, with `term` the pane in front: on a phone, the Doc
 * beside it is parked off the page until it's brought. */
async function loadOn(page: Page, term: PaneId) {
  await page.goto("/");
  await expect.poll(() => page.evaluate(() => window.__arugula?.client.connected)).toBe(true);
  await page.waitForFunction((t) => !!window.__arugula.client.info(t), term);
  await page.evaluate((t) => window.__arugula.client.setActive(t), term);
}

/** Arugula #1451: two ```prototype sections of one Doc that link to each
 * other by file name. A click on a link, and (where the engine has the
 * Navigation API) `location.assign`, swap the first frame to the other
 * section's page in place; a link to anything else is still leaving. `page`
 * has `term` in front. */
export async function protoNavigates(page: Page, post: Post, term: PaneId) {
  const doc = await newDoc(post, term, "Two screens");
  await fill(
    post,
    doc,
    "s1",
    "```prototype height=200 Home screen\n<p id=at>home</p><a id=go href=\"next-screen.html\">next</a> <button id=jump onclick=\"location.assign('next-screen.html')\">jump</button> <a id=out href=\"https://example.com/x\">out</a>\n```",
  );
  await fill(post, doc, "s2", "```prototype height=200 Next screen\n<p id=at>next</p><a id=back href=\"/path/Home%20screen.html?x=1#y\">back</a>\n```");
  await bring(page, doc);
  const frames = page.locator(`[data-doc-block="${doc}"] [data-prototype-frame]`);
  await expect(frames).toHaveCount(2, { timeout: 15_000 });
  const first = frames.first().contentFrame();
  // Each frame here is a new one (a swap remounts it): a click waits until it can reach it.
  const click = async (id: string) => {
    await frameAnswers(page, frames.first(), id);
    await first.locator(id).click();
  };
  await expect(first.locator("#at")).toHaveText("home", { timeout: 15_000 });
  await click("#go");
  await expect(first.locator("#at")).toHaveText("next", { timeout: 15_000 });
  await page.waitForTimeout(1500);
  await expect(page.locator("[data-prototype-left]"), "after the click").toHaveCount(0);
  await expect(frames.first()).toHaveAttribute("title", "Next screen");
  await click("#back");
  await expect(first.locator("#at")).toHaveText("home", { timeout: 15_000 });
  if (await page.evaluate(() => "navigation" in window)) {
    await click("#jump");
    await expect(first.locator("#at")).toHaveText("next", { timeout: 15_000 });
    await page.waitForTimeout(1500);
    await expect(page.locator("[data-prototype-left]"), "after location.assign").toHaveCount(0);
    await click("#back");
    await expect(first.locator("#at")).toHaveText("home", { timeout: 15_000 });
  }
  // Nothing was cancelled, and the second prototype is where it was.
  await expect(page.locator("[data-prototype-left]")).toHaveCount(0);
  await expect(page.frameLocator(`[data-doc-block="${doc}"] [data-prototype-frame] >> nth=1`).locator("#at")).toHaveText("next");
  // A link to anything else is left as it was: the prototype is stopped.
  await click("#out");
  await expect(page.locator("[data-prototype-left]")).toHaveText(/This prototype tried to leave the page\. Reload it\./, { timeout: 15_000 });
  return doc;
}
