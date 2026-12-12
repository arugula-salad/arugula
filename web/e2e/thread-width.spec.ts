// The thread beside a room in Chat is as wide as its reader drags it
// (Arugula #2172): the handle on the edge between them widens it, the width
// survives a reload, the room keeps a usable column however far it's
// dragged, and a double-click puts it back. On Chat's fixture page
// (chat-page.tsx, a fake control).
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const GENERAL = "ch_00000001";

test.use({ viewport: { width: 1440, height: 900 } });

async function open(page: Page) {
  const body = await fixturePage("./chat-page.tsx", { appLast: true });
  await page.route(/\/p\/prj_aaaa0002/, (r) =>
    r.fulfill({ contentType: "text/html", body }),
  );
  await page.goto(`/p/${P}/chat/${GENERAL}?thread=1`);
  await expect(page.locator('[data-thread-panel="1"] [data-msg]')).toHaveCount(
    2,
  );
}

const width = (page: Page) =>
  page
    .locator('[data-thread-panel="1"]')
    .evaluate((e) => Math.round(e.getBoundingClientRect().width));
const room = (page: Page) =>
  page
    .locator(`[data-room-view="${GENERAL}"]`)
    .evaluate((e) => Math.round(e.getBoundingClientRect().width));

/** Drags the handle by `dx` (left is negative: a wider thread). */
async function drag(page: Page, dx: number) {
  const b = (await page.locator("[data-thread-handle]").boundingBox())!;
  const x = b.x + b.width / 2;
  const y = b.y + b.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx / 2, y, { steps: 4 });
  await page.mouse.move(x + dx, y, { steps: 4 });
  await page.mouse.up();
}

test("the thread's width: dragged, kept through a reload, never squeezing the room, and reset by a double-click", async ({
  page,
}) => {
  await open(page);
  const handle = page.locator("[data-thread-handle]");
  await expect(handle).toHaveAttribute("role", "separator");
  const start = await width(page);
  expect(start).toBe(402); // 400 and its border

  await drag(page, -160);
  await expect.poll(() => width(page)).toBe(562);

  await page.reload();
  await expect(page.locator('[data-thread-panel="1"] [data-msg]')).toHaveCount(
    2,
  );
  await expect.poll(() => width(page)).toBe(562);

  // As far as it goes: the room keeps its column.
  await drag(page, -1000);
  await expect.poll(() => room(page)).toBeGreaterThanOrEqual(400);
  // And no narrower than its least.
  await drag(page, 1200);
  await expect.poll(() => width(page)).toBe(322);

  await handle.dblclick();
  await expect.poll(() => width(page)).toBe(start);
  await page.reload();
  await expect(page.locator('[data-thread-panel="1"] [data-msg]')).toHaveCount(
    2,
  );
  await expect.poll(() => width(page)).toBe(start);
});

test("a narrower window narrows the kept thread, not the room", async ({
  page,
}) => {
  await open(page);
  await drag(page, -1000);
  const wide = await width(page);
  expect(wide).toBeGreaterThan(400);
  await page.setViewportSize({ width: 1200, height: 900 });
  await expect.poll(() => room(page)).toBeGreaterThanOrEqual(400);
  await expect.poll(() => width(page)).toBeLessThan(wide);
});
