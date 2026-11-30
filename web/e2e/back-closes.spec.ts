// Arugula #1609: on a phone, Back closes what is open over the page (the
// account menu, a sheet on a phone; Go to…; a thread opened in place in a
// room's pane) and leaves the address as it was; only the next Back leaves
// the page. One closed by hand (Escape, a tap) takes its entry with it, so
// one Back leaves the page then. Running's sheet is running.spec.ts's. On
// the chat page's fixture (the platform page over a fake control), upright
// and on its side, with touch.
import { expect, test, type Locator, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const PI = "brd_00000000000000000000000000000003";
const AGENTS = "ob_00000001";
const BOARD = new RegExp(`/p/${P}[^/]*/boards/${PI}[^/]*$`);
const DOCS = new RegExp(`/p/${P}[^/]*/docs$`);

/** Docs, then the board: Back from the board goes to Docs. */
async function open(page: Page) {
  const body = await fixturePage("./chat-page.tsx");
  await page.route(/\/p\/prj_aaaa0002/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${P}/docs`);
  await expect(page.locator("main h1")).toHaveText("Docs");
  await page.goto(`/p/${P}/boards/${PI}`);
  await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
}

/** Back closes `shown`, the address stays; Back again leaves the board. */
async function backCloses(page: Page, shown: Locator) {
  await page.goBack();
  await expect(shown).toHaveCount(0);
  await expect(page).toHaveURL(BOARD);
  await page.goBack();
  await expect(page).toHaveURL(DOCS);
}

const accountMenu = async (page: Page) => {
  await page.locator("[data-platform-bar] [data-account-menu]").tap();
  const menu = page.getByRole("menu");
  await expect(menu).toBeVisible();
  return menu;
};

const goTo = async (page: Page) => {
  await page.locator("[data-platform-bar] [data-phone-goto]").tap();
  const dialog = page.getByRole("dialog", { name: "Go to…" });
  await expect(dialog).toBeVisible();
  return dialog;
};

for (const [width, height] of [
  [390, 844],
  [844, 390],
] as const) {
  test.describe(`on a phone at ${width}×${height}`, () => {
    test.use({ viewport: { width, height }, isMobile: true, hasTouch: true });

    test("Back closes the account menu, then leaves the page", async ({ page }) => {
      await open(page);
      await backCloses(page, await accountMenu(page));
    });

    test("Back closes Go to…, then leaves the page", async ({ page }) => {
      await open(page);
      await backCloses(page, await goTo(page));
    });

    test("Escape closes Go to… and takes its entry: one Back leaves the page", async ({ page }) => {
      await open(page);
      const dialog = await goTo(page);
      await page.keyboard.press("Escape");
      await expect(dialog).toHaveCount(0);
      await expect(page).toHaveURL(BOARD);
      await page.goBack();
      await expect(page).toHaveURL(DOCS);
    });

    test("Back closes a thread opened in place in #agents' pane, then leaves the page", async ({ page }) => {
      await open(page);
      await page.keyboard.press("g");
      await page.keyboard.press("a");
      const pane = page.locator(`[data-room-pane="${AGENTS}"]`);
      await expect(pane).toBeVisible();
      const view = pane.locator(`[data-room-view="${AGENTS}"]`);
      const footer = view.locator("[data-thread-footer]").first();
      await footer.tap();
      const thread = pane.locator("[data-thread-panel]");
      await expect(thread).toBeVisible();
      await backCloses(page, thread);
    });
  });
}
