// Identity colors (Joy, #1679, Arugula #1685): a board wears one joy color,
// picked from its id (kit/identity.ts), the same in the Overview's ledger
// and the Boards list (and its desk: board-desk.spec.ts), and two boards
// can differ. On the Overview's fixture (./overview-fixture.ts).
import { expect, test, type Locator, type Page } from "@playwright/test";
import { identityOf } from "../src/shared/kit/identity";
import { B, LATER, overview, P } from "./overview-fixture";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const fill = (l: Locator) => l.evaluate((e) => getComputedStyle(e).backgroundColor);
/** The joy color `id` wears, as the page paints it. */
const joyOf = (page: Page, id: string) =>
  page.evaluate((n) => {
    const probe = document.createElement("i");
    probe.style.background = `var(--joy-${n})`;
    document.body.append(probe);
    const c = getComputedStyle(probe).backgroundColor;
    probe.remove();
    return c;
  }, identityOf(id));

test("a board's chip wears its id's joy color in the ledger and the Boards list, and another board's differs", async ({ page }) => {
  test.setTimeout(90_000);
  await overview(page);
  const color = await joyOf(page, B);
  const ledger = page.locator(`[data-ov-board="${B}"] [data-id-chip]`);
  await expect(ledger).toBeVisible();
  expect(await fill(ledger)).toBe(color);
  // Launch and Later wear different colors (joy 4 and 2).
  expect(await fill(page.locator(`[data-ov-board="${LATER}"] [data-id-chip]`))).not.toBe(color);

  await page.goto(`/p/${P}/boards`);
  const listed = page.locator(`[data-board-item="${B}"] [data-id-chip]`);
  await expect(listed).toBeVisible({ timeout: 20_000 });
  expect(await fill(listed)).toBe(color);
});

test("each place in the rail wears its hue, and the current place sits on a tile of it (#1686)", async ({ page }) => {
  test.setTimeout(90_000);
  await overview(page);
  const paint = (css: string) =>
    page.evaluate((css) => {
      const probe = document.createElement("i");
      probe.style.background = css;
      document.body.append(probe);
      const c = getComputedStyle(probe).backgroundColor;
      probe.remove();
      return c;
    }, css);
  const here = page.locator("[data-rail] [data-open-overview]");
  await expect(here).toHaveAttribute("aria-current", "page");
  // The Overview is joy-2: its icon, and its tile 22% of it over the rail.
  const icon = here.locator(".k-rail-icon");
  expect(await icon.evaluate((e) => getComputedStyle(e).color)).toBe(await paint("var(--joy-2)"));
  expect(await fill(icon)).toBe(await paint("color-mix(in srgb, var(--joy-2) 22%, var(--canvas))"));
  // Boards is joy-1, and not current: no tile.
  const boards = page.locator("[data-rail] [data-open-boards] .k-rail-icon");
  expect(await boards.evaluate((e) => getComputedStyle(e).color)).toBe(await paint("var(--joy-1)"));
  expect(await fill(boards)).toBe("rgba(0, 0, 0, 0)");
});

test("the page's root says which place you're in, and its hue, as you move (#1687)", async ({ page }) => {
  test.setTimeout(90_000);
  await overview(page);
  const root = page.locator("html");
  const hue = () => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--place").trim());
  const joy = (n: number) => page.evaluate((n) => getComputedStyle(document.documentElement).getPropertyValue(`--joy-${n}`).trim(), n);
  await expect(root).toHaveAttribute("data-place", "overview");
  expect(await hue()).toBe(await joy(2));
  await page.locator("[data-rail] [data-open-boards]").click();
  await expect(root).toHaveAttribute("data-place", "boards");
  expect(await hue()).toBe(await joy(1));
  // The title's wash is on, in the place's hue.
  await page.locator("[data-rail] [data-open-overview]").click();
  await expect(root).toHaveAttribute("data-place", "overview");
  await expect(page.locator("[data-ov-title]")).toHaveCSS("background-image", /radial-gradient/);
  // Its words sit inside the wash, not flush against its edges (#1716).
  await expect(page.locator("[data-ov-title]")).toHaveCSS("padding", "14px 16px");
});
