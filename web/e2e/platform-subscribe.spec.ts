// The shell's platform api's `subscribe` follows the fleet and who's
// signed in as they're set (Arugula #2018): it used to read both when it
// subscribed, so a subscriber added before either arrived never heard of
// them. On the fixture page (platform-subscribe-page.tsx); no daemon is
// involved.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

type Fx = { set(what: string, name: string): void; emit(name: string): void; heard(): number; listeners(name: string): number; off(): void };
const fx = (page: Page) => page.evaluateHandle(() => (window as unknown as { __fx: Fx }).__fx);
const set = async (page: Page, what: string, name: string) => (await fx(page)).evaluate((f, [what, name]) => f.set(what as string, name as string), [what, name]);
const emit = async (page: Page, name: string) => (await fx(page)).evaluate((f, name) => f.emit(name), name);
const heard = async (page: Page) => (await fx(page)).evaluate((f) => f.heard());
const listeners = async (page: Page, name: string) => (await fx(page)).evaluate((f, name) => f.listeners(name), name);

test("a subscriber added before the fleet and the signed-in session hears both once they're set", async ({ page }) => {
  const body = await fixturePage("./platform-subscribe-page.tsx");
  await page.route("**/platform-subscribe.html*", (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/platform-subscribe.html");
  expect(await heard(page)).toBe(0);
  // The fleet arrives: setting it is news, and its changes are heard.
  await set(page, "fleet", "f1");
  expect(await listeners(page, "f1")).toBe(1);
  const afterFleet = await heard(page);
  expect(afterFleet).toBeGreaterThan(0);
  await emit(page, "f1");
  expect(await heard(page)).toBe(afterFleet + 1);
  // Someone signs in: heard too.
  await set(page, "signedIn", "s1");
  expect(await listeners(page, "s1")).toBe(1);
  const afterSignIn = await heard(page);
  await emit(page, "s1");
  expect(await heard(page)).toBe(afterSignIn + 1);
  // Another fleet: the old one is let go, the new one heard.
  await set(page, "fleet", "f2");
  expect([await listeners(page, "f1"), await listeners(page, "f2")]).toEqual([0, 1]);
  // Let go: nothing listens.
  await (await fx(page)).evaluate((f) => f.off());
  expect([await listeners(page, "f2"), await listeners(page, "s1")]).toEqual([0, 0]);
});
