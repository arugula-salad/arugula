// Joy's empty shapes (#1689): Needs you at zero shows three shapes beside
// "Nothing needs you.", hidden from assistive tech, with no other words;
// they settle in once, and with Motion off they're simply there.
import { expect, test } from "@playwright/test";
import { overview } from "./overview-fixture";

test.use({ permissions: ["local-network-access"] });

test("Needs you at zero shows the shapes, aria-hidden, and only its words", async ({ page }) => {
  await overview(page);
  const none = page.locator("[data-needs-list] [data-needs-none]").first();
  await expect(none).toBeVisible({ timeout: 15_000 });
  const shapes = none.locator("[data-joy-shapes]");
  await expect(shapes).toHaveAttribute("aria-hidden", "true");
  await expect(shapes).toHaveText("");
  await expect(none).toHaveText("Nothing needs you.");
  expect(await shapes.evaluate((s) => [(s as HTMLElement).offsetWidth, (s as HTMLElement).offsetHeight])).toEqual([52, 44]);
  // The circles in joy-1 and joy-5, the square in joy-3, as the Look paints them.
  const drawn = await shapes.evaluate((s) => ({ circles: getComputedStyle(s).backgroundImage, square: getComputedStyle(s, "::after").backgroundColor }));
  const [one, three, five] = await page.evaluate(() =>
    [1, 3, 5].map((n) => {
      const probe = document.createElement("i");
      probe.style.background = `var(--joy-${n})`;
      document.body.append(probe);
      const c = getComputedStyle(probe).backgroundColor;
      probe.remove();
      return c;
    }),
  );
  expect(drawn.circles).toContain(one);
  expect(drawn.circles).toContain(five);
  expect(drawn.square).toBe(three);
});

test("with Motion off, the shapes are there and nothing settles", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("arugula-appearance", JSON.stringify({ theme: "dark", preset: "lagoon", light: null, warmth: 0.5, depth: 0, motion: false })));
  await overview(page);
  const shapes = page.locator("[data-needs-list] [data-needs-none] [data-joy-shapes]").first();
  await expect(shapes).toBeVisible({ timeout: 15_000 });
  await expect.poll(() => shapes.evaluate((s) => s.getAnimations().length)).toBe(0);
  await expect(shapes).toHaveCSS("opacity", "1");
});
