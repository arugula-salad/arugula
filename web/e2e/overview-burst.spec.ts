// What the Overview reads when the platform pushes its boards (Arugula
// #2108), counted at the page's fetch as overview-resync.spec.ts counts:
// - one board pushed: that board, at once;
// - a burst (a CI run's webhooks push the boards of its PRs a few at a
//   time): the first board at once, and the rest of the burst in one read
//   of the views (a third of the boards or more, as both of these two
//   are), never a read per push.
import { expect, test, type Page } from "@playwright/test";
import { B, chatOn, LATER, overview, P } from "./overview-fixture";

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
const hear = (page: Page, ev: unknown) =>
  page.evaluate((ev) => (window as unknown as { __chat: { heard(ev: unknown, id: string): void } }).__chat.heard(ev, ""), ev);
const pushed = (page: Page, target: string) => hear(page, { type: "object", room: `room_${target}`, target });
const boardReads = (a: string[]) => a.filter((x) => /^GET \/api\/(boards\/|projects\/[^/]+\/boards\/views)/.test(x));
const VIEWS = `GET /api/projects/${P}/boards/views`;

async function ready(page: Page) {
  await overview(page);
  await chatOn(page);
  await expect(page.locator("[data-ov-board]")).toHaveCount(2);
  // The page's first reads (and the fixture's) settle.
  await page.waitForTimeout(1_500);
  await count(page);
}

test("one board pushed is that board read at once; a burst is it and then the one read of the views", async ({ page }) => {
  await ready(page);
  await pushed(page, LATER);
  await expect.poll(async () => boardReads(await asked(page)), { timeout: 2_000 }).toEqual([`GET /api/boards/${LATER}`]);
  await page.waitForTimeout(1_000);
  expect(boardReads(await asked(page))).toEqual([`GET /api/boards/${LATER}`]);

  await forget(page);
  for (let i = 0; i < 4; i++) {
    await pushed(page, B);
    await pushed(page, LATER);
  }
  await page.waitForTimeout(1_500);
  // Before #2108 this was eight reads, one a push.
  expect(boardReads(await asked(page))).toEqual([`GET /api/boards/${B}`, VIEWS]);

  // The same board again and again: it at once, and once more after.
  await forget(page);
  for (let i = 0; i < 4; i++) await pushed(page, B);
  await page.waitForTimeout(1_500);
  expect(boardReads(await asked(page))).toEqual([`GET /api/boards/${B}`, `GET /api/boards/${B}`]);
});
