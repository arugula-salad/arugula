// Arugula #1549: a long press on a message opens its menu only while the
// finger stays still. A drag over the messages scrolls and opens nothing, at
// the bottom of the list too, where it scrolls nothing; the menu shuts on a
// tap outside it, Escape and Back, and Back leaves the room where it was;
// lifting the finger leaves it open (Arugula #1631). On
// the chat-scroll fixture (the shared message list, no daemon behind it), at
// 390×844 with touch, in Chrome: the drags are real touches over CDP, so the
// browser scrolls (and cancels the pointer) as it does under a finger.
import { expect, test, type CDPSession, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { pixel7 } from "./phones";

test.use({ ...pixel7, viewport: { width: 390, height: 844 } });

const ROOM = "ch_aaaa0001";
const list = (page: Page) => page.locator(".thread-list");
const menu = (page: Page) => page.locator("[data-msg-menu]");
const scrollTop = (page: Page) => list(page).evaluate((el) => el.scrollTop);

async function open(page: Page) {
  const body = await fixturePage("./chat-scroll-page.tsx");
  await page.route("**/chat-scroll.html*", (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/chat-scroll.html");
  await page.locator(`[data-pick="${ROOM}"]`).click();
  await expect(page.locator(`[data-room="${ROOM}"]`)).toBeVisible();
  await expect(page.locator("[data-msg]").first()).toBeVisible();
  // At the bottom, and still.
  await expect.poll(() => list(page).evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight)).toBeLessThan(2);
  return page.context().newCDPSession(page);
}

/** Where a finger can rest on a message: over its text, clear of links and buttons. */
async function onMessage(page: Page) {
  const text = page.locator("[data-msg] .msg-body p").last();
  const box = (await text.boundingBox())!;
  return { x: Math.round(box.x + 20), y: Math.round(box.y + box.height / 2) };
}

const touch = (cdp: CDPSession, type: string, at?: { x: number; y: number }) =>
  cdp.send("Input.dispatchTouchEvent", { type, touchPoints: at ? [{ ...at, id: 1 }] : [] });

/** A finger down at `from`, dragged `dy` in steps, then held there past a long press before it lifts. */
async function drag(page: Page, cdp: CDPSession, from: { x: number; y: number }, dy: number) {
  const steps = 10;
  await touch(cdp, "touchStart", from);
  // A live room draws its messages again while the finger is down: the press outlasts that.
  await page.evaluate(() => window.__fx.live());
  for (let i = 1; i <= steps; i++) {
    await touch(cdp, "touchMove", { x: from.x, y: from.y + (dy * i) / steps });
    await page.waitForTimeout(16);
  }
  await page.waitForTimeout(700);
  await expect(menu(page)).toHaveCount(0);
  await touch(cdp, "touchEnd");
}

/** A still press opens the sheet; the finger lifts over it, and it stays
 * (Arugula #1631): the lift's click doesn't choose the row under it. */
async function press(page: Page, cdp: CDPSession) {
  const at = await onMessage(page);
  await touch(cdp, "touchStart", at);
  await page.waitForTimeout(500);
  await expect(menu(page)).toBeVisible();
  await touch(cdp, "touchEnd");
  await page.waitForTimeout(300);
  await expect(menu(page)).toBeVisible();
}

test("a drag over the messages scrolls and opens no menu", async ({ page }) => {
  const cdp = await open(page);
  const before = await scrollTop(page);
  // The finger goes down the screen: the list scrolls up, toward older messages.
  await drag(page, cdp, await onMessage(page), 300);
  expect(await scrollTop(page)).toBeLessThan(before - 50);
  await expect(menu(page)).toHaveCount(0);
});

test("at the bottom of the list, a drag that scrolls nothing opens no menu either", async ({ page }) => {
  const cdp = await open(page);
  const before = await scrollTop(page);
  // Toward newer messages, past the newest: nothing scrolls, and still no press.
  await drag(page, cdp, { x: 150, y: 300 }, -200);
  expect(Math.abs((await scrollTop(page)) - before)).toBeLessThan(2);
  await expect(menu(page)).toHaveCount(0);
});

test("a finger that drifts within a few pixels is still a press", async ({ page }) => {
  const cdp = await open(page);
  const at = await onMessage(page);
  await touch(cdp, "touchStart", at);
  await touch(cdp, "touchMove", { x: at.x + 4, y: at.y + 4 });
  await page.waitForTimeout(500);
  await expect(menu(page)).toBeVisible();
  await touch(cdp, "touchEnd");
});

test("a still press opens the menu, which stays when the finger lifts; a tap outside, Escape and Back each close it", async ({ page }) => {
  const cdp = await open(page);
  const url = page.url();

  await press(page, cdp);
  // Above the sheet, on its backdrop (under the fixture's room picker): the tap shuts it and goes no further.
  await page.touchscreen.tap(200, 150);
  await expect(menu(page)).toHaveCount(0);
  await expect(page.locator(`[data-room="${ROOM}"]`)).toBeVisible();

  await press(page, cdp);
  await page.keyboard.press("Escape");
  await expect(menu(page)).toHaveCount(0);

  // Back shuts the sheet, and the room stays.
  await press(page, cdp);
  await page.evaluate(() => history.back());
  await expect(menu(page)).toHaveCount(0);
  await page.waitForTimeout(300);
  expect(page.url()).toBe(url);
  await expect(page.locator(`[data-room="${ROOM}"]`)).toBeVisible();

  // The entries a sheet shut by tap and by Escape left are spent (#1640): one Back passes over them and leaves the page.
  await page.goBack();
  await expect(page).not.toHaveURL(url);
});

test("a mouse is as before: a press and hold opens nothing", async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 } });
  const page = await context.newPage();
  await open(page);
  const at = await onMessage(page);
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
  await page.waitForTimeout(700);
  await expect(menu(page)).toHaveCount(0);
  await page.mouse.up();
  await context.close();
});
