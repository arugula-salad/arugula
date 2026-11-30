// A long thread opened in place scrolls, its composer on screen (Arugula
// #1547): the checks the agent panel's and Chat's specs share. A phone
// drags its list with a finger, a computer turns the wheel over it.
import { expect, type Locator, type Page } from "@playwright/test";

/** A phone at 390×844, with touch. */
export const phone390 = { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true };

/** A finger drawn `dy` down the screen from (x, y), slowly, as a person reads up a thread. */
async function drag(page: Page, x: number, y: number, dy: number) {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
  for (let i = 1; i <= 20; i++) {
    await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x, y: y + (dy * i) / 20 }] });
    await page.waitForTimeout(16);
  }
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await cdp.detach();
}

/** `thread` (a `[data-thread-panel]`) is open on a thread longer than its
 * list: the list scrolls under a finger or the wheel, up to the thread's
 * first message, and the reply box stays whole on the screen. */
export async function threadScrolls(page: Page, thread: Locator, touch: boolean) {
  const list = thread.locator(".thread-list");
  const composer = thread.locator("form.thread-compose");
  await composer.scrollIntoViewIfNeeded();
  const fits = async () => {
    const [l, c] = [(await list.boundingBox())!, (await composer.boundingBox())!];
    const vh = page.viewportSize()!.height;
    expect(c.y).toBeGreaterThanOrEqual(0);
    expect(c.y + c.height).toBeLessThanOrEqual(vh);
    // The list ends above the reply box, not under it.
    expect(l.y + l.height).toBeLessThanOrEqual(c.y + 1);
    return l;
  };
  const top = () => list.evaluate((e) => e.scrollTop);
  await expect.poll(() => list.evaluate((e) => e.scrollHeight - e.clientHeight)).toBeGreaterThan(200);
  // It opens near its newest reply, well down the list.
  await expect.poll(top).toBeGreaterThan(200);
  const b = await fits();
  const at = await top();
  const x = b.x + b.width / 2;
  const y = b.y + Math.min(60, b.height / 3);
  if (touch) await drag(page, x, y, Math.min(240, b.height / 2));
  else {
    await page.mouse.move(x, y);
    await page.mouse.wheel(0, -400);
  }
  await expect.poll(top).toBeLessThan(at - 100);
  await fits();
  // On up to the first message, which stays there.
  for (let i = 0; i < 40 && (await top()) > 0; i++) {
    if (touch) await drag(page, x, y, Math.min(240, b.height / 2));
    else await page.mouse.wheel(0, -1000);
  }
  await expect.poll(top).toBe(0);
  await expect(thread.locator("[data-thread-count]")).toBeInViewport();
  await fits();
}
