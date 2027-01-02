// The Overview's Boards as a ledger (Arugula #1607): a row a board, in
// sections (Pinned, Asks you, Moving, Not moving, Closed this week). A
// board you pinned stays in view with nothing in flight, the pin kept on
// the Overview's layout record; a platform from before pins offers none; a
// board closed this week keeps a dimmed row saying the questions still
// open on it, one closed before that doesn't; a row opens in place (its
// chevron, or Enter or Space on the row; `e` stays unbound, #1534) to its
// goal and phases, a line each with at most four cards in flight (#1720); axe passes it. On the
// Overview's fixture (./overview-fixture.ts) with the platform's layouts
// made up (./place-layout-fake.ts).
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { B, board, LATER, overview, P, view } from "./overview-fixture";
import { fakeLayouts } from "./place-layout-fake";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const PLACE = `overview:${P}`;
const SHIPPED = "brd_e2e2shipped";
const OLD = "brd_e2e3old";
const DAY = 24 * 3600_000;

/** Shipped closed yesterday with a question for Jake still open on it; Old closed ten days ago. */
async function closedBoards(page: Page) {
  const shipped = { ...board(SHIPPED, "Shipped"), closed_at: Date.now() - DAY, progress: { done: 3, total: 4, proven: 3, review: 0, doing: 0 } };
  const old = { ...board(OLD, "Old"), closed_at: Date.now() - 10 * DAY, progress: { done: 2, total: 2, proven: 2, review: 0, doing: 0 } };
  const v = view(SHIPPED, "Shipped", [["row_s", "done", 31, "Bundle id"]]);
  const row = v.zones.find((z) => z.id === "lane_done")!.rows[0]! as Record<string, unknown>;
  row.ask = { id: "ask_1", who: "acct_jake", who_name: "Jake", question: "Which bundle id?", options: [], asked_by: "lead", raised: false, mine: false, may_answer: false };
  await page.route(`**/api/boards/${SHIPPED}`, (r) => r.fulfill({ json: { ...v, board: shipped } }));
  return [shipped, old];
}

const row = (page: Page, id: string) => page.locator(`[data-ov-board="${id}"]`);

test("a board you pin stays in view with nothing in flight, in Pinned, and the pin is kept on the Overview's record", async ({ page }) => {
  const l = await fakeLayouts(page, PLACE);
  await overview(page);
  await expect(page.locator(`[data-ov-section="still"] [data-ov-board="${LATER}"]`)).toBeVisible();
  await row(page, LATER).getByRole("button", { name: "Pin Later" }).click();
  await expect(page.locator(`[data-ov-section="pinned"] [data-ov-board="${LATER}"]`)).toBeVisible();
  await expect(row(page, LATER).locator("[data-ov-board-says]")).toHaveText("1 in Next · nothing moving");
  await expect(row(page, LATER).locator("[data-ov-pin]")).toHaveAttribute("aria-pressed", "true");
  expect(l.posted).toContainEqual({ op: "pin", board: LATER, on: true });
  expect(l.layout.pinned).toEqual([LATER]);
  // A pin isn't a change to the home tab: no "changed by … · Reset".
  await expect(page.locator("[data-board-changed]")).toHaveCount(0);
  // Read again, it's still pinned; unpinned, it goes back under Not moving.
  await page.reload();
  await expect(page.locator(`[data-ov-section="pinned"] [data-ov-board="${LATER}"]`)).toBeVisible({ timeout: 20_000 });
  await row(page, LATER).getByRole("button", { name: "Unpin Later" }).click();
  await expect(page.locator(`[data-ov-section="still"] [data-ov-board="${LATER}"]`)).toBeVisible();
  await expect(page.locator('[data-ov-section="pinned"]')).toHaveCount(0);
});

test("a platform from before pins offers none, and the ledger still shows every open board", async ({ page }) => {
  await fakeLayouts(page, PLACE, { pins: false });
  await overview(page);
  await expect(row(page, B)).toBeVisible();
  await expect(row(page, LATER)).toBeVisible();
  await expect(page.locator("[data-ov-pin]")).toHaveCount(0);
});

test("a board closed this week keeps a dimmed row with its open questions; one closed before that doesn't", async ({ page }) => {
  await fakeLayouts(page, PLACE);
  const more = await closedBoards(page);
  await overview(page, null, false, undefined, undefined, more);
  const shipped = page.locator(`[data-ov-section="closed"] [data-ov-board="${SHIPPED}"]`);
  await expect(shipped).toHaveAttribute("data-closed");
  await expect(shipped.locator("[data-ov-board-count]")).toHaveText("3/4");
  await expect(shipped.locator("[data-ov-closed-asks]")).toHaveText("· 1 question still open for Jake");
  await expect(row(page, OLD)).toHaveCount(0);
});

test("a row opens in place to its goal and phases, by its chevron or Space on the row, never e, and axe passes the ledger; Enter opens its board (Arugula #2475)", async ({ page }) => {
  await fakeLayouts(page, PLACE);
  await overview(page);
  const launch = row(page, B);
  await launch.getByRole("button", { name: "More about Launch" }).click();
  await expect(launch.locator("[data-ov-board-more]")).toBeVisible();
  await expect(launch.locator("[data-ov-board-more]")).toContainText("No goal written.");
  await expect(launch.locator("[data-ov-expand]")).toHaveAttribute("aria-expanded", "true");
  await launch.focus();
  await page.keyboard.press(" ");
  await expect(launch.locator("[data-ov-board-more]")).toHaveCount(0);
  await page.keyboard.press(" ");
  await expect(launch.locator("[data-ov-board-more]")).toBeVisible();
  await page.keyboard.press(" ");
  await page.keyboard.press("e");
  await expect(launch.locator("[data-ov-board-more]")).toHaveCount(0);
  const r = await new AxeBuilder({ page }).include("[data-ov-ledger]").analyze();
  expect(r.violations).toEqual([]);
  // Enter on the row: its board, on its page.
  await launch.focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(new RegExp(`/boards?/${B}`));
});

// An opened row (#1720): its goal clamped to two lines without its Doc id,
// a line a phase with its bar (the current one in ink, finished ones faint),
// two columns when wide, then at most four cards in flight and "+N more" on to the board.
test("an opened row has its goal in two lines, a line a phase with its bar, and at most four cards, then +N more to the board", async ({ page }) => {
  const BUSY = "brd_e2e4busy";
  const goal = "Rebuild the web app in the decided brand and leave it smaller. The plan (Doc pdc_3135825ba26320df776c6ec750a26c17) is the context for every row. ".repeat(8);
  const busy = { ...board(BUSY, "Busy"), goal };
  const rows: [string, "doing" | "review" | "done", number, string][] = [
    ...[1, 2, 3, 4, 5].map((i): [string, "doing", number, string] => [`row_d${i}`, "doing", 40 + i, `Doing number ${i} `.repeat(i === 1 ? 30 : 1)]),
    ["row_r1", "review", 50, "Review one"],
    ["row_f", "done", 51, "Finished"],
  ];
  const v = view(BUSY, "Busy", rows);
  const group = (id: string, title: string, done: number, total: number) => ({ id, rev: 1, title, progress: { done, total, proven: 0, review: 0, doing: 0 } });
  const groups = [group("zon_1", "R1: tokens and kit", 2, 2), group("zon_2", "R2: the new app", 3, 10), group("zon_3", "R3: the lead arranges the board", 0, 14)];
  await fakeLayouts(page, PLACE);
  await overview(page, null, false, undefined, undefined, [busy], [{ ...v, board: busy, groups }]);
  const r = row(page, BUSY);
  await r.getByRole("button", { name: "More about Busy" }).click();
  const more = r.locator("[data-ov-board-more]");
  // The goal: no Doc id, two lines at most.
  const g = more.locator("[data-ov-goal]");
  await expect(g).not.toContainText("pdc_");
  const lines = await g.evaluate((el) => el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight));
  expect(Math.round(lines)).toBe(2);
  // A line a phase, each with its bar and n/m, two side by side at this width.
  const phases = more.locator("[data-ov-phase]");
  await expect(phases).toHaveCount(3);
  await expect(phases.nth(1)).toContainText("R2: the new app");
  await expect(phases.nth(1)).toContainText("3/10");
  await expect(phases.nth(1)).toHaveAttribute("data-current");
  await expect(phases.nth(0)).toHaveAttribute("data-done");
  await expect(more.locator("[data-ov-phase] .ov-bar")).toHaveCount(3);
  const [a, b] = await Promise.all([phases.nth(0).boundingBox(), phases.nth(1).boundingBox()]);
  expect(Math.round(a!.y)).toBe(Math.round(b!.y));
  for (const i of [0, 1, 2]) expect((await phases.nth(i).boundingBox())!.height).toBeLessThan(24);
  // Four of the six cards in flight, a line each, then +2 more on to the board.
  const cards = more.locator("[data-ov-board-line]:has([data-standing])");
  await expect(cards).toHaveCount(4);
  for (const i of [0, 1, 2, 3]) expect((await cards.nth(i).boundingBox())!.height).toBeLessThan(24);
  const rest = more.locator("[data-ov-board-rest]");
  await expect(rest).toHaveText("+2 more");
  await expect(rest).toHaveAttribute("href", (await r.locator("[data-ov-board-title]").getAttribute("href"))!);
});

// Plain type (#1646): a row's figures in the body face, its board's title at
// regular weight, and the section headings the list's only bold, dark and light.
for (const theme of ["dark", "light"] as const) {
  test(`in ${theme}, a row's number and title are the body face at regular weight, and only its heading is bold`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: theme });
    await fakeLayouts(page, PLACE);
    await overview(page);
    const type = (sel: string) =>
      page.locator(sel).first().evaluate((el) => {
        const s = getComputedStyle(el);
        return { family: s.fontFamily, weight: Number(s.fontWeight), figures: s.fontVariantNumeric };
      });
    const count = await type(`[data-ov-board="${B}"] [data-ov-board-count]`);
    const title = await type(`[data-ov-board="${B}"] [data-ov-board-title]`);
    const heading = await type(`[data-ov-section] h3`);
    for (const t of [count, title]) {
      expect(t.family).not.toContain("Big Shoulders");
      expect(t.family).toContain("Helvetica");
      expect(t.weight).toBe(400);
    }
    expect(count.figures).toBe("tabular-nums");
    expect(heading.weight).toBeGreaterThanOrEqual(600);
  });
}
