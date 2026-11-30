// Arugula #1609: on a phone, Back closes what is open over the page (the
// account menu, a sheet on a phone; Go to…; a thread opened in place in a
// room's pane) and leaves the address as it was; only the next Back leaves
// the page. One closed by hand (Escape, a tap) takes its entry with it, so
// one Back leaves the page then. A row that goes somewhere gives its entry
// to the page it goes to, so Back comes back, on a computer too. Running's
// sheet is running.spec.ts's. On the chat page's fixture (the platform page
// over a fake control), upright and on its side with touch, and at 1440×900.
import { expect, test, type Locator, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { open as openDaemon, openSettingsPage } from "./helpers";

const P = "prj_aaaa0002";
const PI = "brd_00000000000000000000000000000003";
const AGENTS = "ob_00000001";
const BOARD = new RegExp(`/p/${P}[^/]*/boards/${PI}[^/]*$`);
const DOCS = new RegExp(`/p/${P}[^/]*/docs$`);
const LIFT = "brd_00000000000000000000000000000001";

/** A row of Go to… goes where it says: that page takes Go to…'s entry, so
 * one Back goes to the page Go to… was opened over (the board before it),
 * and nothing pops the step back. */
async function goToRow(page: Page, dialog: Locator, query: string, key: string, there: RegExp) {
  await dialog.getByRole("combobox", { name: "Go to" }).fill(query);
  const row = dialog.locator(`[data-command="${key}"]`);
  await expect(row).toBeVisible();
  await row.click();
  await expect(dialog).toHaveCount(0);
  await expect(page).toHaveURL(there);
  // It stays: no pop came after it.
  await page.waitForTimeout(300);
  await expect(page).toHaveURL(there);
  await page.goBack();
  await expect(page).toHaveURL(BOARD);
  await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
}

/** Docs, then the board: Back from the board goes to Docs. */
async function open(page: Page) {
  const body = await fixturePage("./chat-page.tsx");
  await page.route(/\/p\/prj_aaaa0002/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${P}/docs`);
  await expect(page.locator("main h1")).toHaveText("Docs");
  await page.goto(`/p/${P}/boards/${PI}`);
  await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
}

/** Once what's shown is drawn: its entry goes on a frame after it opens (#1638). */
const drawn = (page: Page) => page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));

/** Back closes `shown`, the address stays; Back again leaves the board. */
async function backCloses(page: Page, shown: Locator) {
  await expect(shown).toBeVisible();
  await drawn(page);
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

    test("a row of Go to… goes to its board, and one Back comes back here", async ({ page }) => {
      await open(page);
      await goToRow(page, await goTo(page), "Design lift", `board/${LIFT}`, new RegExp(`/p/${P}[^/]*/boards/${LIFT}[^/]*$`));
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

test.describe("on a computer", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("a row of Go to… goes to its place, and one Back comes back here", async ({ page }) => {
    await open(page);
    await page.keyboard.press("Control+Shift+KeyK");
    const dialog = page.getByRole("dialog", { name: "Go to…" });
    await expect(dialog).toBeVisible();
    await goToRow(page, dialog, "Docs", `place/${P}/docs`, DOCS);
  });

  test("Back closes Go to… and stays on the page", async ({ page }) => {
    await open(page);
    await page.keyboard.press("Control+Shift+KeyK");
    await backCloses(page, page.getByRole("dialog", { name: "Go to…" }));
  });
});

// Arugula #1618: below 1000px a thread or Details takes the room's column.
// Back goes back as ‹ and × do: a thread is the route's, so Back pops it to
// the room; Details is the room's own, so Back puts the room back and the
// address stays. Only then does Back leave the room.
const GENERAL = "ch_00000001";
const ROOM = new RegExp(`/p/${P}[^/]*/chat/${GENERAL}[^/?]*$`);

/** Docs, then #general: Back from the room goes to Docs. */
async function openRoom(page: Page) {
  const body = await fixturePage("./chat-page.tsx");
  await page.route(/\/p\/prj_aaaa0002/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${P}/docs`);
  await expect(page.locator("main h1")).toHaveText("Docs");
  await page.goto(`/p/${P}/chat/${GENERAL}`);
  await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
}

for (const w of [760, 900])
  test.describe(`a window ${w} wide`, () => {
    test.use({ viewport: { width: w, height: 800 } });

    test("Back closes a thread in the room's column, then leaves the room", async ({ page }) => {
      await openRoom(page);
      await page.locator(`[data-room-view="${GENERAL}"] [data-thread-footer="1"]`).click();
      const thread = page.locator('[data-thread-panel="1"][data-thread-in-place]');
      await expect(thread).toBeVisible();
      await page.goBack();
      await expect(thread).toHaveCount(0);
      await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
      await expect(page).toHaveURL(ROOM);
      await page.goBack();
      await expect(page).toHaveURL(DOCS);
    });

    test("Back closes Details in the room's column, the address as it was, then leaves the room", async ({ page }) => {
      await openRoom(page);
      await page.locator("[data-chat-details]").click();
      const details = page.locator("[data-chat-details-panel]");
      await expect(details).toBeVisible();
      await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toHaveCount(0);
      await drawn(page);
      await page.goBack();
      await expect(details).toHaveCount(0);
      await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
      await expect(page).toHaveURL(ROOM);
      await page.goBack();
      await expect(page).toHaveURL(DOCS);
    });

    test("Details closed by its × takes its entry: one Back leaves the room", async ({ page }) => {
      await openRoom(page);
      await page.locator("[data-chat-details]").click();
      const details = page.locator("[data-chat-details-panel]");
      await expect(details).toBeVisible();
      await details.getByRole("button", { name: /close|hide/i }).first().click();
      await expect(details).toHaveCount(0);
      await expect(page).toHaveURL(ROOM);
      await page.goBack();
      await expect(page).toHaveURL(DOCS);
    });
  });

// A dialog a link's `#…` opens on the machine's page (the desktop app's
// Daemon menu's `#developer`, `#getting-started=…`): a step to `#…` is a new
// entry, not a Back, so it opens over whatever is open, a sheet's entry and
// all. The opener puts the address back to `/`, as it always did, and Back
// closes the dialog there. On the suite's daemon, at 1440×900.
test.describe("a dialog a link's #… opens", () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  const developer = (page: Page) => page.getByRole("dialog", { name: "Developer settings" });
  const addMachine = (page: Page) => page.getByRole("dialog", { name: "Add a machine" });
  const home = (page: Page) => expect.poll(() => page.evaluate(() => location.pathname + location.hash)).toBe("/");

  // `#developer` is heard on the open page too; `#getting-started=…` only as the page loads.
  for (const [hash, dialog, load] of [
    ["#developer", developer, false],
    ["#getting-started=agents", addMachine, true],
  ] as const)
    test(`${hash} opens its dialog; Back closes it and the page stays`, async ({ page }) => {
      await openDaemon(page);
      if (load) await page.goto("about:blank");
      await page.goto(`/${hash}`);
      await expect(dialog(page)).toBeVisible();
      await home(page);
      await drawn(page);
      await page.goBack();
      await expect(dialog(page)).toHaveCount(0);
      await home(page);
    });

  test("#developer opens its dialog over Settings, the Settings page's entry under it", async ({ page }) => {
    await openDaemon(page);
    await openSettingsPage(page);
    await page.goto("/#developer");
    await expect(developer(page)).toBeVisible();
    await home(page);
  });

  test("#developer just after a dialog shut by Escape still opens", async ({ page }) => {
    await openDaemon(page);
    await page.goto("/#developer");
    await expect(developer(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(developer(page)).toBeHidden();
    await page.goto("/#developer");
    await expect(developer(page)).toBeVisible();
  });
});

// Arugula #1638: a Back queued for an entry shut by hand (or passed over)
// never crosses a navigation. Shut one, or leave it open, and go to another
// page or reload at once: the page stays where it went, with no Back landing
// on it after (cloud's platform.spec.ts bounced back to the chat room).
test.describe("a queued Back never crosses a navigation (#1638)", () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

  /** Still at `there` a moment later: no Back came after. */
  const stays = async (page: Page, there: RegExp) => {
    await expect(page).toHaveURL(there);
    await page.waitForTimeout(600);
    await expect(page).toHaveURL(there);
  };

  test("a menu left open, then another page", async ({ page }) => {
    await open(page);
    await accountMenu(page);
    await page.goto(`/p/${P}/docs`);
    await stays(page, DOCS);
  });

  test("a menu shut by Escape, then another page at once", async ({ page }) => {
    await open(page);
    await accountMenu(page);
    await page.keyboard.press("Escape");
    await page.goto(`/p/${P}/docs`);
    await stays(page, DOCS);
  });

  test("a menu shut by Escape, then a reload at once", async ({ page }) => {
    await open(page);
    await accountMenu(page);
    await page.keyboard.press("Escape");
    await page.reload();
    await stays(page, BOARD);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
  });

  test("Go to… left open, then another page", async ({ page }) => {
    await open(page);
    await goTo(page);
    await page.goto(`/p/${P}/docs`);
    await stays(page, DOCS);
  });

  test("a menu shut by Back, then another page at once", async ({ page }) => {
    await open(page);
    await accountMenu(page);
    await drawn(page);
    await page.goBack();
    await page.goto(`/p/${P}/docs`);
    await stays(page, DOCS);
  });
});

// Cloud's platform.spec.ts:129, as it bounced: a message's ⋯ → Copy link
// on a computer, its menu saying "Copied" for a beat; the window becomes a
// phone's (the menu a sheet, with an entry) and another page loads before
// the beat ends. The menu shutting then must not send a Back after it.
test("a menu that shuts as the page is left sends no Back after it (#1638)", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openRoom(page);
  const msg = page.locator(`[data-room-view="${GENERAL}"] [data-msg]`).last();
  await msg.hover();
  await msg.locator("[data-msg-more]").click();
  await page.locator("[data-msg-link]").click();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`/p/${P}/docs`);
  await expect(page).toHaveURL(DOCS);
  await page.waitForTimeout(1200);
  await expect(page).toHaveURL(DOCS);
});

// The bounce itself: another page is on its way (its answer slow, as
// control's "/" is), and a sheet shuts while it loads (a timer, a blur: here
// Escape). Its entry's Back would land on the new page and take it back.
test.describe("a sheet that shuts while the next page loads (#1638)", () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  for (const how of ["menu", "goto"] as const)
  test(`a ${how === "menu" ? "menu" : "Go to…"} that shuts while the next page loads sends no Back after it (#1638)`, async ({ page }) => {
    await open(page);
    if (how === "menu") await accountMenu(page);
    else await goTo(page);
    // Docs answers late: the board is still up, and live, while it comes.
    const body = await fixturePage("./chat-page.tsx");
    await page.route(/\/p\/prj_aaaa0002[^/]*\/docs$/, async (r) => {
      await new Promise((go) => setTimeout(go, 800));
      await r.fulfill({ contentType: "text/html", body });
    });
    await page.evaluate(() => setTimeout(() => dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })), 300));
    await page.goto(`/p/${P}/docs`);
    await expect(page).toHaveURL(DOCS);
    await page.waitForTimeout(1000);
    await expect(page).toHaveURL(DOCS);
  });
});

// Cloud's platform.spec.ts:129 as it still bounced (#1638): a message's ⋯
// menu left open on a computer; the window becomes a phone's, which makes
// the menu a sheet for a moment as it shuts. Nothing open for less than a
// frame puts an entry on (and so pops one), so the next page stays.
test("a menu reshaped by a resize as it shuts makes no entry: the next page stays (#1638)", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openRoom(page);
  const msg = page.locator(`[data-room-view="${GENERAL}"] [data-msg]`).last();
  await msg.hover();
  await msg.locator("[data-msg-more]").click();
  await expect(page.locator("[data-msg-menu]")).toBeVisible();
  // Every Back the page sends from here on: a goto in flight with one lands back.
  await page.evaluate(() => {
    const w = window as unknown as { backs: number };
    w.backs = 0;
    const go = history.go.bind(history), back = history.back.bind(history);
    history.go = (n?: number) => ((w.backs += n !== undefined && n < 0 ? 1 : 0), go(n));
    history.back = () => (w.backs++, back());
  });
  await page.setViewportSize({ width: 412, height: 915 });
  // The menu goes, and comes back as the phone's sheet.
  await expect(page.locator("[data-msg-menu]")).toBeVisible();
  await page.waitForTimeout(300);
  expect(await page.evaluate(() => (window as unknown as { backs: number }).backs)).toBe(0);
  await page.goto(`/p/${P}/docs`);
  await expect(page).toHaveURL(DOCS);
  await page.waitForTimeout(800);
  await expect(page).toHaveURL(DOCS);
});

// The pattern under it: a sheet open for less than a frame (it shuts before
// one is drawn) puts no entry on, so it sends no Back either.
test.describe("a sheet open for less than a frame (#1638)", () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

  test("makes no entry and sends no Back, and the next page stays", async ({ page }) => {
    await open(page);
    const length = await page.evaluate(() => history.length);
    const backs = await page.evaluate(async () => {
      let n = 0;
      const go = history.go.bind(history), back = history.back.bind(history);
      history.go = (d?: number) => ((n += d !== undefined && d < 0 ? 1 : 0), go(d));
      history.back = () => (n++, back());
      document.querySelector<HTMLElement>("[data-platform-bar] [data-account-menu]")!.click();
      // Drawn in microtasks (Preact's renders), so it shuts before any frame.
      for (let i = 0; i < 10; i++) await Promise.resolve();
      const shown = !!document.querySelector("[role=menu]");
      dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      await new Promise((r) => setTimeout(r, 300));
      return { n, shown, left: !!document.querySelector("[role=menu]") };
    });
    expect(backs).toEqual({ n: 0, shown: true, left: false });
    expect(await page.evaluate(() => history.length)).toBe(length);
    await page.goto(`/p/${P}/docs`);
    await page.waitForTimeout(600);
    await expect(page).toHaveURL(DOCS);
  });
});
