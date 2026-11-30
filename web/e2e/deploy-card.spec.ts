// Arugula #1629: a deploy's card on the kit: its state a mark and its
// words (no pill), a 2px edge while it waits for approval (no fill), its
// title at the title size, the plan's digest in mono with an icon to copy
// it, and folds with a chevron. On a fixture page with no platform
// (deploy-card-page.tsx).
import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

test("a deploy's card says its state with a mark and words, and waits with an edge", async ({ page }, info) => {
  const body = await fixturePage("./deploy-card-page.tsx");
  await page.route("**/deploy-card.html*", (r) => r.fulfill({ contentType: "text/html", body }));
  await page.setViewportSize({ width: 1280, height: 1100 });
  await page.goto("/deploy-card.html");
  const pending = page.locator("[data-deploy-card=dep_pending]");
  const applied = page.locator("[data-deploy-card=dep_applied]");
  const failed = page.locator("[data-deploy-card=dep_failed]");

  await expect(pending.locator('[data-deploy-state-chip] [data-kit="state"]')).toHaveText("◇Waiting for approval");
  await expect(applied.locator('[data-deploy-state-chip] [data-kit="state"]')).toHaveText("✓Applied");
  await expect(failed.locator("[data-deploy-state-chip] .k-state")).toHaveAttribute("data-state", "failing");
  await expect(page.locator(".chip")).toHaveCount(0);
  // The kit's card; waiting, an edge and no fill.
  await expect(pending).toHaveAttribute("data-kit", "surface");
  const look = (el: typeof pending) => el.evaluate((e) => ({ bg: getComputedStyle(e).backgroundColor, shadow: getComputedStyle(e).boxShadow }));
  const [p, a] = [await look(pending), await look(applied)];
  expect(p.bg).toBe(a.bg);
  expect(p.shadow).toMatch(/2px 0px 0px 0px inset/);
  expect(a.shadow).not.toMatch(/2px 0px 0px 0px inset/);
  await expect(pending.locator("h2")).toHaveCSS("font-size", await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--text-title").trim()));
  // Ids in mono, the digest copied by an icon.
  await expect(applied.locator("[data-deploy-plan]")).toHaveClass(/m-id/);
  await expect(applied.getByRole("button", { name: "Copy the plan's digest" })).toBeVisible();
  // Folds: the plan open where asked, the operation folded; a chevron turns.
  await expect(failed.locator("[data-deploy-plan-text]")).toHaveAttribute("open", "");
  const op = applied.locator("details.deploy-op").last();
  await op.locator("summary").click();
  await expect(op.locator("[data-deploy-op]")).toBeVisible();
  // The made-up hash: told not to approve, no passkey asked for.
  await expect(pending.locator("[data-deploy-mismatch]")).toBeVisible();

  const axe = async () => (await new AxeBuilder({ page }).include("main").withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"]).analyze()).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`);
  expect(await axe()).toEqual([]);
  await page.screenshot({ path: info.outputPath("deploy-card-dark.png"), fullPage: true });
  await page.evaluate(() => localStorage.setItem("arugula-appearance", JSON.stringify({ theme: "light", preset: "arugula", light: null, warmth: 0, depth: 0 })));
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-scheme", "light");
  await expect(pending).toBeVisible();
  expect(await axe()).toEqual([]);
  await page.screenshot({ path: info.outputPath("deploy-card-light.png"), fullPage: true });
});
