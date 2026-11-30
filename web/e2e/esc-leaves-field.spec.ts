// Esc leaves a field (Arugula #1615): typed into the chat composer, Esc
// steps out of the box with the draft kept and the keys on the room, so `g a`
// works without a click. An open mention list closes first; a sheet's field
// closes the sheet as before. On the chat fixture page (chat-page.tsx).
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const GENERAL = "ch_00000001";
const AGENTS = "ob_00000001";

async function open(page: Page, path: string) {
  const body = await fixturePage("./chat-page.tsx", { appLast: true });
  await page.route(/\/p\/prj_aaaa0002/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(path);
}

test.use({ viewport: { width: 1440, height: 900 } });

test("type in the composer, Esc, then `g a` goes to #agents; the draft stays", async ({ page }) => {
  await open(page, `/p/${P}/chat/${GENERAL}`);
  const room = page.locator(`[data-room-view="${GENERAL}"]`);
  const box = room.getByRole("textbox", { name: "Message #general" });
  await box.click();
  await box.pressSequentially("half a thought");
  await page.keyboard.press("Escape");
  await expect(box).not.toBeFocused();
  await expect(box).toHaveValue("half a thought");
  // The keys are the room's, not the top of the page's.
  expect(await page.evaluate((id) => !!document.activeElement?.closest(`[data-room-view="${id}"]`), GENERAL)).toBe(true);
  await page.keyboard.press("g");
  await page.keyboard.press("a");
  await expect(page.locator(`[data-room-view="${AGENTS}"]`)).toBeVisible();
});

test("an open mention list closes on the first Esc; the second leaves the box", async ({ page }) => {
  await open(page, `/p/${P}/chat/${GENERAL}`);
  const box = page.locator(`[data-room-view="${GENERAL}"]`).getByRole("textbox", { name: "Message #general" });
  await box.click();
  await box.pressSequentially("hi @");
  const list = page.getByRole("listbox", { name: "People to mention" });
  await expect(list).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(list).toHaveCount(0);
  await expect(box).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(box).not.toBeFocused();
  await expect(box).toHaveValue("hi @");
  // Writing again opens the list again.
  await box.click();
  await box.press("End");
  await box.pressSequentially("a");
  await expect(list).toBeVisible();
});

test("a field in a sheet: Esc closes the sheet, as before; `?` lists Leave the field", async ({ page }) => {
  await open(page, `/p/${P}/chat/${GENERAL}`);
  await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
  await page.keyboard.press("Control+Shift+k");
  const goto = page.locator("[data-goto]");
  await expect(goto).toBeVisible();
  await page.keyboard.type("doc");
  await page.keyboard.press("Escape");
  await expect(goto).toHaveCount(0);

  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("?");
  await expect(page.locator('[data-keys-sheet] [data-binding="field.leave"]')).toContainText("Leave the field");
});
