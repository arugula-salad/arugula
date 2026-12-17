// A win on the Overview takes no width (Arugula #2375): what won blooms
// (shared/kit/win.ts), and nothing it's in scrolls sideways while it plays.
// A board's done count going up blooms its ledger row, at a desktop's width
// and a narrow window's (one column); a phone's Overview draws boards as
// tiles, which don't bloom, so there Needs you cleared to zero is the win
// (its list clips sideways, so it never scrolled: a guard, not the bug).
// On the Overview's fixture (./overview-fixture.ts), with Launch's views
// read again on a resync.
import { expect, test, type Page } from "@playwright/test";
import { B, chatOn, LATER, launch, overview, P, say, view } from "./overview-fixture";

test.use({ permissions: ["local-network-access"] });

const hear = (page: Page, ev: unknown) => page.evaluate((ev) => (window as unknown as { __chat: { heard(ev: unknown, id: string): void } }).__chat.heard(ev, ""), ev);

/** Launch with #11 moved to Done: 2 of 5 done, up from 1. */
function oneMoreDone() {
  const v = launch();
  const next = v.zones.find((z) => z.id === "lane_next")!;
  const done = v.zones.find((z) => z.id === "lane_done")!;
  done.rows.push(...next.rows.splice(0).map((r) => ({ ...r, lane: "done" as const })));
  return v;
}

/** From now on, each frame: every box `won` is in, up to the page, that can scroll sideways and is wider inside than it shows (`tag.class scrollWidth>clientWidth`): a scrollbar across. A box that lets what's in it spill, or clips it (Needs you, #2253), shows none of its own. */
async function watchWidths(page: Page, won: string) {
  await page.evaluate((won) => {
    const w = window as unknown as { __wide: string[] };
    w.__wide = [];
    const frame = () => {
      for (let el = document.querySelector(won)?.parentElement ?? null; el; el = el.parentElement)
        if ((el === document.scrollingElement || /auto|scroll/.test(getComputedStyle(el).overflowX)) && el.scrollWidth > el.clientWidth)
          w.__wide.push(`${el.tagName.toLowerCase()}.${el.className} ${el.scrollWidth}>${el.clientWidth}`);
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }, won);
}

/** The win blooms, its marks go, and nothing scrolled sideways meanwhile. */
async function bloomedInPlace(page: Page) {
  await expect(page.locator(".k-bloom")).toHaveCount(1, { timeout: 10_000 });
  await expect(page.locator(".k-bloom, .k-shimmer")).toHaveCount(0, { timeout: 3_000 });
  expect(await page.evaluate(() => [...new Set((window as unknown as { __wide: string[] }).__wide)])).toEqual([]);
}

for (const [name, viewport] of [
  ["a desktop", { width: 1440, height: 900 }],
  ["a narrow window", { width: 800, height: 900 }],
] as const)
  test(`on ${name}, a board's win blooms its row and nothing scrolls sideways while it plays`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await overview(page);
    await chatOn(page);
    const won = `.ov-ledger [data-ov-board="${B}"]`;
    await expect(page.locator(won)).toBeVisible();
    // The page's first reads settle before the board moves.
    await page.waitForTimeout(1_500);
    await page.unroute(`**/api/projects/${P}/boards/views`);
    await page.route(`**/api/projects/${P}/boards/views`, (r) => r.fulfill({ json: [oneMoreDone(), view(LATER, "Later", [["row_z", "next", 21, "Someday"]])] }));
    await watchWidths(page, won);
    await hear(page, { type: "resync" });
    await bloomedInPlace(page);
    await expect(page.locator(`${won} [data-ov-board-count]`)).toContainText("2");
  });

test("on a phone, Needs you cleared blooms its section and nothing scrolls sideways while it plays", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await overview(page);
  const approval = {
    id: "prp_win",
    kind: "approval",
    group: "decide",
    counts: true,
    title: "Start a worker on #12 on geek?",
    from: { name: "Chief of staff · Arugula" },
    subject: { type: "proposal", id: "prp_win", url: `/p/${P}/chat`, project: P },
    since: Date.now() - 60_000,
    answer: { via: "card", options: ["Start", "Not now"] },
  };
  await say(page, [approval]);
  // A phone's Needs you is the Home's card: "1 needs you", then All clear.
  await expect(page.locator("[data-needs-list] [data-home-need-count='1']")).toBeVisible({ timeout: 15_000 });
  await watchWidths(page, "[data-needs-list] section");
  await say(page, []);
  await expect(page.locator("[data-needs-list] [data-home-clear]")).toBeVisible({ timeout: 15_000 });
  await bloomedInPlace(page);
});
