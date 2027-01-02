// First run v2's switch (Arugula #2448): in the desktop app on a machine with
// the `first-run-v2` file, the app tells its pages `__arugulaApp.firstRunV2`,
// and the daemon's first-start home is the new first run's screen, in the
// whole window (no rail, no sessions, no Your work). In the app without it,
// or in a plain browser, the home is today's Your work, unchanged. The
// daemon is as its first start left it, and the app is faked as
// control-dropped.spec.ts fakes it. This spec opts in to the first screen a
// person sees (`__arugulaFirstRun`), as your-work.spec.ts does.

import { spawn, type ChildProcess } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { closeContexts, open } from "./helpers";
import { ANY, daemonPort } from "./ports";

test.afterAll(closeContexts);

let APP = "";
let state = "";
let claude = "";
let daemon: ChildProcess | undefined;
test.use({ baseURL: async ({}, use) => use(APP) });

test.beforeAll(async () => {
  state = mkdtempSync(join(tmpdir(), "ilg-e2e-frv2-"));
  claude = mkdtempSync(join(tmpdir(), "ilg-e2e-frv2-claude-"));
  daemon = spawn("../target/debug/arugulad", ["--listen", ANY, "--shell", "bash --norc --noprofile"], {
    stdio: "ignore",
    env: { ...process.env, ARUGULA_STATE_DIR: state, CLAUDE_CONFIG_DIR: claude, CODEX_HOME: claude },
  });
  APP = `http://127.0.0.1:${await daemonPort(state, daemon)}`;
});

test.afterAll(() => {
  daemon?.kill("SIGKILL");
  for (const d of [state, claude]) if (d) rmSync(d, { recursive: true, force: true });
});

/** The page as the app's window opens it, or a plain browser's (`app`
 * null). */
async function at(page: Page, app: Record<string, unknown> | null) {
  await page.addInitScript((app) => Object.assign(window, { __arugulaFirstRun: true }, app ? { __arugulaApp: app } : {}), app);
  await open(page);
}

test("switch on, in the app: the first-start home is the new first run, with nowhere else to go", async ({ page }) => {
  await at(page, { name: "Arugula app on test-mac", signedIn: false, firstRunV2: true });
  await expect(page.locator("[data-first-run-v2]")).toBeVisible();
  await expect(page.locator("[data-your-work-home]")).toHaveCount(0);
  await expect(page.locator(".ws-rail, [data-open-sessions], [data-tab-id]")).toHaveCount(0);
});

for (const [name, app] of [
  ["switch off, in the app", { name: "Arugula app on test-mac", signedIn: false }],
  ["a plain browser", null],
] as const) {
  test(`${name}: the first-start home is today's Your work`, async ({ page }) => {
    await at(page, app);
    await expect(page.locator("[data-your-work-home] .page-head h1")).toHaveText("Your work");
    await expect(page.locator("[data-first-run-v2]")).toHaveCount(0);
  });
}

// Arugula #2449: the new first run's one step is Continue with GitHub. It
// starts the machine's join and hands its link to the app, which signs in
// in a window of its own (crates/desktop/src/signin_window.rs); once the
// machine's in, it hands over its control instead. The app and control are
// faked: the join's answer and the app's command.
for (const joined of [false, true]) {
  test(`switch on: Continue with GitHub hands the app ${joined ? "its control, once the machine's in" : "the machine's join link"}`, async ({ page }) => {
    const approve = "https://control.test/#join=ABCD-EFGH.JKMN-PQRS-TVWX-YZ01";
    await page.route(/\/api\/setup(\?|$)/, async (r) => {
      if (!new URL(r.request().url()).search.includes("part=control")) return r.fallback();
      return r.fulfill({ json: { control: joined ? { url: "https://control.test", joined: "https://control.test/" } : { url: "https://control.test" } } });
    });
    const asked: unknown[] = [];
    await page.route(/\/api\/setup\/control$/, (r) => {
      asked.push(r.request().postDataJSON());
      return r.fulfill({ json: { pending: { approve, code: "ABCD-EFGH", expires_ms: Date.now() + 60_000 } } });
    });
    await page.addInitScript(() => {
      const calls: unknown[] = [];
      Object.assign(window, { __calls: calls, __TAURI__: { core: { invoke: (cmd: string, args: unknown) => (calls.push([cmd, args]), Promise.resolve()) } } });
    });
    await at(page, { name: "Arugula app on test-mac", signedIn: false, firstRunV2: true });
    const go = page.locator("[data-first-run-github]");
    await expect(go).toHaveText("Continue with GitHub");
    await go.click();
    await expect(go).toHaveText("Open it again");
    const calls = await page.evaluate(() => (window as unknown as { __calls: [string, unknown][] }).__calls);
    expect(calls.filter(([cmd]) => cmd === "first_run_signin")).toEqual([
      ["first_run_signin", { url: joined ? "https://control.test" : approve }],
    ]);
    expect(asked).toEqual(joined ? [] : [{ url: "https://control.test" }]);
    await expect(page.locator("[data-first-run-error]")).toHaveCount(0);
  });
}

// Arugula #2450: once the sign-in is in, the app waits for the machine's
// join to land before the window goes on, and tells the page so
// (signin_window.rs' FINISHING): it says "Finishing sign-in…", with nothing
// to press meanwhile.
test("switch on: while the app finishes the sign-in, the page says so", async ({ page }) => {
  await at(page, { name: "Arugula app on test-mac", signedIn: false, firstRunV2: true });
  const go = page.locator("[data-first-run-github]");
  await expect(go).toBeEnabled();
  // Said again until it's heard: the page may still be settling its first render.
  await expect
    .poll(async () => {
      await page.evaluate(() => window.dispatchEvent(new Event("arugula:signin-finishing")));
      return page.locator("[data-first-run-v2]").textContent();
    })
    .toContain("Finishing sign-in…");
  await expect(go).toBeDisabled();
  await expect(go).toHaveAttribute("data-first-run-finishing", "");
});
