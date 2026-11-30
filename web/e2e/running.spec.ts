// Running (Lift 6a, design lift §3.9, Arugula #1483; #1626): the top bar's
// "N running" opens one drawer at the right: the project's red branches on
// top, then the page's machines (here the suite's daemon) as Machines'
// cards, stacked, then its CI runs, then a way to Machines. A row opens
// what it is and the drawer shuts. No key of its own until #1534's list.
// On a phone, which has no "N running" yet (#1612), `?running` opens it as
// a sheet along the bottom (Arugula #1620). On the app's frame fixture.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { inProject, panes, reset } from "./helpers";

const P = "prj_aaaa0002";
const B = "brd_0123456789abcdef0123456789abcdef";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const VIEW = {
  board: { id: B, project: P, title: "Launch", created_by: "acct_a", created_at: 1, updated_at: 1, goal: "", done_note: "", closed_by: "", progress: { done: 0, total: 0, proven: 0, review: 0, doing: 0 } },
  zones: [{ id: "lane_doing", rev: 1, title: "Doing", kind: "lane", rows: [] }],
  groups: [],
  docs: [],
};

/** A pane on the suite's daemon (its session in the project, `inP`), then the board in the app. */
async function openBoard(page: Page, inP = false): Promise<number> {
  await reset(page);
  const [pane] = await panes(page);
  if (inP) await inProject(page, P, "Arugula");
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(new RegExp(`/p/${P}`), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.route(new RegExp(`/api/boards/${B}$`), (r) => r.fulfill({ json: VIEW }));
  await page.route(`**/api/projects/${P}/ci-alerts`, (r) => r.fulfill({ json: { project: P, on: true, url: "", people: [], assign: false, key_made_by: null, key_made_at: null, last_event_at: null, open: [{ branch: "main", issue: "iss_red", number: 77, opened_at: Date.now() - 3 * 3_600_000 - 60_000 }] } }));
  await page.route(`**/api/projects/${P}/runs?*`, (r) => r.fulfill({ json: { project: P, runs: [{ id: "run_ci1", project: P, workspace: null, trigger: "push", source: {}, op: "", op_hash: "", daemon: "", state: "running", started_by: "acct_a", started_by_agent: null, grant: null, last_seq: 0, created_at: Date.now() - 120_000, started_at: Date.now() - 120_000, ended_at: null, exit_code: null, pane: null }] } }));
  await page.route(`**/api/layouts/${encodeURIComponent(`board:${B}`)}`, (r) => r.fulfill({ status: 404, json: { error: "not here" } }));
  await page.goto(`/p/${P}/boards/${B}`);
  return pane;
}

test("N running in the top bar opens the drawer at the right: alerts first, Machines' cards stacked, then CI runs and All machines; Esc closes it", async ({ page }, info) => {
  await openBoard(page);
  const open = page.locator("[data-open-running]");
  await expect(open).toBeVisible();
  await expect(open).toContainText("running");
  await open.click();
  const drawer = page.getByRole("dialog", { name: "Running" });
  await expect(drawer.locator("[data-kit=sheet]")).toBeVisible();
  // A side sheet: the window's right edge, its height.
  const box = (await drawer.locator("[data-kit=sheet]").boundingBox())!;
  expect(Math.round(box.x + box.width)).toBe(1440);
  await expect(drawer.locator('[data-running-alert="main"]')).toContainText("main has been red for 3 hours");
  // The machine as Machines draws it: its card, its sessions as rows (#1626).
  const card = drawer.locator("[data-machines-group]").first();
  await expect(card.locator("[data-machines-machine-link]")).toBeVisible();
  await expect(card.locator("[data-machines-session]").first()).toBeVisible();
  await expect(drawer.locator('[data-running-row="run_ci1"]')).toContainText("ci run");
  // The alerts come before the machines, the runs after, All machines last.
  const order = await drawer.locator("[data-running-alerts], [data-machines-group], [data-running-runs], [data-running-machines]").evaluateAll((els) => els.map((e) => (e.hasAttribute("data-running-alerts") ? "alerts" : e.hasAttribute("data-running-runs") ? "runs" : e.hasAttribute("data-running-machines") ? "machines" : "card")));
  expect(order[0]).toBe("alerts");
  expect(order[1]).toBe("card");
  expect(order.slice(-2)).toEqual(["runs", "machines"]);
  // Cards stack: each under the one before, as wide as the drawer.
  const cards = await drawer.locator("[data-machines-group]").evaluateAll((els) => els.map((e) => e.getBoundingClientRect().x));
  expect(new Set(cards).size).toBe(1);
  const axe = await new AxeBuilder({ page }).include("[data-kit=sheet]").analyze();
  expect(axe.violations).toEqual([]);
  await page.screenshot({ path: info.outputPath("running-drawer.png") });
  await page.keyboard.press("Escape");
  await expect(drawer).toHaveCount(0);
  await expect(open).toBeFocused();
});

test("a session's row opens its pane and the drawer shuts; All machines goes to Machines; no key of its own", async ({ page }) => {
  await openBoard(page);
  await page.locator("[data-open-running]").click();
  const drawer = page.getByRole("dialog", { name: "Running" });
  await drawer.locator(`[data-machines-session-link]`).first().click();
  await expect(drawer).toHaveCount(0);
  await expect(page).toHaveURL(/\/machines\/.*\d+|pane=\d+/);
  await page.goBack();
  await page.locator("[data-open-running]").click();
  await page.getByRole("dialog", { name: "Running" }).locator("[data-running-machines]").click();
  await expect(page.getByRole("dialog", { name: "Running" })).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
  // No key of its own (#1534): nothing is bound for it.
  const ids = await page.evaluate(() => (window as unknown as { __arugulaKeys(): string[] }).__arugulaKeys());
  expect(ids.filter((k) => /running/.test(k))).toEqual([]);
});

// Arugula #1620: a phone's bar has no "N running", but its address (the
// Overview's Running line, the Runs list's old one) opens the drawer as a
// sheet along the bottom, upright and on its side, clear of the top bar;
// its × closes it and takes `?running` off the address.
for (const [width, height] of [
  [390, 844],
  [844, 390],
] as const) {
  test.describe(`on a phone at ${width}×${height}`, () => {
    test.use({ viewport: { width, height }, isMobile: true, hasTouch: true });

    test("?running opens Running as a sheet along the bottom, and its × closes it", async ({ page }, info) => {
      await openBoard(page, true);
      await page.goto(`/p/${P}/machines?running`);
      const drawer = page.getByRole("dialog", { name: "Running" });
      const sheet = drawer.locator("[data-kit=sheet]");
      await expect(sheet).toBeVisible();
      await expect(drawer.locator("[data-machines-group] [data-machines-session]").first()).toBeVisible();
      await expect(drawer.locator('[data-running-row="run_ci1"]')).toBeVisible();
      // No opener in the bar: its way in is #1612's.
      await expect(page.locator("[data-open-running]")).toHaveCount(0);
      // Along the bottom, the screen's width, below the top bar.
      const box = (await sheet.boundingBox())!;
      expect(Math.round(box.x)).toBe(0);
      expect(Math.round(box.width)).toBe(width);
      expect(Math.round(box.y + box.height)).toBe(height);
      const bar = (await page.locator("[data-platform-bar]").boundingBox())!;
      expect(box.y).toBeGreaterThanOrEqual(bar.y + bar.height - 1);
      await page.screenshot({ path: info.outputPath(`running-phone-${width}.png`) });
      // A finger's ×, at least the 24px target.
      const close = drawer.locator("[data-running-close]");
      const x = (await close.boundingBox())!;
      expect(Math.min(x.width, x.height)).toBeGreaterThanOrEqual(24);
      await close.tap();
      await expect(drawer).toHaveCount(0);
      await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
      // Its entry went with it (#1609): one Back leaves Machines.
      await page.goBack();
      await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/${B}[^/]*$`));
    });

    // Arugula #1609: Back closes the sheet before it leaves the page.
    test("Back closes Running and takes ?running off; Back again leaves Machines", async ({ page }) => {
      await openBoard(page, true);
      await page.goto(`/p/${P}/machines?running`);
      const drawer = page.getByRole("dialog", { name: "Running" });
      await expect(drawer.locator("[data-kit=sheet]")).toBeVisible();
      // Drawn: its entry goes on a frame after it opens (#1638).
      await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
      await page.goBack();
      await expect(drawer).toHaveCount(0);
      await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
      await page.goBack();
      await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/${B}[^/]*$`));
    });
  });
}
