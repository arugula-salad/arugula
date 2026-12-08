// useSubscribe over a store that arrives after the first render, or is
// swapped for another (Arugula #2017): the top bar's "N running" got its
// fleet from a boot that resolved later, had subscribed to nothing, and
// stayed at 0. With the store in `deps` it hears the store it has, lets go
// of the one it had, and of the last when it unmounts. On the fixture page
// (subscribe-page.tsx); no daemon is involved.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

type Fx = { use(name: string | null): void; emit(name: string, n: number): void; listeners(name: string): number; unmount(): void };
const fx = (page: Page) => page.evaluateHandle(() => (window as unknown as { __fx: Fx }).__fx);
const use = async (page: Page, name: string | null) => (await fx(page)).evaluate((f, name) => f.use(name), name);
const emit = async (page: Page, name: string, n: number) => (await fx(page)).evaluate((f, [name, n]) => f.emit(name as string, n as number), [name, n]);
const listeners = async (page: Page, name: string) => (await fx(page)).evaluate((f, name) => f.listeners(name), name);

test("a store that arrives late is heard, a swapped one let go, and the last one on unmount", async ({ page }) => {
  const body = await fixturePage("./subscribe-page.tsx");
  await page.route("**/subscribe.html*", (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/subscribe.html");
  const seen = page.locator("[data-seen]");
  await expect(seen).toHaveText("none");
  // Arrives after the first render: subscribed, and what it announces shows.
  await use(page, "a");
  await expect.poll(() => listeners(page, "a")).toBe(1);
  await emit(page, "a", 3);
  await expect(seen).toHaveText("3");
  // Swapped: the old store has no listener left, the new one's is heard.
  await use(page, "b");
  await expect.poll(async () => [await listeners(page, "a"), await listeners(page, "b")]).toEqual([0, 1]);
  await emit(page, "a", 9);
  await emit(page, "b", 5);
  await expect(seen).toHaveText("5");
  // Gone: nothing listens.
  await (await fx(page)).evaluate((f) => f.unmount());
  await expect.poll(() => listeners(page, "b")).toBe(0);
});
