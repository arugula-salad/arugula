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
