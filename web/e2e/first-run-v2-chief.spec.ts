// First run v2's first conversation (Arugula #2451), on the app's frame
// (app-frame-page.tsx) over the suite's daemon, with the reader's one
// project a personal one whose staff room is made up in the page. With the
// switch on (#2448's, the desktop app's `__arugulaApp.firstRunV2`, faked here as control-dropped.spec.ts fakes the app) the chief of staff's chat
// fills the window, with no rail, bar or Go to; its ready line, or the
// person's "Open the full app", moves it into the Overview's panel, with
// the full app around it, for good. With the switch off, the page is
// today's: the Overview, its rail and its panel. After the move, First run
// v2's walkthrough (#2453) starts over the full app, once.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";
import { P, serve } from "./overview-fixture";

test.use({ viewport: { width: 1440, height: 900 } });

// #2452's ready post (recipes/cos-first-run.md), with its signal.
const READY = { text: "You're set up. The full app is ready, and I'm in the sidebar whenever you need me.\nAll set: your board is up and your repo is linked.", signal: "first_run_ready" };
// The same words with no signal: a chief of staff that paraphrases, or says it early, moves nothing.
const WORDS = { text: READY.text };

/** The app at the reader's personal project, the switch `on` or off;
 * `late`: a new account's, whose project isn't listed yet. */
async function open(page: Page, on: boolean, late = false) {
  await reset(page);
  await serve(page);
  const body = await fixturePage("./app-frame-page.tsx", { appLast: true });
  await page.route(new RegExp(`/p/${P}`), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.addInitScript(
    ({ P, on, late }) => {
      const w = window as unknown as { __projectList: unknown[]; __inbox: unknown[] };
      w.__projectList = late ? [] : [{ id: P, name: "Default", owner: { kind: "personal" }, team: null }];
      w.__inbox = [];
      if (on) Object.assign(window, { __arugulaApp: { name: "Arugula app on test-mac", signedIn: true, firstRunV2: true } });
    },
    { P, on, late },
  );
  await page.goto(`/p/${P}`);
  await staffRoom(page);
}

/** The reader's home staff room, led by a chief of staff on geek, its
 * messages in `window.__said`; `say` adds one of the chief of staff's. */
async function staffRoom(page: Page) {
  await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
  await page.evaluate(() => {
    const room = { id: "dm_cos", kind: "dm", team: null, name: "Chief of staff", machine: null, machine_name: null, target: null, project: "personal", with: null, others: [], private: false, last: 1, read: 1, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: { machine: "m_geek", machine_name: "geek", session: "Chief of staff" } };
    const msg = (seq: number, text: string, more = {}) => ({ seq, at: Date.now(), author: "acct_a", name: "Sam's agent on geek", text, quote: null, pane: null, mentions: [], edited: null, deleted: null, imported: null, agent: { machine: "m_geek", machine_name: "geek" }, reactions: [], files: [], pinned: false, ...more });
    const w = window as unknown as { __said: unknown[]; __say(m: { text: string; signal?: string }): void };
    w.__said = [msg(1, "Hi, I'm your chief of staff. What are you working on?")];
    const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
    const before = window.fetch;
    window.fetch = async (input, init) => {
      const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
      if (url.pathname === "/api/chat/rooms/dm_cos/messages") {
        const after = Number(url.searchParams.get("after") ?? 0);
        return json({ room, messages: w.__said.filter((m) => (m as { seq: number }).seq > after), more: false });
      }
      return before(input, init);
    };
    const c = (window as unknown as { __chat: { on: boolean | null; rooms: unknown[]; emit(): void; heard(ev: unknown): void } }).__chat;
    w.__say = ({ text, signal }) => {
      w.__said.push(msg(w.__said.length + 1, text, signal ? { signal } : {}));
      c.heard({ type: "message", room: "dm_cos", seq: w.__said.length });
    };
    c.on = true;
    c.rooms = [...c.rooms, room];
    c.emit();
  });
}

const whole = (page: Page) => page.locator("[data-first-run]");
const rail = (page: Page) => page.locator("[data-rail]");
const panel = (page: Page) => page.locator("[data-overview] [data-kit=panel]");

async function fillsTheWindow(page: Page) {
  await expect(whole(page)).toBeVisible({ timeout: 20_000 });
  await expect(whole(page).locator("[data-panel-head]")).toContainText("Chief of staff");
  await expect(whole(page).locator('[data-ov-staff="dm_cos"]')).toContainText("What are you working on?");
  // No side doors: no rail, no bar, no Overview, and ⌘K opens nothing.
  await expect(rail(page)).toHaveCount(0);
  await expect(page.locator("[data-platform-bar]")).toHaveCount(0);
  await expect(page.locator("[data-overview]")).toHaveCount(0);
  const box = await whole(page).locator("[data-first-run-chat]").boundingBox();
  expect(box!.height).toBeGreaterThan(800);
}

async function inThePanel(page: Page) {
  await expect(whole(page)).toHaveCount(0);
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await expect(rail(page)).toBeVisible();
  await expect(panel(page).locator('[data-ov-staff="dm_cos"]')).toContainText("What are you working on?");
}

test("switch on: the first conversation fills the window, then moves into the panel when the chief of staff says it's ready (Arugula #2451)", async ({ page }) => {
  await open(page, true);
  await fillsTheWindow(page);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.locator("[data-goto]")).toHaveCount(0);

  // Words alone aren't the signal.
  await page.evaluate((t) => (window as unknown as { __say(m: unknown): void }).__say(t), WORDS);
  await expect(whole(page).locator('[data-ov-staff="dm_cos"]')).toContainText("The full app is ready");
  await page.waitForTimeout(2000);
  await expect(whole(page)).toBeVisible();

  await page.evaluate((t) => (window as unknown as { __say(m: unknown): void }).__say(t), READY);
  await inThePanel(page);
  await expect(panel(page)).toContainText("All set");
  await expect(page).toHaveURL(new RegExp(`/p/${P}`));

  // For good: the account's prefs keep it.
  await page.reload();
  await staffRoom(page);
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await expect(whole(page)).toHaveCount(0);
});

test("switch on: the person's own Open the full app moves it (Arugula #2451)", async ({ page }) => {
  await open(page, true);
  await fillsTheWindow(page);
  await whole(page).locator("[data-first-run-ready]").click();
  await inThePanel(page);
});

test("switch on: a new account's project listed late holds the window, no full app, until it's there (Arugula #2451)", async ({ page }) => {
  await open(page, true, true);
  const hold = page.locator("[data-first-run-hold]");
  await expect(hold).toContainText("Getting your chief of staff ready");
  await expect(rail(page)).toHaveCount(0);
  await expect(page.locator("[data-overview]")).toHaveCount(0);
  await expect(page.locator("[data-platform-bar]")).toHaveCount(0);
  await page.evaluate((P) => void ((window as unknown as { __projectList: unknown[] }).__projectList = [{ id: P, name: "Default", owner: { kind: "personal" }, team: null }]), P);
  await fillsTheWindow(page);
  await expect(hold).toHaveCount(0);
});

test("switch off: the app opens as today, on the Overview with its rail and panel (Arugula #2451)", async ({ page }) => {
  await open(page, false);
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await expect(rail(page)).toBeVisible();
  await expect(page.locator("[data-platform-bar]").first()).toBeVisible();
  await expect(panel(page).locator('[data-ov-staff="dm_cos"]')).toContainText("What are you working on?");
  // The chief of staff's ready line changes nothing.
  await page.evaluate((t) => (window as unknown as { __say(m: unknown): void }).__say(t), READY);
  await expect(panel(page)).toContainText("All set");
  await expect(whole(page)).toHaveCount(0);
});

test("switch on: after the move, First run v2's walkthrough, then never again (Arugula #2453)", async ({ page }) => {
  const card = page.locator("[data-walkthrough]");
  await open(page, true);
  await fillsTheWindow(page);
  // Not over the first conversation's window.
  await page.waitForTimeout(1500);
  await expect(card).toHaveCount(0);
  await page.evaluate((t) => (window as unknown as { __say(m: unknown): void }).__say(t), READY);
  await inThePanel(page);
  await expect(card).toHaveAttribute("data-walkthrough", "overview", { timeout: 10_000 });
  await card.locator("[data-walk-next]").click();
  // The chief of staff's step points at the panel it moved into.
  await expect(card).toHaveAttribute("data-walkthrough", "chief");
  await expect(panel(page)).toHaveAttribute("data-walk-here", "");
  await card.locator("[data-walk-skip]").click();
  await expect(card).toHaveCount(0);

  await page.reload();
  await staffRoom(page);
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await page.waitForTimeout(2000);
  await expect(card).toHaveCount(0);
});
