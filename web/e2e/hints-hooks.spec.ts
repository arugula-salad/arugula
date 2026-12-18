// The hooks offer (https://app.arugula.io/issues/iss_fa949b979b607ef8f0414cbe674ab33b,
// the onboarding prototype's 4a): Claude Code waits at a permission prompt
// in a terminal none of Arugula's hooks has spoken from, and Claude Code's
// settings lack them: a chip in that pane's header, "Answer these from
// anywhere". Turn on runs `POST /api/setup/hooks` (the hooks alone) and
// the status pill names the file it changed. Answered, Turn on or ×, it
// doesn't come back. Never on Codex: the daemon's `unhooked` is Claude
// Code's alone. Once they're in, the same pane's Claude Code, started
// before them, says they apply from its next start, and Restart Claude
// asks the daemon to start it again there (`POST /api/panes/N/restart-agent`,
// Arugula #2164). The offer comes in place of a chip or a toast on screen
// instead of waiting behind it: one said already (the mark's) is gone, and
// one seen only once answered (the phone's introduction) comes back after.
// Then the long pills, a phone's 360px wide: they wrap.
//
// Claude Code here is `sleep` under the name `claude` (the daemon knows a
// pane's program by its name), its prompt the pane's attention set through
// the API, and the daemon's setup answers are stood in for: nothing writes
// to this machine's ~/.claude. Hints keep quiet under a test runner unless
// a spec asks (hints/index.ts): this one does, `__arugulaHints`.

import { mkdtempSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { closeContexts, panes, reset, SLEEP, type } from "./helpers";
import type { PaneId } from "../src/shared/proto";

test.afterAll(closeContexts);

/** `claude` and `codex`, each `sleep` by another name. */
let bin = "";
test.beforeAll(() => {
  bin = mkdtempSync(join(tmpdir(), "arugula-e2e-hints-hooks-"));
  for (const name of ["claude", "codex"]) symlinkSync(SLEEP, join(bin, name));
});
test.afterAll(() => rmSync(bin, { recursive: true, force: true }));

const SAID = "Added Arugula's hooks to ~/.claude/settings.json: a terminal Claude's questions and permission prompts come to cards here and on your phone, from its next start.";

/** Hints on (the port's and the mark's seen already), and the daemon's
 * setup as a machine whose Claude Code lacks the hooks. Counts the clicks'
 * requests. */
async function setUp(page: Page, o: { mark?: boolean } = {}) {
  await page.addInitScript((mark) => {
    Object.assign(window, { __arugulaHints: true });
    const seen = mark ? { "seen:port-listening": 1 } : { "seen:command-mark": 1, "seen:port-listening": 1 };
    if (!localStorage.getItem("arugula.seen")) localStorage.setItem("arugula.seen", JSON.stringify(seen));
  }, !!o.mark);
  await page.route(/\/api\/setup\?part=agents$/, (r) => r.fulfill({ json: { claude: { installed: true, tools: true, hooks: false }, adapters: [] } }));
  const posted: string[] = [];
  await page.route(/\/api\/setup\/(hooks|agents\/claude|claude)$/, (r) => {
    posted.push(new URL(r.request().url()).pathname);
    return r.fulfill({ json: { ok: true, done: [SAID] } });
  });
  await page.route(/\/api\/panes\/\d+\/restart-agent$/, (r) => {
    posted.push(new URL(r.request().url()).pathname);
    return r.fulfill({ json: {} });
  });
  return posted;
}

/** `name` started in `pane`, known to the daemon by that name. */
async function start(page: Page, pane: PaneId, name: string) {
  await type(page, pane, `${join(bin, name)} 600\n`);
  await expect.poll(() => page.evaluate((p) => window.__arugula.client.info(p)?.command ?? "", pane)).toContain(name);
}

/** It waits for an answer (a permission prompt), as the daemon says, or
 * (`state`) it's at something else. */
async function waits(page: Page, pane: PaneId, state = "needs_input") {
  await page.evaluate(
    ([p, state]) => fetch(`/api/panes/${p}/attention`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ state }) }),
    [pane, state] as const,
  );
  await expect.poll(() => page.evaluate((p) => window.__arugula.client.info(p)?.attention, pane)).toBe(state);
}

/** No hint comes while someone types in a pane: the daemon's `typing` holds
 * 5 s after the keys that started it. */
const AFTER_TYPING = { timeout: 10_000 };

const chipOf = (page: Page, pane: PaneId, id = "claude-hooks") => page.locator(`[data-pane-header="${pane}"] [data-hint="${id}"]`);
const seen = (page: Page) => page.evaluate(() => "seen:claude-hooks" in JSON.parse(localStorage.getItem("arugula.seen") ?? "{}"));

test("Claude Code waiting without hooks: Turn on adds them and says where, once", async ({ page }) => {
  const posted = await setUp(page);
  await reset(page);
  const [pane] = await panes(page);
  await start(page, pane, "claude");
  await expect.poll(() => page.evaluate((p) => window.__arugula.client.info(p)?.unhooked, pane)).toBe(true);
  // Running, not waiting: nothing yet.
  await page.waitForTimeout(500);
  await expect(chipOf(page, pane)).toHaveCount(0);

  await waits(page, pane);
  const chip = chipOf(page, pane);
  await expect(chip).toBeVisible(AFTER_TYPING);
  await expect(chip.locator(".hint-copy")).toHaveText("Answer these from anywhere");

  // Arugula #2399: the daemon reads the prompt off Claude Code's screen, and
  // a frame drawn in pieces can say it's working a moment. The chip stays
  // through that, and through the prompt answered in the terminal: until
  // it's answered here, or that Claude Code is gone.
  await waits(page, pane, "working");
  await page.waitForTimeout(500);
  await expect(chip).toBeVisible();
  await waits(page, pane, "idle");
  await page.waitForTimeout(500);
  await expect(chip).toBeVisible();
  expect(await seen(page)).toBe(false);

  await chip.getByRole("button", { name: "Turn on" }).click();
  await expect(chip).toHaveCount(0);
  // The hooks alone: not the adapter, not the MCP server.
  await expect.poll(() => posted).toEqual(["/api/setup/hooks"]);
  // Good news, in the pill's plain tone, not an error's red: what changed
  // for the person first, the file it changed on hover.
  const pill = page.locator("#status");
  await expect(pill).toHaveText("Claude Code's prompts now come to cards here and on your phone.");
  await expect(pill).toHaveClass("said");
  await expect(pill).toHaveAttribute("title", SAID);
  expect(await seen(page)).toBe(true);

  // This Claude Code started before them: they apply from its next start,
  // and only the click starts it again.
  const restart = chipOf(page, pane, "claude-hooks-restart");
  await expect(restart).toBeVisible(AFTER_TYPING);
  await expect(restart.locator(".hint-copy")).toHaveText("Hooks apply from Claude's next start");
  expect(posted).toEqual(["/api/setup/hooks"]);
  await restart.getByRole("button", { name: "Restart Claude" }).click();
  await expect.poll(() => posted).toEqual(["/api/setup/hooks", `/api/panes/${pane}/restart-agent`]);
  await expect(restart).toHaveCount(0);

  // Answered: not again, at the next prompt or after a reload.
  await reset(page);
  const [again] = await panes(page);
  await start(page, again, "claude");
  await waits(page, again);
  await page.waitForTimeout(1000);
  await expect(chipOf(page, again)).toHaveCount(0);
});

test("it goes when its Claude Code does, and comes at the next prompt", async ({ page }) => {
  await setUp(page);
  await reset(page);
  const [pane] = await panes(page);
  await start(page, pane, "claude");
  await waits(page, pane);
  await expect(chipOf(page, pane)).toBeVisible(AFTER_TYPING);
  // Claude Code quits (Ctrl-C, here sleep's): nothing to offer it for, and
  // not answered, so it isn't seen.
  await page.evaluate((p) => window.__arugula.client.api(`/api/panes/${p}/send`, { text: "\u0003" }), pane);
  await expect.poll(() => page.evaluate((p) => window.__arugula.client.info(p)?.unhooked ?? false, pane)).toBe(false);
  await expect(chipOf(page, pane)).toHaveCount(0);
  expect(await seen(page)).toBe(false);
  await start(page, pane, "claude");
  await waits(page, pane);
  await expect(chipOf(page, pane)).toBeVisible(AFTER_TYPING);
});

test("never on Codex; × puts it away for good", async ({ page }) => {
  await setUp(page);
  await reset(page);
  const [pane] = await panes(page);
  await start(page, pane, "codex");
  await waits(page, pane);
  await page.waitForTimeout(1000);
  await expect(chipOf(page, pane)).toHaveCount(0);
  expect(await page.evaluate((p) => window.__arugula.client.info(p)?.unhooked ?? false, pane)).toBe(false);

  await reset(page);
  const [claude] = await panes(page);
  await start(page, claude, "claude");
  await waits(page, claude);
  await expect(chipOf(page, claude)).toBeVisible(AFTER_TYPING);
  await chipOf(page, claude).getByRole("button", { name: "Dismiss this tip" }).click();
  await expect(chipOf(page, claude)).toHaveCount(0);
  expect(await seen(page)).toBe(true);

  await reset(page);
  const [next] = await panes(page);
  await start(page, next, "claude");
  await waits(page, next);
  await page.waitForTimeout(1000);
  await expect(chipOf(page, next)).toHaveCount(0);
});

test("comes in place of a chip said already: the mark's", async ({ page }) => {
  await setUp(page, { mark: true });
  await reset(page);
  const [pane] = await panes(page);
  await type(page, pane, "true\n");
  const mark = chipOf(page, pane, "command-mark");
  await expect(mark).toBeVisible(AFTER_TYPING);
  await start(page, pane, "claude");
  await waits(page, pane);
  await expect(chipOf(page, pane)).toBeVisible(AFTER_TYPING);
  await expect(mark).toHaveCount(0);
});

test("a toast seen only once answered gives way to the offer, then comes back", async ({ page }) => {
  // The phone's introduction (#2165) as a stand-in toast: up while nothing
  // waits, seen only once answered.
  await page.addInitScript(() => {
    Object.assign(window, {
      __arugulaTestHints: [
        { id: "e2e-phone", place: "toast", fact: () => ({ args: {} }), copy: () => "Get this on your phone", action: { label: "Show me", route: "#" }, seenOn: "answer" },
      ],
    });
  });
  await setUp(page);
  await reset(page);
  const phone = page.locator('[data-hint="e2e-phone"]');
  await expect(phone).toBeVisible();
  const [pane] = await panes(page);
  await start(page, pane, "claude");
  await waits(page, pane);
  // Claude Code waits without the hooks: the offer first.
  await expect(chipOf(page, pane)).toBeVisible(AFTER_TYPING);
  await expect(phone).toHaveCount(0);
  await chipOf(page, pane).getByRole("button", { name: "Dismiss this tip" }).click();
  await expect(chipOf(page, pane)).toHaveCount(0);
  // Answered: the phone's toast is back, not lost.
  await expect(phone).toBeVisible(AFTER_TYPING);
});

test.describe("a phone's 360px", () => {
  test.use({ viewport: { width: 360, height: 740 }, isMobile: true, hasTouch: true });

  test("long pills wrap inside the window, their buttons whole", async ({ page }) => {
    const copy = "Get told on this device when a pane, an agent or a teammate needs you, wherever you are";
    await page.addInitScript((copy) => {
      Object.assign(window, {
        __arugulaHints: true,
        __arugulaTestHints: [{ id: "e2e-long-toast", place: "toast", fact: () => ({ args: {} }), copy: () => copy, action: { label: "Notify this device", route: "#" } }],
      });
    }, copy);
    await reset(page);

    // A hint's toast: as wide as the window lets it, not half of it.
    const toast = page.locator('[data-hint="e2e-long-toast"]');
    await expect(toast).toBeVisible();
    const box = (await toast.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(360);
    expect(box.width).toBeGreaterThan(300);
    // Its words take more than one line; its button keeps its own.
    const words = (await toast.locator(".hint-copy").boundingBox())!;
    expect(words.height).toBeGreaterThan(24);
    const act = toast.locator("[data-hint-act]");
    expect(await act.evaluate((b) => b.scrollWidth <= b.clientWidth)).toBe(true);
    expect((await act.boundingBox())!.height).toBeLessThan(24);
    await toast.getByRole("button", { name: "Dismiss this tip" }).click();

    // The status pill, saying what a click changed.
    await page.evaluate((said) => window.__arugula.client.toast(said), SAID);
    const pill = page.locator("#status");
    await expect(pill).toContainText("~/.claude/settings.json");
    const p = (await pill.boundingBox())!;
    expect(p.x).toBeGreaterThanOrEqual(0);
    expect(p.x + p.width).toBeLessThanOrEqual(360);
    expect(p.height).toBeGreaterThan(30);
  });
});
