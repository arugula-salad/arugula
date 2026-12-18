// Arugula #2402: a conversation of the owner's that Claude Code runs in a
// terminal outside Arugula shows over a session's panes, not only in Your
// work: its title, where it runs, Move here (stopped there with SIGINT and
// continued in a tab named after it) and Your work. ✕ puts it away for
// good. Several say how many, and Your work lists them.
//
// Under a test runner the line keeps quiet (as the hints do): this spec
// opts in, `__arugulaLiveElsewhere`. Its daemon has a Claude directory of
// its own, so what it lists is only what it seeds; a stand-in `sleep`
// holds each conversation, as Claude Code in another terminal would.

import { spawn, type ChildProcess } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { active, closeContexts, reset, seedConversation, tab } from "./helpers";
import { ANY, daemonPort } from "./ports";

test.afterAll(closeContexts);
test.describe.configure({ mode: "serial" });

let APP = "";
let state = "";
let claude = "";
let daemon: ChildProcess | undefined;
const seeded: string[] = [];
const others: ChildProcess[] = [];
test.use({ baseURL: async ({}, use) => use(APP) });
test.beforeEach(({ page }) => page.addInitScript(() => Object.assign(window, { __arugulaLiveElsewhere: true })));

test.beforeAll(async () => {
  state = mkdtempSync(join(tmpdir(), "ilg-e2e-le-"));
  claude = mkdtempSync(join(tmpdir(), "ilg-e2e-le-claude-"));
  mkdirSync(join(claude, "sessions"));
  daemon = spawn("../target/debug/arugulad", ["--listen", ANY, "--shell", "bash --norc --noprofile", "--no-manager-env"], {
    stdio: "ignore",
    env: { ...process.env, ARUGULA_STATE_DIR: state, CLAUDE_CONFIG_DIR: claude },
  });
  APP = `http://127.0.0.1:${await daemonPort(state, daemon)}`;
});

test.afterAll(() => {
  for (const p of others) p.kill("SIGKILL");
  daemon?.kill("SIGKILL");
  for (const d of [state, claude, ...seeded]) if (d) rmSync(d, { recursive: true, force: true });
});

/** A conversation, held by a stand-in Claude Code in another terminal
 * (Linux's start time: the specs run there); `ended` is how it stopped. */
function running(word: string, title: string) {
  const made = seedConversation(claude, word, title);
  seeded.push(made.cwd);
  const other = spawn("sleep", ["300"], { stdio: "ignore" });
  others.push(other);
  const ended = new Promise<NodeJS.Signals | null>((resolve) => other.on("exit", (_, signal) => resolve(signal)));
  const pid = other.pid!;
  const stat = readFileSync(`/proc/${pid}/stat`, "utf8");
  const procStart = stat.slice(stat.lastIndexOf(")") + 1).trim().split(/\s+/)[19];
  const file = join(claude, "sessions", `${pid}.json`);
  writeFileSync(file, JSON.stringify({ pid, sessionId: made.id, procStart, kind: "interactive", entrypoint: "cli", status: "idle" }));
  const stop = () => (other.kill("SIGKILL"), rmSync(file, { force: true }));
  return { ...made, ended, stop };
}

const note = (page: Page) => page.locator("[data-live-elsewhere]");

test("one running in another terminal is said over the panes, and Move here brings it into a tab", async ({ page }) => {
  const conv = running("curlew", "Moor birds");
  try {
    await reset(page);
    const term = await active(page);
    await expect(note(page).locator("[data-live-elsewhere-said]")).toHaveText(/^Moor birds is running in .+\.$/);
    await expect(note(page).locator("[data-live-elsewhere-move]")).toHaveText("Move here");
    await expect(note(page).locator("[data-live-elsewhere-your-work]")).toHaveText("Your work");

    const continued = page.waitForResponse((r) => r.url().includes("/api/conversations/continue"));
    await note(page).locator("[data-live-elsewhere-move]").click();
    const res = await continued;
    expect(res.ok()).toBe(true);
    expect(res.request().postDataJSON()).toMatchObject({ id: conv.id, move_here: true });
    expect(await conv.ended).toBe("SIGINT");
    await expect(note(page)).toHaveCount(0);
    await expect.poll(async () => (await tab(page))?.name).toBe("Moor birds");
    const pane = await active(page);
    expect(pane).not.toBe(term);
    expect(await page.evaluate((p) => window.__arugula.client.info(p)?.type, pane)).toBe("terminal");
  } finally {
    conv.stop();
  }
});

test("✕ puts it away, and it stays away", async ({ page }) => {
  const conv = running("plover", "Shore birds");
  try {
    await reset(page);
    await expect(note(page).locator("[data-live-elsewhere-said]")).toHaveText(/^Shore birds is running in /);
    await note(page).locator("[data-live-elsewhere-dismiss]").click();
    await expect(note(page)).toHaveCount(0);
    // Asked again on the next page: still running, still away.
    const listed = page.waitForResponse((r) => r.url().includes("/api/conversations?live=1"));
    await page.reload();
    expect((await (await listed).json()).conversations.map((c: { id: string }) => c.id)).toContain(conv.id);
    await expect(note(page)).toHaveCount(0);
  } finally {
    conv.stop();
  }
});

test("several say how many, and Your work lists them", async ({ page }) => {
  const a = running("dunlin", "Mud birds");
  const b = running("knot", "Flock birds");
  try {
    await reset(page);
    await expect(note(page).locator("[data-live-elsewhere-said]")).toHaveText(/^2 of your conversations are running in .+\.$/);
    // Which one to move is Your work's to ask: no Move here on the line.
    await expect(note(page).locator("[data-live-elsewhere-move]")).toHaveCount(0);
    await note(page).locator("[data-live-elsewhere-your-work]").click();
    const dialog = page.locator(".your-work-dialog");
    await expect(dialog).toBeVisible();
    for (const c of [a, b]) await expect(dialog.locator(`[data-conversation="${c.id}"] [data-live]`)).toHaveText(/^● running in /);
  } finally {
    a.stop();
    b.stop();
  }
});
