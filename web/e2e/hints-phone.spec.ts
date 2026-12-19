// The phone offer (hints/phone.ts, Arugula issue
// iss_a2ad28a0f67e61e8fe081d8121e37c3e): on a machine with no account, the
// first wait while they're at the app says "Answer these from your phone ·
// Sign in" at once (Arugula #2403), once; a pane that began waiting while
// the page was idle, and waited 5 minutes or more, brings a toast when they
// come back instead (a key, a click or a scroll: a pointer only passing
// over isn't them; a finished turn waited too), "This waited N min for
// you. Get this on your phone", whose Sign in is the one-click cloud join, then a QR code for the
// phone; asked for at the machine, it turns typing from the phone on, and
// a page the daemon refuses that from says how (Arugula #2320). Once a day at most, and never on a joined machine, where
// push-device's toast keeps quiet too. Time is the page's clock, moved on
// (Playwright's `clock`): the pane's wait is the daemon's own. The cloud's
// answers are stood in for, as welcome.spec.ts does. Signed in, the first
// wait says the phone's there instead (hints/phone-joined, Arugula #2165),
// at once and only once.

import { spawn, type ChildProcess } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { closeContexts } from "./helpers";
import { ANY, daemonPort } from "./ports";

test.afterAll(closeContexts);

let base = "";
let daemon: ChildProcess;
let dir: string;
let claude: string;
const MIN = 60_000;

// The page's day is the offer's key: its clock sits at midday whatever
// the hour here, so minutes moved on never cross midnight.
const off = 12 - new Date().getUTCHours();
test.use({ baseURL: async ({}, use) => use(base), timezoneId: off === 0 ? "Etc/GMT" : `Etc/GMT${off > 0 ? "-" : "+"}${Math.abs(off)}` });
test.describe.configure({ mode: "serial" });

test.beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), "arugula-e2e-hints-phone-"));
  claude = mkdtempSync(join(tmpdir(), "arugula-e2e-hints-phone-claude-"));
  daemon = spawn(
    "../target/debug/arugulad",
    ["--listen", ANY, "--state-dir", dir, "--shell", "bash --norc --noprofile", "--no-manager-env", "--tailscale-socket", "/nonexistent/sock"],
    { stdio: "ignore", env: { ...process.env, CLAUDE_CONFIG_DIR: claude } },
  );
  base = `http://127.0.0.1:${await daemonPort(dir, daemon)}`;
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`${base}/api/host`)).ok) return;
    } catch {
      // not yet
    }
    await new Promise((r) => setTimeout(r, 100));
  }
});

test.afterAll(() => {
  daemon?.kill("SIGKILL");
  for (const d of [dir, claude]) rmSync(d, { recursive: true, force: true });
});

// Each test starts with nothing waiting: a pane left waiting by the last
// one would be the next page's first wait.
test.beforeEach(async () => {
  for (const p of (await (await fetch(`${base}/api/panes`)).json()) as { id: number }[])
    await fetch(`${base}/api/panes/${p.id}/attention`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ state: "idle" }) });
});

/** A first run's page, asking for hints, with the ones any page gets
 * (a command's mark) seen. `joined`: `/api/host` says this machine is in
 * an account. */
async function openFresh(page: Page, joined = false) {
  await page.addInitScript(() => {
    Object.assign(window, { __arugulaHints: true });
    if (!localStorage.getItem("arugula.seen")) localStorage.setItem("arugula.seen", JSON.stringify({ "seen:command-mark": 1 }));
  });
  if (joined)
    await page.route(/\/api\/host$/, async (r) => {
      const real = (await (await r.fetch()).json()) as Record<string, unknown>;
      return r.fulfill({ json: { ...real, control_state: { state: "joined", url: "https://control.arugula.io", kind: "account", connected: true } } });
    });
  await page.goto("/");
  await expect.poll(() => page.evaluate(() => window.__arugula?.client.connected)).toBe(true);
  await expect.poll(() => page.evaluate(() => window.__arugula.client.state?.panes.length ?? 0)).toBeGreaterThan(0);
}

/** A pane waits on the person from now, at a prompt or (`done`) with its
 * turn finished: the daemon's clock. */
async function waits(page: Page, state: "needs_input" | "done" = "needs_input"): Promise<number> {
  const pane = await page.evaluate(() => window.__arugula.client.state!.panes[0].id);
  const r = await fetch(`${base}/api/panes/${pane}/attention`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ state }) });
  expect(r.ok).toBe(true);
  await expect.poll(() => page.evaluate((p) => window.__arugula.client.info(p)?.attention, pane)).toBe(state);
  return pane;
}

/** Nobody touches the page until `at`, then they scroll: they're back. A
 * key would hold hints back as typing, on a clock that doesn't move. */
async function backAt(page: Page, at: number) {
  await page.clock.setFixedTime(at);
  await page.mouse.move(20, 200);
  await page.mouse.wheel(0, 40);
}

/** Nobody has touched the page since it opened, and it's `at`: they're
 * away, so a wait from now is said once they're back. */
async function goneAt(page: Page, at: number) {
  await page.clock.setFixedTime(at);
}

/** The pointer crosses the page at `at`, and nothing else. */
let moves = 0;
async function passesOver(page: Page, at: number) {
  await page.clock.setFixedTime(at);
  await page.mouse.move(20 + (++moves % 2) * 10, 200);
}

const offer = (page: Page) => page.locator('.hint-toast[data-hint="phone-away"]');
const firstOffer = (page: Page) => page.locator('.hint-toast[data-hint="phone-first"]');
const joinedOffer = (page: Page) => page.locator('.hint-toast[data-hint="phone-joined"]');

test("a pane waited while the page was idle: the offer on return wraps at 360px, and Sign in joins, then the phone's QR code", async ({ page, context }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await openFresh(page);
  const t = Date.now();
  await goneAt(page, t + 6 * MIN);
  await waits(page);
  // Away: nothing yet.
  await page.waitForTimeout(500);
  await expect(page.locator("[data-hint]")).toHaveCount(0);

  // Back, 13 minutes since anything moved: the offer, as how long it waited.
  await backAt(page, t + 13 * MIN);
  await expect(offer(page)).toContainText(/This waited 1[23] min for you\. Get this on your phone/);
  await expect(offer(page).locator("[data-hint-act]")).toHaveText("Sign in");
  // No push-device beside it, now or once it's gone.
  await expect(page.locator('[data-hint="push-device"]')).toHaveCount(0);

  // At a phone's width it wraps inside the window, not squished to half of it.
  const box = (await offer(page).boundingBox())!;
  const copy = (await offer(page).locator(".hint-copy").boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(360);
  expect(box.width).toBeGreaterThan(300);
  expect(copy.height).toBeGreaterThan(20);

  // Sign in: the cloud join, in a tab of its own.
  const url = "https://control.arugula.io";
  const code = "ABCDE-FGHJK.MNPQ-RSTV-WXYZ-0123";
  const pending = { code, approve: `${url}/#join=${code}`, expires_ms: t + 60 * MIN };
  let state: "none" | "pending" | "joined" = "none";
  const asked: unknown[] = [];
  const control = () => ({ url, ...(state === "pending" ? { pending } : state === "joined" ? { joined: url } : {}) });
  await page.route(/\/api\/setup(\/control)?(\?.*)?$/, async (r) => {
    const u = new URL(r.request().url());
    if (u.pathname === "/api/setup/control") {
      const body = r.request().postDataJSON() as { remote_input?: boolean };
      asked.push(body);
      // Joined already, the daemon only sets typing (at the machine).
      if (body.remote_input !== undefined) return r.fulfill({ json: { url, joined: url } });
      state = "pending";
      return r.fulfill({ json: { pending } });
    }
    return r.fulfill({ json: { control: control() } });
  });
  await context.route(`${url}/**`, (r) => r.fulfill({ body: "Arugula cloud" }));
  const tab = context.waitForEvent("page");
  await offer(page).locator("[data-hint-act]").click();
  await expect.poll(() => asked).toEqual([{ url }]);
  await expect.poll(async () => (await tab).url()).toBe(pending.approve);
  const signing = page.locator("[data-phone-signin]");
  await expect(signing).toContainText("Signing in");
  await expect(signing).toContainText("Finish in your browser. This page carries on by itself.");
  await expect(offer(page)).toHaveCount(0);

  // Added there: the phone's QR code, for the app, and what the phone can
  // do. Asked for at the machine, it's the owner's yes: it turns typing
  // from the phone on (Arugula #2320).
  state = "joined";
  const qr = page.locator("[data-phone-qr]");
  await expect(qr).toContainText("Open Arugula on your phone", { timeout: 10_000 });
  expect(asked).toEqual([{ url }, { remote_input: true }]);
  await expect(qr).toContainText("This turned on typing from your phone: you can answer this pane's prompt there");
  await expect(qr).toContainText("arugulad sharing remote-input off here turns it off");
  await expect(qr.getByRole("img", { name: "QR code for https://app.arugula.io" })).toBeVisible();
  await expect(qr).toContainText("app.arugula.io");
  // Shown the QR code, signed in: the signed-in toast won't offer it again.
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem("arugula.seen") ?? "{}")["seen:phone-joined"])).toBeTruthy();
  await qr.locator("[data-phone-done]").click();
  await expect(qr).toHaveCount(0);
});

test("once a day: dismissed, the same day's next wait says nothing; the next day's does", async ({ page }) => {
  await openFresh(page);
  const t = Date.now();
  await goneAt(page, t + 6 * MIN);
  await waits(page);
  await backAt(page, t + 13 * MIN);
  await expect(offer(page)).toBeVisible();
  await offer(page).locator("[data-hint-dismiss]").click();
  await expect(offer(page)).toHaveCount(0);

  // Away again, the same day: neither it nor the first wait's offer.
  await backAt(page, t + 19 * MIN);
  await page.waitForTimeout(1000);
  await expect(page.locator("[data-hint]")).toHaveCount(0);

  // The next day, still waiting.
  await backAt(page, t + 24 * 60 * MIN);
  await expect(offer(page)).toBeVisible();
});

test("a pointer passing over while they're away isn't them back: the window that keeps its focus (a VM's, a second screen's) still says it", async ({ page }) => {
  await openFresh(page);
  const t = Date.now();
  await goneAt(page, t + 6 * MIN);
  await waits(page);
  // The mouse crosses the window on its way to another app, twice.
  await passesOver(page, t + 8 * MIN);
  await passesOver(page, t + 11 * MIN);
  await page.waitForTimeout(500);
  await expect(page.locator("[data-hint]")).toHaveCount(0);

  // Back: 14 minutes since anyone clicked, typed or scrolled.
  await backAt(page, t + 14 * MIN);
  await expect(offer(page)).toContainText(/This waited 1[34] min for you/);
});

test("a finished turn waited for them too: Claude's turn ends done with the hooks on", async ({ page }) => {
  await openFresh(page);
  const t = Date.now();
  await goneAt(page, t + 6 * MIN);
  await waits(page, "done");
  await backAt(page, t + 13 * MIN);
  await expect(offer(page)).toContainText(/This waited 1[23] min for you\. Get this on your phone/);
});

test("the first wait while they're at the app says the phone at once (Arugula #2403): kept once the prompt's answered, and said once", async ({ page }) => {
  await openFresh(page);
  const pane = await waits(page);
  await expect(firstOffer(page)).toContainText("Answer these from your phone");
  await expect(firstOffer(page).locator("[data-hint-act]")).toHaveText("Sign in");
  // Short copy keeps its buttons on its line, × too.
  const line = (await firstOffer(page).locator(".hint-copy").boundingBox())!;
  const close = (await firstOffer(page).locator("[data-hint-dismiss]").boundingBox())!;
  expect(Math.abs(close.y + close.height / 2 - (line.y + line.height / 2))).toBeLessThan(6);
  await expect(offer(page)).toHaveCount(0);
  await expect(page.locator('[data-hint="push-device"]')).toHaveCount(0);

  // Answered in the terminal before it's read: it stays.
  const r = await fetch(`${base}/api/panes/${pane}/attention`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ state: "idle" }) });
  expect(r.ok).toBe(true);
  await expect.poll(() => page.evaluate((p) => window.__arugula.client.info(p)?.attention, pane)).toBe("idle");
  await page.waitForTimeout(500);
  await expect(firstOffer(page)).toBeVisible();

  // Answered (×): the next page's first wait says nothing of it.
  await firstOffer(page).locator("[data-hint-dismiss]").click();
  await expect(firstOffer(page)).toHaveCount(0);
  await page.reload();
  await expect.poll(() => page.evaluate(() => window.__arugula?.client.connected)).toBe(true);
  await waits(page, "done");
  await page.waitForTimeout(1000);
  await expect(page.locator("[data-hint]")).toHaveCount(0);
});

test("never on a joined machine", async ({ page }) => {
  await openFresh(page, true);
  const t = Date.now();
  await waits(page);
  await expect(firstOffer(page)).toHaveCount(0);
  await backAt(page, t + 7 * MIN);
  await page.waitForTimeout(1500);
  await expect(offer(page)).toHaveCount(0);
  await expect(firstOffer(page)).toHaveCount(0);
});

test("signed in, a prompt already waiting as the page opens gets the phone's QR code, not push's offer, once", async ({ page }) => {
  // Waiting before the page is there: the daemon's word.
  const all = (await (await fetch(`${base}/api/panes`)).json()) as { id: number }[];
  expect(all.length).toBeGreaterThan(0);
  const attention = (pane: number, state: string) =>
    fetch(`${base}/api/panes/${pane}/attention`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ state }) });
  for (const p of all) expect((await attention(p.id, "needs_input")).ok).toBe(true);
  await openFresh(page, true);
  const url = "https://control.arugula.io";
  await page.route(/\/api\/setup(\?.*)?$/, (r) => r.fulfill({ json: { control: { url, joined: url } } }));
  // A page the daemon doesn't take typing from (not at the machine): it
  // refuses, and the card says the phone watches, and how to type.
  let typing: unknown = null;
  await page.route(/\/api\/setup\/control$/, (r) => {
    typing = r.request().postDataJSON();
    return r.fulfill({ status: 403, json: { error: "whether people may type here through Arugula cloud is set on the machine itself" } });
  });
  await expect(joinedOffer(page)).toContainText("Answer these from your phone too");
  await expect(page.locator('[data-hint="push-device"]')).toHaveCount(0);

  // Answered in the terminal before it's read: it stays.
  for (const p of all) await attention(p.id, "idle");
  await expect.poll(() => page.evaluate(() => window.__arugula.client.state!.panes.some((p) => p.attention === "needs_input"))).toBe(false);
  await page.waitForTimeout(500);
  await expect(joinedOffer(page)).toBeVisible();

  await joinedOffer(page).locator("[data-hint-act]").click();
  const qr = page.locator("[data-phone-qr]");
  await expect(qr).toContainText("Open Arugula on your phone");
  await expect(qr.getByRole("img", { name: "QR code for https://app.arugula.io" })).toBeVisible();
  expect(typing).toEqual({ remote_input: true });
  await expect(qr).toContainText("there to watch");
  await expect(qr).toContainText("To answer and type from it, turn typing on at the machine: arugulad sharing remote-input on.");
  await expect(page.locator("[data-phone-signin]")).toHaveCount(0);
  await qr.locator("[data-phone-done]").click();
  await expect(qr).toHaveCount(0);

  // Seen: the next page's wait says nothing of it.
  await page.reload();
  await expect.poll(() => page.evaluate(() => window.__arugula?.client.connected)).toBe(true);
  await waits(page);
  await page.waitForTimeout(1000);
  await expect(joinedOffer(page)).toHaveCount(0);
});
