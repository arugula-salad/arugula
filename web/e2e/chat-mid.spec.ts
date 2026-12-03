// Chat on a phone, either way up, and at mid widths (Arugula #1618, the
// #1550 audit's C1–C5): below 1000px a thread, Details or About takes the
// room's column rather than adding one, so nothing is squeezed to a sliver;
// a phone's thread writes in the room's Composer, and a phone's room head
// has one ⋯ and no ×. On the chat fixture page (chat-page.tsx).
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

const width = async (page: Page, sel: string) => (await page.locator(sel).first().boundingBox())!.width;
/** The screen's width a room has: all of it upright; on its side, beside the slim rail, which stays (Arugula #1813). */
const screen = async (page: Page, w: number) => w - (await page.locator("[data-phone-rail]").evaluateAll((els) => els[0]?.getBoundingClientRect().width ?? 0));

const PHONES = [
  { name: "390×844", viewport: { width: 390, height: 844 } },
  { name: "844×390", viewport: { width: 844, height: 390 } },
];

for (const phone of PHONES)
  test.describe(`a phone at ${phone.name}`, () => {
    test.use({ viewport: phone.viewport, hasTouch: true, isMobile: true });

    test("a room is the whole screen (on its side, beside the places), its head one ⋯ and ‹, no ×", async ({ page }) => {
      await open(page, `/p/${P}/chat/${GENERAL}`);
      const view = page.locator(`[data-room-view="${GENERAL}"]`);
      await expect(view.getByRole("textbox", { name: "Message #general" })).toBeVisible();
      expect(await width(page, `[data-room-view="${GENERAL}"]`)).toBeGreaterThan((await screen(page, phone.viewport.width)) - 2);
      await expect(view.locator('[data-kit="composer"]')).toBeVisible();
      // One ⋯ (the room's own), with what the head would fold as its rows.
      await expect(view.locator("[data-hbar-more]")).toHaveCount(0);
      await view.locator("[data-room-move]").click();
      await expect(page.getByRole("menuitem", { name: "Star", exact: true })).toHaveCount(1);
      await expect(page.getByRole("menuitem", { name: /notif|Notify|Mute|bell/i })).toHaveCount(1);
      await page.keyboard.press("Escape");
      await expect(view.getByRole("button", { name: "Close chat" })).toHaveCount(0);
      await expect(view.getByRole("button", { name: "Every room" })).toBeVisible();
    });

    test("a thread is the whole screen and writes in the room's Composer; ‹ goes back to the room", async ({ page }) => {
      await open(page, `/p/${P}/chat/${GENERAL}?thread=1`);
      const thread = page.locator('[data-thread-panel="1"]');
      await expect(thread.locator("[data-msg]")).toHaveCount(2);
      expect(await width(page, '[data-thread-panel="1"]')).toBeGreaterThan((await screen(page, phone.viewport.width)) - 2);
      await expect(thread.locator('[data-kit="composer"]')).toBeVisible();
      const box = (await thread.getByRole("textbox", { name: "Reply in thread" }).boundingBox())!;
      expect(box.width).toBeGreaterThan(phone.viewport.width / 2);
      await thread.locator("[data-thread-back]").click();
      await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
    });

    test("#agents' thread too: the room's Composer, with who a reply reaches", async ({ page }) => {
      await open(page, `/p/${P}/chat/${AGENTS}?thread=2`);
      const thread = page.locator('[data-thread-panel="2"]');
      await expect(thread.locator('[data-kit="composer"]')).toBeVisible();
      await expect(thread.locator(".k-composer-to")).toHaveText("Replies reach whoever the post reached");
    });

    test("the rooms list has no × (its tabs are the way out)", async ({ page }) => {
      await open(page, `/p/${P}/chat`);
      await expect(page.locator(`[data-chat-room="${GENERAL}"]`)).toBeVisible();
      await expect(page.getByRole("button", { name: "Close chat" })).toHaveCount(0);
    });
  });

for (const w of [760, 900])
  test.describe(`a window ${w} wide`, () => {
    test.use({ viewport: { width: w, height: 800 } });

    test("a thread takes the room's column, Esc and ‹ go back", async ({ page }) => {
      await open(page, `/p/${P}/chat/${GENERAL}?thread=1`);
      const thread = page.locator('[data-thread-panel="1"][data-thread-in-place]');
      await expect(thread.locator("[data-msg]")).toHaveCount(2);
      await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toHaveCount(0);
      // Beside the rooms, as wide as the room was.
      expect(await width(page, '[data-thread-panel="1"]')).toBeGreaterThan(w - 260 - 120);
      await expect(thread.locator("[data-thread-back]")).toHaveText("#general");
      await thread.getByRole("textbox", { name: "Reply in thread" }).press("Escape");
      await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
    });

    test("ⓘ swaps the room for Details, and × brings it back", async ({ page }) => {
      await open(page, `/p/${P}/chat/${GENERAL}`);
      const view = page.locator(`[data-room-view="${GENERAL}"]`);
      await view.locator("[data-chat-details]").click();
      const details = page.locator("[data-chat-details-panel]");
      await expect(details).toBeVisible();
      await expect(view).toHaveCount(0);
      expect(await width(page, "[data-chat-details-panel]")).toBeGreaterThan(w - 260 - 120);
      await details.getByRole("button", { name: "Close" }).click();
      await expect(view).toBeVisible();
      await expect(details).toHaveCount(0);
    });

    test("#agents: no About beside the room; ⓘ shows it in the room's place; a thread too", async ({ page }) => {
      await open(page, `/p/${P}/chat/${AGENTS}`);
      const view = page.locator(`[data-room-view="${AGENTS}"]`);
      const about = page.locator('[data-agents-about="agents"]');
      await expect(view.getByRole("textbox", { name: "Message #agents" })).toBeVisible();
      await expect(about).toHaveCount(0);
      // The composer has the room's width, its footer on one line beside send.
      expect(await width(page, `[data-room-view="${AGENTS}"] [data-kit="composer"]`)).toBeGreaterThan(300);
      await view.locator("[data-chat-details]").click();
      await expect(about).toContainText("Who a post reaches");
      await expect(view).toHaveCount(0);
      await about.getByRole("button", { name: "Close" }).click();
      await expect(view).toBeVisible();
      await view.locator('[data-thread-footer="2"]').click();
      await expect(page.locator('[data-thread-panel="2"][data-thread-in-place]')).toBeVisible();
      await expect(about).toHaveCount(0);
    });
  });

test.describe("a computer at 1440×900", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("a thread is still a column beside the room, and #agents' About beside it", async ({ page }) => {
    await open(page, `/p/${P}/chat/${GENERAL}?thread=1`);
    await expect(page.locator('[data-thread-panel="1"]:not([data-thread-in-place])')).toBeVisible();
    await expect(page.locator(`[data-room-view="${GENERAL}"]`)).toBeVisible();
    await open(page, `/p/${P}/chat/${AGENTS}`);
    await expect(page.locator('[data-agents-about="agents"]')).toBeVisible();
    await expect(page.locator(`[data-room-view="${AGENTS}"] [data-chat-details]`)).toHaveCount(0);
  });
});
