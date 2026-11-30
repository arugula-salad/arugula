// Identity colors (Joy, #1679, Arugula #1685): a board wears one joy color,
// picked from its id, the same in the Overview's ledger, the Boards list and
// its desk, and two boards can differ. On the Overview's fixture
// (./overview-fixture.ts).
import { expect, test, type Locator } from "@playwright/test";
import { B, LATER, overview, P } from "./overview-fixture";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const fill = (l: Locator) => l.evaluate((e) => getComputedStyle(e).backgroundColor);

test("a board's chip is the same color in the ledger, the Boards list and its desk", async ({ page }) => {
  await overview(page);
  const ledger = page.locator(`[data-ov-board="${B}"] [data-id-chip]`);
  await expect(ledger).toBeVisible();
  const color = await fill(ledger);
  expect(color).not.toBe("rgba(0, 0, 0, 0)");
  // Launch and Later wear different colors (identity.ts's FNV-1a puts them on joy 4 and 2).
  expect(await fill(page.locator(`[data-ov-board="${LATER}"] [data-id-chip]`))).not.toBe(color);

  await page.goto(`/p/${P}/boards`);
  const listed = page.locator(`[data-board-item="${B}"] [data-id-chip]`);
  await expect(listed).toBeVisible({ timeout: 20_000 });
  expect(await fill(listed)).toBe(color);

  await page.goto(`/p/${P}/boards/${B}`);
  const desk = page.locator("[data-board-heading] [data-id-chip]");
  await expect(desk).toBeVisible({ timeout: 20_000 });
  expect(await fill(desk)).toBe(color);
  // The desk's is the bigger chip.
  expect((await desk.boundingBox())!.width).toBeGreaterThan((await listed.boundingBox())!.width);
});
