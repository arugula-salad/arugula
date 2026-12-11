// The hooks offer on a machine reached through control (Arugula #2164):
// control's page, and the desktop app once it's signed in, reach a
// machine end to end (`client.e2e`), and the offer's fact used to hold
// only on the daemon's own page, so a solo first run never saw it. Now
// it asks the daemon through the client, as its own page does: Claude
// Code waiting without the hooks holds the offer; once they're in, a
// Claude Code that started before holds the restart instead, and one
// that started since doesn't. On the fixture page
// (hints-hooks-control-page.tsx), the real facts with a stand-in client.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

type Facts = { waiting: { pane: number } | null; restart: { pane: number; key: string } | null };
const facts = (page: Page) => page.evaluate(() => (window as unknown as { __facts: () => Facts }).__facts());
const asked = (page: Page) => page.evaluate(() => (window as unknown as { __asked: string[] }).__asked);

test.beforeEach(async ({ page }) => {
  await page.clock.install();
  const body = await fixturePage("./hints-hooks-control-page.tsx");
  await page.route(/\/hooks-control(\?guest)?$/, (r) => r.fulfill({ contentType: "text/html", body }));
  // Nothing goes past the client: a plain fetch would go to control.
  await page.route(/\/api\//, (r) => r.fulfill({ status: 404, json: { error: "control, not the daemon" } }));
  await page.goto("/hooks-control");
  await expect(page.locator("body[data-ready]")).toBeAttached();
});

test("through control: Claude Code waiting without the hooks holds the offer, asked through the client", async ({ page }) => {
  await facts(page);
  await expect.poll(async () => (await facts(page)).waiting).toEqual({ pane: 3, args: { pane: 3 } });
  expect(await asked(page)).toEqual(["GET /api/setup?part=agents"]);
  expect((await facts(page)).restart).toBeNull();

  // Not waiting: no offer.
  await page.evaluate(() => Object.assign(window, { __attention: "working" }));
  expect((await facts(page)).waiting).toBeNull();
});

test("Turn on: the Claude Code from before holds the restart; one started since doesn't", async ({ page }) => {
  await facts(page);
  await expect.poll(async () => (await facts(page)).waiting).not.toBeNull();
  await page.evaluate(() => (window as unknown as { __turnedOn: () => void }).__turnedOn());
  const now = await facts(page);
  expect(now.waiting).toBeNull();
  expect(now.restart?.pane).toBe(3);

  await page.evaluate(() => Object.assign(window, { __started: Date.now() + 1000 }));
  expect((await facts(page)).restart).toBeNull();
});

test("put in by hand: asked again when a command that does it ends", async ({ page }) => {
  await facts(page);
  await expect.poll(async () => (await facts(page)).waiting).not.toBeNull();
  await page.evaluate(() => Object.assign(window, { __said: { hooks: true } }));
  // `arugula hooks install` ended in a pane: asked again, but not within
  // 30 s of the last ask.
  await page.evaluate(() => Object.assign(window, { __last: { text: "arugula hooks install", ended_ms: Date.now() + 1 } }));
  await facts(page);
  expect(await asked(page)).toEqual(["GET /api/setup?part=agents"]);
  await page.clock.fastForward(31_000);
  await page.evaluate(() => Object.assign(window, { __last: { text: "arugula hooks install", ended_ms: Date.now() } }));
  await facts(page);
  await expect.poll(() => asked(page)).toEqual(["GET /api/setup?part=agents", "GET /api/setup?part=hooks"]);
  await expect.poll(async () => (await facts(page)).restart?.pane).toBe(3);
  expect((await facts(page)).waiting).toBeNull();
});

test("put in from another terminal: asked again as the window comes back", async ({ page }) => {
  await facts(page);
  await expect.poll(async () => (await facts(page)).waiting).not.toBeNull();
  await page.evaluate(() => Object.assign(window, { __said: { hooks: true } }));
  await page.clock.fastForward(31_000);
  await page.evaluate(() => dispatchEvent(new Event("focus")));
  await expect.poll(() => asked(page)).toEqual(["GET /api/setup?part=agents", "GET /api/setup?part=hooks"]);
  await expect.poll(async () => (await facts(page)).restart?.pane).toBe(3);
});

test("a guest through control never sees the offer or the restart, and nothing is asked", async ({ page }) => {
  await page.goto("/hooks-control?guest");
  await expect(page.locator("body[data-ready]")).toBeAttached();
  await facts(page);
  await page.clock.fastForward(1000);
  expect(await facts(page)).toEqual({ waiting: null, restart: null });
  // Its daemon isn't asked about the owner's settings.
  expect(await asked(page)).toEqual([]);
  // Even with the hooks in, no restart for a guest.
  await page.evaluate(() => (window as unknown as { __turnedOn: () => void }).__turnedOn());
  expect(await facts(page)).toEqual({ waiting: null, restart: null });
});
