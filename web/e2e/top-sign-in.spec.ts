// Arugula #2076: on a machine in no account, the owner's top bar has Sign in,
// on every place, and a click is the phone offer's one-click join (#1405):
// the cloud's tab, where they click Add, and this page carries on by itself.
// Joined, it's gone. The test daemon is in no account, so these answer
// `control_state` and the join themselves, as hints-phone and
// control-dropped do.

import { expect, test, type Page } from "@playwright/test";
import { reset } from "./helpers";

const CONTROL = "https://control.arugula.io";
const signIn = (page: Page) => page.locator("[data-top] [data-top-sign-in]");

/** `/api/host`'s `control_state` from `state()`, read on each ask. */
async function standing(page: Page, state: () => object) {
  await page.route("**/api/host", async (r) => {
    const res = await r.fetch();
    await r.fulfill({ response: res, json: { ...(await res.json()), control_state: state() } });
  });
}

test.afterEach(({ page }) => page.unrouteAll({ behavior: "ignoreErrors" }));

test("in no account: Sign in on every place, and it joins in the cloud's tab; joined, it's gone", async ({ page, context }) => {
  const code = "ABCDE-FGHJK.MNPQ-RSTV-WXYZ-0123";
  const pending = { code, approve: `${CONTROL}/#join=${code}`, expires_ms: Date.now() + 3_600_000 };
  let joined = false;
  let asked: unknown = null;
  await standing(page, () => (joined ? { state: "joined", url: CONTROL, kind: "account", connected: true } : { state: "not_joined" }));
  await page.route(/\/api\/setup(\/control)?(\?.*)?$/, async (r) => {
    const u = new URL(r.request().url());
    if (u.pathname === "/api/setup/control") {
      asked = r.request().postDataJSON();
      return r.fulfill({ json: { pending } });
    }
    return r.fulfill({ json: { control: { url: CONTROL, ...(joined ? { joined: CONTROL } : asked ? { pending } : {}) } } });
  });
  await context.route(`${CONTROL}/**`, (r) => r.fulfill({ body: "Arugula cloud" }));
  await reset(page);

  // The top bar's own button, on the panes and on Settings.
  await expect(signIn(page)).toHaveText("Sign in");
  await expect(signIn(page)).toHaveClass(/k-top-act/);
  // Settings draws a bar of its own, over the panes' (app-bar.tsx).
  await page.locator("[data-rail] [data-open-settings]").click();
  await expect(page.locator("[data-settings-page] [data-top] [data-top-sign-in]")).toHaveText("Sign in");
  await page.locator("[data-rail] [data-open-machines]").first().click();
  await expect(page.locator("[data-settings-page]")).toHaveCount(0);

  // A click: the join, in a tab of its own, and the page waits for it.
  const tab = context.waitForEvent("page");
  await signIn(page).click();
  await expect.poll(() => asked).toEqual({ url: CONTROL });
  await expect.poll(async () => (await tab).url()).toBe(pending.approve);
  const signing = page.locator("[data-phone-signin]");
  await expect(signing).toContainText("Finish in your browser. This page carries on by itself.");

  // Added there: done, with no phone's QR code, and Sign in is gone.
  joined = true;
  await expect(signing).toHaveCount(0, { timeout: 10_000 });
  await expect(page.locator("[data-phone-qr]")).toHaveCount(0);
  await expect(signIn(page)).toHaveCount(0, { timeout: 10_000 });
});

test("a joined machine has no Sign in", async ({ page }) => {
  await standing(page, () => ({ state: "joined", url: CONTROL, kind: "account", connected: true }));
  await reset(page);
  await expect(page.locator("[data-top] [data-open-palette]")).toBeVisible();
  await page.waitForTimeout(500);
  await expect(signIn(page)).toHaveCount(0);
});

test("a machine control dropped has its banner's Join again, not Sign in", async ({ page }) => {
  await standing(page, () => ({ state: "dropped", url: CONTROL, kind: "account", connected: false, dropped_ms: Date.now() }));
  await reset(page);
  await expect(page.locator("[data-control-dropped]")).toBeVisible();
  await expect(signIn(page)).toHaveCount(0);
});
