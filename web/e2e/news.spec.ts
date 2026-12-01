// News (Joy, #1690, shared/kit/news.ts): an ask that comes into Needs you
// slides in and its tick pulses; a mark turning failing nudges; a count
// going up bumps, and going down doesn't; with Motion off none of it plays.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { overview, P, say } from "./overview-fixture";

test.use({ permissions: ["local-network-access"] });

const ask = (id: string) => ({
  id,
  kind: "approval",
  group: "decide",
  counts: true,
  title: `Start a worker on ${id}?`,
  from: { name: "Chief of staff · Arugula" },
  subject: { type: "proposal", id, url: `/p/${P}/chat`, project: P },
  since: Date.now() - 60_000,
  answer: { via: "card", options: ["Start", "Not now"] },
});

const names = (page: Page, sel: string) => page.locator(sel).first().evaluate((e) => e.getAnimations({ subtree: true }).map((a) => (a as CSSAnimation).animationName));
const fx = (page: Page, s: Record<string, unknown>) => page.evaluate((s) => (window as unknown as { __fx: { set(s: unknown): void } }).__fx.set(s), s);

async function news(page: Page, motion: boolean) {
  const body = await fixturePage("./news-page.tsx", { appLast: true });
  await page.route("**/news.html*", (r) => r.fulfill({ contentType: "text/html", body }));
  await page.addInitScript((motion) => localStorage.setItem("arugula-appearance", JSON.stringify({ theme: "dark", preset: "lagoon", light: null, warmth: 0.5, depth: 0, motion })), motion);
  await page.goto("/news.html");
  await expect(page.locator(".k-state")).toBeVisible();
}

test("an ask that comes in slides in and its tick pulses; the first read doesn't", async ({ page }) => {
  await overview(page);
  await say(page, [ask("prp_a")]);
  const first = page.locator('[data-need-item="prp_a"]');
  await expect(first).toBeVisible({ timeout: 15_000 });
  await expect(first).not.toHaveAttribute("data-arrive");
  await say(page, [ask("prp_a"), ask("prp_b")]);
  const next = page.locator('[data-need-item="prp_b"]');
  await expect(next).toHaveAttribute("data-arrive", "");
  expect(await names(page, '[data-need-item="prp_b"]')).toEqual(expect.arrayContaining(["k-arrive", "k-pulse"]));
  await expect(first).not.toHaveAttribute("data-arrive");
  await expect(next).not.toHaveAttribute("data-arrive", { timeout: 2000 });
});

test("a mark turning failing nudges; a count going up bumps, going down doesn't", async ({ page }) => {
  await news(page, true);
  const mark = page.locator(".k-state");
  const count = page.locator(".count");
  await expect(mark).not.toHaveAttribute("data-nudge");
  await fx(page, { state: "failing" });
  await expect(mark).toHaveAttribute("data-nudge", "");
  expect(await names(page, ".k-state")).toContain("k-nudge");
  await fx(page, { n: 3 });
  await expect(count).toHaveAttribute("data-bump", "");
  await expect(count).not.toHaveAttribute("data-bump", { timeout: 2000 });
  await fx(page, { n: 2 });
  await page.waitForTimeout(100);
  await expect(count).not.toHaveAttribute("data-bump");
});

test("with Motion off, none of it plays", async ({ page }) => {
  await news(page, false);
  await expect(page.locator("html")).toHaveAttribute("data-motion", "off");
  await fx(page, { state: "failing", n: 4 });
  await page.waitForTimeout(100);
  await expect(page.locator("[data-nudge], [data-bump]")).toHaveCount(0);
  await expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);
});
