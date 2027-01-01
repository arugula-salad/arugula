// First run v2's walkthrough (Arugula #2453), on the app's frame
// (app-frame-page.tsx) over the suite's daemon, with the reader's one
// project a personal one. With the switch on (#2448's, the desktop app's
// `__arugulaApp.firstRunV2`, faked here as control-dropped.spec.ts fakes the
// app) and the first conversation already moved into the panel (#2451's
// `firstrun.v2.handed`), the full app opens with a card an area, pointing
// at each; Skip or Done keeps `firstrun.v2.walked`, and a reload shows none.
// With the switch off there's no card.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";
import { P, serve } from "./overview-fixture";

test.use({ viewport: { width: 1440, height: 900 } });

/** The app at the reader's personal project, the switch `on` or off, the
 * first conversation handed over to the panel. */
async function open(page: Page, on: boolean) {
  await reset(page);
  await serve(page);
  const body = await fixturePage("./app-frame-page.tsx", { appLast: true });
  await page.route(new RegExp(`/p/${P}`), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.addInitScript(
    ({ P, on }) => {
      const w = window as unknown as { __projectList: unknown[]; __inbox: unknown[] };
      w.__projectList = [{ id: P, name: "Default", owner: { kind: "personal" }, team: null }];
      w.__inbox = [];
      // Once only, so a reload reads what the page kept.
      if (!sessionStorage.getItem("walk-seeded")) {
        sessionStorage.setItem("walk-seeded", "1");
        localStorage.setItem("arugula.seen", JSON.stringify({ "firstrun.v2.handed": 1 }));
      }
      if (on) Object.assign(window, { __arugulaApp: { name: "Arugula app on test-mac", signedIn: true, firstRunV2: true } });
    },
    { P, on },
  );
  await page.goto(`/p/${P}`);
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator("[data-rail]")).toBeVisible();
}

const card = (page: Page) => page.locator("[data-walkthrough]");
const walked = (page: Page) => page.evaluate(() => JSON.parse(localStorage.getItem("arugula.seen") ?? "{}")["firstrun.v2.walked"] ?? null);

test("switch on: after the move, a card an area, each pointing at its place, then Done, and never again (Arugula #2453)", async ({ page }) => {
  await open(page, true);
  await expect(card(page)).toHaveAttribute("data-walkthrough", "overview", { timeout: 10_000 });
  const of = Number((await card(page).locator("[data-walk-count]").textContent())!.split(" of ")[1]);
  expect(of).toBeGreaterThanOrEqual(5);
  // It points: the area it names is ringed, and the card sits beside it.
  await expect(page.locator("[data-rail] [data-open-overview][data-walk-here]")).toHaveCount(1);
  await expect(card(page)).toHaveAttribute("data-walk-pointed", "");
  // The app stays usable under it: nothing dims, nothing's inert.
  await expect(page.locator("[inert]")).toHaveCount(0);

  const seenKeys: string[] = [];
  for (let i = 1; i <= of; i++) {
    await expect(card(page).locator("[data-walk-count]")).toHaveText(`${i} of ${of}`);
    seenKeys.push((await card(page).getAttribute("data-walkthrough"))!);
    await card(page).locator("[data-walk-next]").click();
  }
  expect(seenKeys).toEqual(expect.arrayContaining(["overview", "boards", "machines", "phone"]));
  expect(seenKeys.at(-1)).toBe("phone");
  await expect(card(page)).toHaveCount(0);
  await expect(page.locator("[data-walk-here]")).toHaveCount(0);
  expect(await walked(page)).not.toBeNull();

  await page.reload();
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await page.waitForTimeout(2000);
  await expect(card(page)).toHaveCount(0);
});

test("switch on: Skip ends it at once, for good (Arugula #2453)", async ({ page }) => {
  await open(page, true);
  await expect(card(page)).toBeVisible({ timeout: 10_000 });
  await card(page).locator("[data-walk-next]").click();
  await card(page).locator("[data-walk-skip]").click();
  await expect(card(page)).toHaveCount(0);
  expect(await walked(page)).not.toBeNull();

  await page.reload();
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await page.waitForTimeout(2000);
  await expect(card(page)).toHaveCount(0);
});

test("switch on, the first conversation not moved yet: no walkthrough (Arugula #2453)", async ({ page }) => {
  await page.addInitScript(() => {
    if (!sessionStorage.getItem("walk-unhanded")) {
      sessionStorage.setItem("walk-unhanded", "1");
      sessionStorage.setItem("walk-seeded", "1");
      localStorage.setItem("arugula.seen", "{}");
    }
  });
  await open(page, true);
  await page.waitForTimeout(2000);
  await expect(card(page)).toHaveCount(0);
});

test("switch off: no walkthrough (Arugula #2453)", async ({ page }) => {
  await open(page, false);
  await page.waitForTimeout(2000);
  await expect(card(page)).toHaveCount(0);
  await expect(page.locator("[data-walk-here]")).toHaveCount(0);
  expect(await walked(page)).toBeNull();
});
