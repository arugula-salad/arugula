// The Overview as the chief of staff's canvas (One layout, P9, P10 and P12,
// Arugula #2475): Needs you is the canvas's first panel, under the title;
// the right column is the chief of staff's conversation alone (the panel,
// still `[data-overview] [data-kit=panel]`, where first run lands); the
// pane tabs are gone. `j` goes down Needs you and on into the boards, `↵`
// on a board opens it on its page and Esc comes back to the canvas, `↵` on
// an ask opens it where it lives, and `n` is the next ask.
import { expect, test, type Page } from "@playwright/test";
import { overview, P } from "./overview-fixture";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const canvas = (page: Page) => page.locator("[data-overview] [data-ov-main]");
const needs = (page: Page) => canvas(page).locator("[data-needs-list]");
const blur = (page: Page) => page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());

/** The reader's approval from the chief of staff, an Inbox item of the project's. */
const approval = (id: string, title: string, since: number) => ({
  id,
  kind: "approval",
  group: "decide",
  counts: true,
  for: "acct_a",
  title,
  from: { name: "Chief of staff · Arugula" },
  subject: { type: "proposal", id, url: `/p/${P}/chat`, project: P, room: "room_staff", seq: 3 },
  answer: { via: "card", options: ["Start", "Not now"] },
  since,
});
const ASKS = [approval("prp_one", "Start a worker on #12?", Date.now() - 9 * 60_000), approval("prp_two", "Start a worker on #14?", Date.now() - 4 * 60_000)];

test("Needs you is the canvas's first panel, under the title; the right column is the chief of staff alone; no pane tabs", async ({ page }, info) => {
  await page.addInitScript((items) => void ((window as unknown as { __inbox?: unknown[] }).__inbox = items), ASKS);
  await overview(page);
  await expect(needs(page).locator("[data-need-item]")).toHaveCount(2);
  // In the canvas, right under the title, before the boards.
  const order = await canvas(page).evaluate((m) => [...m.querySelectorAll("[data-ov-title], [data-needs-list], [data-ov-boards-pane]")].map((x) => (x.hasAttribute("data-ov-title") ? "title" : x.hasAttribute("data-needs-list") ? "needs" : "boards")));
  expect(order).toEqual(["title", "needs", "boards"]);
  // The right column: the panel, nothing over it, only the chief of staff's tab.
  const side = page.locator("[data-overview] [data-ov-side]");
  await expect(side.locator("[data-needs-list]")).toHaveCount(0);
  await expect(page.locator("[data-overview] [data-kit=panel]")).toHaveCount(1);
  await expect(side.locator("[data-kit=panel]")).toBeVisible();
  await expect(side.locator("[data-tab]")).toHaveCount(1);
  expect(Math.round((await side.boundingBox())!.width)).toBe(420);
  // No tab strip, no number keys, no Needs-you divider.
  await expect(page.locator("[data-ov-tabs], [data-place-tabs]")).toHaveCount(0);
  await expect(page.locator("[data-overview] .k-tree-divider[data-above-divider], [data-needs-fold]")).toHaveCount(0);
  // The keybar under both.
  await expect(page.locator("[data-overview] > [data-keybar]")).toBeVisible();
  await page.screenshot({ path: info.outputPath("overview-canvas.png") });
});

test("j and k go down Needs you and on into the boards; ↵ on a board opens its board, and Esc comes back to the canvas", async ({ page }) => {
  await page.addInitScript((items) => void ((window as unknown as { __inbox?: unknown[] }).__inbox = items), ASKS);
  await overview(page);
  await expect(needs(page).locator("[data-need-item]")).toHaveCount(2);
  await blur(page);
  await page.keyboard.press("j");
  await expect(page.locator('[data-need-item="prp_one"] > .k-row-line')).toBeFocused();
  await page.keyboard.press("j");
  await expect(page.locator('[data-need-item="prp_two"] > .k-row-line')).toBeFocused();
  // Past the last ask: the first board.
  await page.keyboard.press("j");
  const first = page.locator("[data-ov-ledger] .ov-row[tabindex]").first();
  await expect(first).toBeFocused();
  // k from the first board: back up to the last ask.
  await page.keyboard.press("k");
  await expect(page.locator('[data-need-item="prp_two"] > .k-row-line')).toBeFocused();
  await page.keyboard.press("j");
  await expect(first).toBeFocused();
  const id = await first.getAttribute("data-ov-board");
  // Space opens it in place; ↵ opens its board.
  await page.keyboard.press(" ");
  await expect(first).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(new RegExp(`/boards?/${id}`));
  await expect(page.locator("[data-overview]")).toHaveCount(0);
  await blur(page);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-overview] [data-ov-main]")).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*$`));
});

test("n is the next ask, round to the first", async ({ page }) => {
  await page.addInitScript((items) => void ((window as unknown as { __inbox?: unknown[] }).__inbox = items), ASKS);
  await overview(page);
  await expect(needs(page).locator("[data-need-item]")).toHaveCount(2);
  await blur(page);
  await page.keyboard.press("n");
  await expect(page.locator('[data-need-item="prp_one"] > .k-row-line')).toBeFocused();
  await page.keyboard.press("n");
  await expect(page.locator('[data-need-item="prp_two"] > .k-row-line')).toBeFocused();
  await page.keyboard.press("n");
  await expect(page.locator('[data-need-item="prp_one"] > .k-row-line')).toBeFocused();
  await expect(page.locator('[data-overview] [data-chip="work.need"]')).toContainText("next ask");
});

test("↵ on an ask opens it where it lives, and Esc comes back to the canvas", async ({ page }) => {
  await page.addInitScript((items) => void ((window as unknown as { __inbox?: unknown[] }).__inbox = items), ASKS);
  await overview(page);
  await expect(needs(page).locator("[data-need-item]")).toHaveCount(2);
  await blur(page);
  await page.keyboard.press("j");
  await expect(page.locator('[data-need-item="prp_one"] > .k-row-line')).toBeFocused();
  await page.keyboard.press("Enter");
  // An approval lives in the staff room, at its card.
  await expect(page).toHaveURL(/\/chat/);
  await expect(page.locator("[data-overview]")).toHaveCount(0);
  await blur(page);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-overview] [data-ov-main]")).toBeVisible();
});
