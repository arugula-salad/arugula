// What the Overview's page reads when its live stream comes back after
// missing what might have (Arugula #2109), counted at the page's fetch, so
// the requests the fixture page answers itself (chat's) count too:
// - `resync`: the room list, Saved, the sidebar and pins once each, and the
//   boards in one read of their views, never one read per board, spread
//   over a few seconds;
// - `hello` with the id it resumed from: nothing but telling control what's
//   open (control sends what was missed, or `resync`);
// - a burst of resyncs soon after one: one more catch-up, five seconds
//   after the last;
// - a hidden page: the boards wait until it's shown.
import { expect, test, type Page } from "@playwright/test";
import { chatOn, overview } from "./overview-fixture";

// A page a route fulfils has no address of its own, so Chrome counts it as
// public and won't let it reach the daemon on loopback without this.
test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

/** Every request the page makes from now: `METHOD path`. */
async function count(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { __asked: string[] };
    w.__asked = [];
    const before = window.fetch;
    window.fetch = (input, init) => {
      const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
      w.__asked.push(`${init?.method ?? "GET"} ${url.pathname}${url.search}`);
      return before(input, init);
    };
  });
}
const asked = (page: Page) => page.evaluate(() => [...(window as unknown as { __asked: string[] }).__asked]);
const forget = (page: Page) => page.evaluate(() => void ((window as unknown as { __asked: string[] }).__asked = []));
const hear = (page: Page, ev: unknown, lastId = "") =>
  page.evaluate(({ ev, lastId }) => (window as unknown as { __chat: { heard(ev: unknown, id: string): void } }).__chat.heard(ev, lastId), { ev, lastId });
const boardReads = (a: string[]) => a.filter((x) => /^GET \/api\/(boards\/|projects\/[^/]+\/boards\/views)/.test(x));
const show = (page: Page, state: "hidden" | "visible") =>
  page.evaluate((state) => {
    Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  }, state);

async function ready(page: Page) {
  await overview(page);
  await chatOn(page);
  await expect(page.locator("[data-ov-board]")).toHaveCount(2);
  // The page's first reads (and the fixture's) settle.
  await page.waitForTimeout(1_500);
  await count(page);
}

test("a resync reads the chat once each and the boards in one read, spread out; a clean resume reads nothing", async ({ page }) => {
  await ready(page);
  await hear(page, { type: "resync" });
  await expect.poll(async () => boardReads(await asked(page)), { timeout: 6_000 }).toEqual(["GET /api/projects/prj_aaaa0002/boards/views"]);
  await page.waitForTimeout(3_500);
  const all = await asked(page);
  // Before #2109 this was every subscriber at once: a GET per board, the layout, cards and more.
  expect(boardReads(all)).toEqual(["GET /api/projects/prj_aaaa0002/boards/views"]);
  expect(all.filter((a) => a.startsWith("GET /api/chat?home=1"))).toHaveLength(1);
  expect(all.filter((a) => a === "GET /api/chat/sidebar")).toHaveLength(1);
  expect(all.filter((a) => a === "GET /api/chat/saved")).toHaveLength(1);
  // A bound on the whole catch-up, whatever the page holds besides.
  expect(all.length, all.join("\n")).toBeLessThanOrEqual(12);
  // Nothing asked twice.
  expect(new Set(all).size, all.join("\n")).toBe(all.length);

  // Back with the id it last had: control replays what was missed.
  await forget(page);
  await hear(page, { type: "hello", stream: "str_again" }, "1-42");
  await page.waitForTimeout(4_000);
  expect(await asked(page)).toEqual(["POST /api/chat/live/open"]);
});

test("a burst of resyncs is one catch-up now and one a little later, not one each", async ({ page }) => {
  await ready(page);
  await hear(page, { type: "resync" });
  await expect.poll(async () => boardReads(await asked(page)).length, { timeout: 6_000 }).toBe(1);
  await forget(page);
  for (let i = 0; i < 5; i++) await hear(page, { type: "resync" });
  // The next one waits (5 s after the last): nothing of the chat or the boards read at once.
  await page.waitForTimeout(500);
  expect((await asked(page)).filter((a) => a.includes("/api/chat") || boardReads([a]).length)).toEqual([]);
  await expect.poll(async () => boardReads(await asked(page)).length, { timeout: 10_000 }).toBe(1);
  await page.waitForTimeout(3_500);
  const all = await asked(page);
  expect(boardReads(all)).toHaveLength(1);
  expect(all.filter((a) => a.startsWith("GET /api/chat?home=1"))).toHaveLength(1);
});

test("a hidden page reads its boards again when it's shown, not before", async ({ page }) => {
  await ready(page);
  await show(page, "hidden");
  await hear(page, { type: "resync" });
  await page.waitForTimeout(4_000);
  expect(boardReads(await asked(page))).toEqual([]);
  await show(page, "visible");
  await expect.poll(async () => boardReads(await asked(page)), { timeout: 6_000 }).toEqual(["GET /api/projects/prj_aaaa0002/boards/views"]);
});
