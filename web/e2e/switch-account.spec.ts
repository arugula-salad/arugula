// "Sign in as someone else" (Arugula #1872): signing out of the platform
// page left the hub's session, so the next sign-in hopped to the hub and
// came straight back as the same account. Now your picture's menu (and Go
// to…) signs out of the hub too (`POST /api/app/signout?hub=true`, the
// cloud's app_signin_wire tests that it ends the hub's session) and goes to
// control's page to sign in, saying `pick`, where Sign in with GitHub asks
// GitHub which account (`reauth=true`, GitHub's `prompt=select_account`).
// Plain "Sign out" signs out of the hub too, but GitHub isn't asked to
// pick: the app reloads, signed out, until you sign in again. The app is
// #971's fixture page (move-to-project-page.tsx) with this spec's answers;
// control's page is the suite daemon's shell, told it's control.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const CONTROL = "https://control.arugula.io";
const ME = "prj_aaaa0001";

/** The app signed in, its hub `CONTROL`, and each sign-out it sends. */
async function openApp(page: Page) {
  const signouts: string[] = [];
  const json = (body: unknown, status = 200) => ({ status, contentType: "application/json", headers: { "x-arugula-hub": CONTROL }, body: JSON.stringify(body) });
  await page.route(/\/api\//, (r) => r.fulfill(json({ error: "not here" }, 404)));
  await page.route(/\/api\/projects$/, (r) =>
    r.fulfill(json({ me: { account: "acct_a", login: "sam", name: "Sam" }, projects: [{ id: ME, name: "Default", owner: { kind: "personal" }, team: null }], hosted: false })),
  );
  await page.route(/\/api\/app\/signout/, (r) => {
    signouts.push(`${r.request().method()} ${new URL(r.request().url()).search}`);
    return r.fulfill({ status: 204 });
  });
  await page.context().route(`${CONTROL}/**`, (r) => r.fulfill({ contentType: "text/html", body: "<!doctype html><title>control</title><p data-control-stand-in>control</p>" }));
  const body = await fixturePage("./move-to-project-page.tsx");
  await page.route(/\/settings/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto("/settings");
  await expect(page.locator("h1")).toHaveText("Settings");
  return signouts;
}

const menuItem = async (page: Page, label: string) => {
  await page.locator("[data-rail] [data-signed-in-as]").click();
  return page.getByRole("menuitem", { name: label, exact: true });
};

/** `#platform-signin=`'s query. */
const signinOf = (url: string) => {
  const m = /#platform-signin=([A-Za-z0-9_-]+)$/.exec(url);
  return m ? Object.fromEntries(new URLSearchParams(Buffer.from(m[1], "base64url").toString())) : null;
};

test("Sign in as someone else signs out of the hub too, and goes to control's page to sign in, saying pick", async ({ page }) => {
  const signouts = await openApp(page);
  const here = page.url();
  await (await menuItem(page, "Sign in as someone else")).click();
  await expect(page.locator("[data-control-stand-in]")).toBeVisible();
  expect(signouts).toEqual(["POST ?hub=true"]);
  expect(page.url().startsWith(`${CONTROL}/#platform-signin=`), page.url()).toBe(true);
  const q = signinOf(page.url())!;
  expect(q.return).toBe(here);
  expect(q.pick).toBe("1");
  expect(q.challenge).toMatch(/^[A-Za-z0-9_-]{43}$/);
  expect(q.state).toMatch(/^[A-Za-z0-9_-]{16,64}$/);
});

test("Sign out signs out of the hub too, and stays on the app, signed out", async ({ page }) => {
  const signouts = await openApp(page);
  await (await menuItem(page, "Sign out")).click();
  await expect.poll(() => signouts).toEqual(["POST ?hub=true"]);
  await page.waitForTimeout(300);
  expect(new URL(page.url()).origin).not.toBe(CONTROL);
});

test("Go to… has it too", async ({ page }) => {
  const signouts = await openApp(page);
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("Sign in as someone");
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-control-stand-in]")).toBeVisible();
  expect(signouts).toEqual(["POST ?hub=true"]);
  expect(signinOf(page.url())?.pick).toBe("1");
});

/** Control's page, signed out, with GitHub to sign in with. */
async function asSignedOutControl(page: Page) {
  await page.route(/\/control\.json$/, (r) =>
    r.fulfill({ contentType: "application/json", body: JSON.stringify({ control: true, url: new URL(r.request().url()).origin, github: true, passkeys: false }) }),
  );
  await page.route(/\/api\/me$/, (r) => r.fulfill({ status: 401, contentType: "application/json", body: JSON.stringify({ error: "signed out" }) }));
}

const packed = (q: Record<string, string>) => Buffer.from(new URLSearchParams(q).toString()).toString("base64url");

test("control's page: Sign in with GitHub asks which account when the app said pick, and not otherwise", async ({ page }) => {
  await asSignedOutControl(page);
  const q = { return: "http://app.test/settings", challenge: "c".repeat(43), state: "state-0123456789ab" };
  const github = page.locator('[data-signin="github"]');

  await page.goto(`/#platform-signin=${packed({ ...q, pick: "1" })}`);
  await expect(github).toHaveAttribute("href", /^\/auth\/github\?reauth=true&next=/);
  // Back to the app's sign-in once signed in, with its question.
  const next = new URL((await github.getAttribute("href"))!, "http://x").searchParams.get("next");
  expect(next).toBe(`/#platform-signin=${packed({ ...q, pick: "1" })}`);

  // A plain hop from the app (no session on the hub): GitHub as before.
  await page.goto(`/#platform-signin=${packed(q)}`);
  await page.reload();
  await expect(github).toHaveAttribute("href", /^\/auth\/github\?next=/);
});
