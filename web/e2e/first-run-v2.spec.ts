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
