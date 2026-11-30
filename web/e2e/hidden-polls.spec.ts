// Polls that rest while the page is hidden (Arugula #1656). A tab left in
// the background used to read the hub on a timer for nobody: the app's
// machine list (`/api/directory`) every 10 s, chat's presence beat every
// 15 s, control's page every 10 s, a cloud workspace being made every 5 s.
// Now a hidden page sends none of them, and reads at once when it's shown
// again. Presence says it's idle once on the way out, then beats no more;
// by control's rule that doesn't make the person away, so a tab hidden for
// a moment doesn't flap (the last test). On the fixture page (hidden-polls-page.tsx); this spec answers every call.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

/** Every call the page makes, by path, and presence's beats' bodies. */
async function open(page: Page, run: string) {
  const calls: Record<string, number> = {};
  /** Each beat, with when the page sent it (its clock). */
  const beats: { idle: boolean; at: number }[] = [];
  const json = (body: unknown, status = 200) => ({ status, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/(api|auth|\.well-known)\//, async (r) => {
    const path = new URL(r.request().url()).pathname;
    calls[path] = (calls[path] ?? 0) + 1;
    if (path === "/api/directory") return r.fulfill(json({ daemons: [] }));
    if (path === "/api/app/config") return r.fulfill(json({}));
    if (path === "/api/me") return r.fulfill(json({ account: "acc_me", login: "me", root: "dev_root", passkeys: 0 }));
    if (path === "/api/chat/presence") {
      beats.push({ ...JSON.parse(r.request().postData() ?? "{}"), at: await page.evaluate(() => Date.now()) });
      return r.fulfill(json({ people: [], machines_online: [], mode: "auto" }));
    }
    if (path === "/api/projects/prj_1/workspaces/hw_1") return r.fulfill(json({ id: "hw_1", name: "dev", state: "creating" }));
    if (path === "/api/projects/prj_1/transcripts") return r.fulfill(json({ transcripts: [] }));
    return r.fulfill(json({ error: "not here" }, 404));
  });
  await page.clock.install();
  const body = await fixturePage("./hidden-polls-page.tsx");
  await page.route(/\/hidden-polls(\?|$)/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/hidden-polls?run=${run}`);
  return { calls, beats };
}

/** The page hidden or shown, as a browser says it. */
const show = (page: Page, state: "hidden" | "visible") =>
  page.evaluate((state) => {
    Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
    Object.defineProperty(document, "hidden", { value: state === "hidden", configurable: true });
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  }, state);

/** A poll of `path` every `every` ms: on while shown, none while hidden,
 * and one within a second of being shown again. */
async function rests(page: Page, calls: Record<string, number>, path: string, every: number) {
  const n = () => calls[path] ?? 0;
  await expect.poll(n).toBe(1);
  await page.clock.runFor(every);
  await expect.poll(n).toBe(2);

  await show(page, "hidden");
  await page.clock.runFor(every * 12);
  await page.waitForTimeout(300);
  expect(n()).toBe(2);

  await show(page, "visible");
  await page.clock.runFor(1000);
  await expect.poll(n).toBe(3);
  // And on as before.
  await page.clock.runFor(every);
  await expect.poll(n).toBe(4);
}

test("the app's machine list isn't read while the page is hidden, and is at once when it's shown", async ({ page }) => {
  const { calls } = await open(page, "app");
  await rests(page, calls, "/api/directory", 10_000);
});

test("presence says idle once when the page is hidden, then beats no more until it's shown", async ({ page }) => {
  const { beats } = await open(page, "presence");
  await expect.poll(() => beats.length).toBe(1);
  await page.clock.runFor(15_000);
  await expect.poll(() => beats.length).toBe(2);
  expect(beats.map((b) => b.idle)).toEqual([false, false]);

  await show(page, "hidden");
  await expect.poll(() => beats.length).toBe(3);
  expect(beats[2].idle).toBe(true);
  await page.clock.runFor(15_000 * 8);
  await page.waitForTimeout(300);
  expect(beats).toHaveLength(3);

  await show(page, "visible");
  await page.clock.runFor(1000);
  await expect.poll(() => beats.length).toBe(4);
  expect(beats[3].idle).toBe(false);
  await page.clock.runFor(15_000);
  await expect.poll(() => beats.length).toBe(5);
});

test("control's page doesn't read its directory while hidden, and does at once when it's shown", async ({ page }) => {
  const { calls } = await open(page, "control");
  await rests(page, calls, "/api/directory", 10_000);
});

test("a cloud workspace being made isn't looked at while its page is hidden, and is at once when it's shown", async ({ page }) => {
  const { calls } = await open(page, "hosted");
  await rests(page, calls, "/api/projects/prj_1/workspaces/hw_1", 5000);
});

test("a hidden page stays active by control's rule until ten minutes after its last active beat", async ({ page }) => {
  const { beats } = await open(page, "presence");
  // Control's rule (the cloud's platform-chat people.rs `state_of` and
  // db `chat_beat`): a beat that isn't idle moves the person's `active` on,
  // an idle one leaves it; active within ten minutes of it, away after. The
  // open event stream keeps them seen meanwhile (not played here).
  const state = async () => {
    const now = await page.evaluate(() => Date.now());
    const active = Math.max(0, ...beats.filter((b) => !b.idle).map((b) => b.at));
    return now - active <= 10 * 60_000 ? "active" : "away";
  };
  await expect.poll(() => beats.length).toBe(1);
  await page.clock.runFor(15_000);
  await expect.poll(() => beats.length).toBe(2);

  // Hidden for half a minute, as for a glance at another app: active
  // throughout, and on.
  await show(page, "hidden");
  await expect.poll(() => beats.length).toBe(3);
  expect(beats[2].idle).toBe(true);
  expect(await state()).toBe("active");
  await page.clock.runFor(30_000);
  expect(await state()).toBe("active");
  await show(page, "visible");
  await page.clock.runFor(1000);
  await expect.poll(() => beats.length).toBe(4);
  expect(beats[3].idle).toBe(false);
  expect(await state()).toBe("active");

  // Hidden for long: still active at nine minutes, away by ten and a half.
  await show(page, "hidden");
  await expect.poll(() => beats.length).toBe(5);
  await page.clock.runFor(9 * 60_000);
  expect(await state()).toBe("active");
  await page.clock.runFor(90_000);
  expect(await state()).toBe("away");
  expect(beats).toHaveLength(5);
});
