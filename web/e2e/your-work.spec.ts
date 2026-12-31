// Your work (Arugula #1396): on the daemon's own page, the owner's home with
// no session open, or only the idle shell its first start made (#2074), is
// their Claude Code and Codex conversations, by repo,
// newest first, three a repo until "N more", every origin a person had
// (not `claude -p` runs); Continue here resumes one in a terminal tab. With
// none, it says so, and New terminal makes one. Once a pane is open, it's
// a dialog from the palette. At 360px a row's facts go under its prompts
// and wrap.
//
// Under a test runner the home is the plain empty layout (as Getting
// started and the hints keep quiet there): this spec opts in to the first
// screen a person sees, `__arugulaFirstRun`. Its daemon has a Claude and a
// Codex directory of its own, so what it lists is only what it seeds.

import { spawn, type ChildProcess } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { closeContexts, open, panes, tab } from "./helpers";
import { ANY, daemonPort } from "./ports";

test.afterAll(closeContexts);
test.describe.configure({ mode: "serial" });

let APP = "";
let state = "";
let claude = "";
let codex = "";
let work = "";
let daemon: ChildProcess | undefined;
test.use({ baseURL: async ({}, use) => use(APP) });
test.beforeEach(({ page }) => page.addInitScript(() => Object.assign(window, { __arugulaFirstRun: true })));

test.beforeAll(async () => {
  state = mkdtempSync(join(tmpdir(), "ilg-e2e-yw-"));
  claude = mkdtempSync(join(tmpdir(), "ilg-e2e-yw-claude-"));
  codex = mkdtempSync(join(tmpdir(), "ilg-e2e-yw-codex-"));
  work = mkdtempSync(join(tmpdir(), "ilg-e2e-yw-work-"));
  mkdirSync(join(claude, "sessions"));
  daemon = spawn("../target/debug/arugulad", ["--listen", ANY, "--shell", "bash --norc --noprofile"], {
    stdio: "ignore",
    env: { ...process.env, ARUGULA_STATE_DIR: state, CLAUDE_CONFIG_DIR: claude, CODEX_HOME: codex },
  });
  APP = `http://127.0.0.1:${await daemonPort(state, daemon)}`;
});

test.afterAll(() => {
  daemon?.kill("SIGKILL");
  for (const d of [state, claude, codex, work]) if (d) rmSync(d, { recursive: true, force: true });
});

/** A conversation Claude Code had in `repo` (a folder under the run's
 * work), `ago` minutes ago, started from `entrypoint` (none: unsaid). */
function seed(repo: string, prompt: string, ago: number, entrypoint: string | null = "cli"): string {
  const cwd = join(work, repo);
  mkdirSync(cwd, { recursive: true });
  const id = crypto.randomUUID();
  const dir = join(claude, "projects", cwd.replace(/[/.]/g, "-"));
  mkdirSync(dir, { recursive: true });
  const at = new Date(Date.now() - ago * 60_000);
  const base = (type: string, uuid: string, parentUuid: string | null) => ({
    type, uuid, parentUuid, sessionId: id, cwd, gitBranch: "main", version: "2.1.288",
    ...(entrypoint === null ? {} : { entrypoint }), timestamp: at.toISOString(), isSidechain: false,
  });
  const lines = [
    { ...base("user", "u1", null), message: { role: "user", content: prompt } },
    { ...base("assistant", "a1", "u1"), message: { id: "m1", role: "assistant", model: "claude-haiku-4-5-20251001", content: [{ type: "text", text: "Done." }] } },
  ];
  const file = join(dir, `${id}.jsonl`);
  writeFileSync(file, lines.map((l) => JSON.stringify(l)).join("\n") + "\n");
  utimesSync(file, at, at);
  return id;
}

/** This test's process holds the session, as a running Claude Code would
 * (Linux's start time: the specs run there). */
function hold(id: string) {
  const stat = readFileSync(`/proc/${process.pid}/stat`, "utf8");
  const procStart = stat.slice(stat.lastIndexOf(")") + 1).trim().split(/\s+/)[19];
  writeFileSync(
    join(claude, "sessions", `${process.pid}.json`),
    JSON.stringify({ pid: process.pid, sessionId: id, procStart, kind: "interactive", entrypoint: "cli", status: "idle" }),
  );
}

/** The page with every session closed: the home with nothing open. */
async function nothingOpen(page: Page) {
  await open(page);
  await page.evaluate(() => {
    const c = window.__arugula.client;
    for (const s of c.state!.sessions) c.intent({ op: "close_session", session: s.id });
  });
  await expect.poll(() => page.evaluate(() => window.__arugula.client.state!.sessions.length)).toBe(0);
}

const home = (page: Page) => page.locator("[data-your-work-home]");

// First, so it sees the daemon as its first start left it: one session, one
// idle shell, never touched.
test("the real first start: Your work, not the daemon's idle shell; picking that session shows it", async ({ page }) => {
  seed("first-repo", "What the first screen lists", 5);
  await open(page);
  const yw = home(page);
  await expect(yw.locator(".page-head h1")).toHaveText("Your work");
  await expect(yw.locator(".yw-repo-name")).toHaveText(["first-repo"]);
  const first = await page.evaluate(() => window.__arugula.client.state!.sessions.map((s) => s.id));
  expect(first).toHaveLength(1);
  // Still the home after a reload: nothing has used the session.
  await open(page);
  await expect(home(page).locator(".page-head h1")).toHaveText("Your work");
  // No tab strip or pane toolbar for the shell behind it.
  await expect(page.locator("[data-tab-id]")).toHaveCount(0);
  // Nor does the frame say Machines, nor mark its shell picked (#2421).
  await expect(page.locator(".k-foot-place")).toHaveText("Your work");
  await expect(page.locator("[data-open-machines]")).not.toHaveAttribute("aria-current", /./);
  // Picking it in the rail shows its shell, and it's no longer a first start.
  const caret = page.locator("[data-open-sessions]");
  if ((await caret.getAttribute("aria-label"))?.startsWith("Show")) await caret.click();
  await expect(page.locator(`.ws-session[data-session-id="${first[0]}"]`)).not.toHaveClass(/\bcurrent\b/);
  await page.locator(`.ws-session[data-session-id="${first[0]}"] .ws-session-main`).click();
  await expect(home(page)).toHaveCount(0);
  await expect.poll(() => panes(page)).toHaveLength(1);
  await open(page);
  await expect.poll(() => panes(page)).toHaveLength(1);
  await expect(home(page)).toHaveCount(0);
  // A line entered in its pane ends a first start too, from any client
  // (marked again here as the daemon marked it; a terminal's own replies
  // have no Enter).
  const marked = () => page.evaluate((s) => !!window.__arugula.client.state!.options.sessions?.some(([id, o]) => id === s && "@first-start" in o), first[0]);
  await page.evaluate((s) => window.__arugula.client.intent({ op: "set_option", scope: { kind: "session", id: s }, name: "@first-start", value: "1" }), first[0]);
  await expect(home(page).locator(".page-head h1")).toHaveText("Your work");
  await page.evaluate(() => {
    const c = window.__arugula.client;
    c.input(c.state!.panes[0].id, new TextEncoder().encode("echo used\r"));
  });
  // The daemon saves it without a change on the wire (released clients'
  // fixtures): the next page load has it.
  await expect.poll(async () => (await open(page), await marked())).toBe(false);
  await expect(home(page)).toHaveCount(0);
  // Machines on the rail goes to the shell too, ending the first start.
  await page.evaluate((s) => window.__arugula.client.intent({ op: "set_option", scope: { kind: "session", id: s }, name: "@first-start", value: "1" }), first[0]);
  await expect(home(page).locator(".page-head h1")).toHaveText("Your work");
  await page.locator("[data-open-machines]").click();
  await expect(home(page)).toHaveCount(0);
  await expect.poll(marked).toBe(false);
  await expect(page.locator(".k-foot-place")).toHaveText("Machines");
  rmSync(join(claude, "projects"), { recursive: true, force: true });
});

test("no conversations: Your work says so, and New terminal opens one", async ({ page }) => {
  await nothingOpen(page);
  await expect(home(page).locator(".page-head h1")).toHaveText("Your work");
  const empty = home(page).locator("[data-your-work-empty]");
  await expect(empty.locator(".empty-state-title")).toHaveText("No conversations yet.");
  await empty.getByRole("button", { name: "New terminal" }).click();
  await expect.poll(() => panes(page)).toHaveLength(1);
  await expect(home(page)).toHaveCount(0);
});

test("with history, the first screen is it: by repo, newest first, three a repo; Continue here resumes one", async ({ page }) => {
  // ledgerly: four, the newest 3 minutes ago; tiny-kv: newer, one of them
  // from an entrypoint Claude Code doesn't name; and a `claude -p` run.
  const ledgerly = [3, 10, 20, 30].map((ago, i) => seed("ledgerly", `ledgerly task ${i + 1}`, ago));
  const kv = seed("tiny-kv", "Implement leveled compaction", 1);
  const other = seed("tiny-kv", "Profile the zsh start", 2, null);
  const run = seed("tiny-kv", "a scripted run", 0, "sdk-cli");

  await nothingOpen(page);
  const yw = home(page);
  await expect(yw.locator(".page-head h1")).toHaveText("Your work");
  await expect(yw.locator(".yw-repo-name")).toHaveText(["tiny-kv", "ledgerly"]);
  await expect(yw.locator(`[data-repo="${join(work, "tiny-kv")}"] [data-conversation]`)).toHaveCount(2);
  await expect(yw.locator(`[data-conversation="${other}"] .yw-first`)).toHaveText("Profile the zsh start");
  await expect(yw.locator(`[data-conversation="${run}"]`)).toHaveCount(0);

  // Three of ledgerly's, newest first, then the fourth on asking.
  const rows = yw.locator(`[data-repo="${join(work, "ledgerly")}"] [data-conversation]`);
  await expect(rows).toHaveCount(3);
  expect(await rows.evaluateAll((els) => els.map((e) => e.getAttribute("data-conversation")))).toEqual(ledgerly.slice(0, 3));
  await yw.getByRole("button", { name: "1 more in ledgerly" }).click();
  await expect(rows).toHaveCount(4);

  // The newest is where the keyboard starts; Continue here on another.
  await expect(yw.locator(`[data-conversation="${kv}"]`)).toHaveAttribute("aria-selected", "true");
  const row = yw.locator(`[data-conversation="${ledgerly[1]}"]`);
  await row.click();
  await expect(row).toHaveAttribute("aria-selected", "true");
  await row.locator("[data-continue-here]").click();
  await expect(home(page)).toHaveCount(0);
  await expect.poll(async () => (await tab(page))?.name).toBe("ledgerly task 2");
  await expect.poll(() => panes(page)).toHaveLength(1);

  // With a pane open, it's one click away: the palette's Your work.
  await page.keyboard.press("Control+Shift+KeyK");
  await page.locator('[data-command="Places/your-work"]').click();
  const dialog = page.getByRole("dialog", { name: "Your work" });
  // The folder of the pane it's opened from first.
  await expect(dialog.locator(".yw-repo-name")).toHaveText(["ledgerly", "tiny-kv"]);
  await expect(dialog.locator(`[data-conversation="${ledgerly[1]}"]`)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  rmSync(join(claude, "projects"), { recursive: true, force: true });
});

test.describe("at 360px", () => {
  test.use({ viewport: { width: 360, height: 740 } });

  test("a row's facts and its button go under its prompts and wrap, not squeeze", async ({ page }) => {
    const id = seed("a-repository-with-a-long-name", "The receipt camera crashes on iOS 18 when you deny photo access; reproduce it in the simulator", 1);
    hold(id);
    try {
      await nothingOpen(page);
      const row = home(page).locator(`[data-conversation="${id}"]`);
      await expect(row.locator("[data-live]")).toHaveText("● running in another terminal");
      await row.click();
      await expect(row.locator("[data-move-here]")).toHaveText("Move here");
      // Nothing runs off the screen: the page doesn't scroll sideways, and
      // the mark and the button sit inside the row, under its prompts.
      expect(await home(page).evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
      const box = (await row.boundingBox())!;
      const first = (await row.locator(".yw-first").boundingBox())!;
      for (const part of [row.locator("[data-live]"), row.locator("[data-move-here]")]) {
        const b = (await part.boundingBox())!;
        expect(b.x).toBeGreaterThanOrEqual(box.x);
        expect(b.x + b.width).toBeLessThanOrEqual(box.x + box.width + 0.5);
        expect(b.y).toBeGreaterThan(first.y);
      }
    } finally {
      rmSync(join(claude, "sessions", `${process.pid}.json`), { force: true });
    }
  });
});

// Arugula #2135: folded to one line, "Conversations (N)", until opened again,
// and a folder hidden from its ⋯ until "Hidden (N)" shows it. The machine
// keeps both for its owner (a reload, another browser), so this runs last
// and leaves it open with nothing hidden.
test("Your work folds to one line and stays so; Hide this folder, then Hidden (1) brings it back", async ({ page }) => {
  // The 360px test leaves its conversation behind.
  rmSync(join(claude, "projects"), { recursive: true, force: true });
  seed("ledgerly", "Reconcile the March statements", 3);
  seed("tiny-kv", "Implement leveled compaction", 1);
  await nothingOpen(page);
  const yw = home(page);
  const folders = yw.locator("[data-repo] .yw-repo-name");
  await expect(folders).toHaveText(["tiny-kv", "ledgerly"]);

  // Hide this folder, from the folder's ⋯: its conversations go, Hidden (1) says where.
  await yw.locator(`[data-repo="${join(work, "ledgerly")}"] [data-folder-more]`).click();
  await page.getByRole("menuitem", { name: "Hide this folder" }).click();
  await expect(folders).toHaveText(["tiny-kv"]);
  await expect(yw.locator("[data-hidden-toggle]")).toHaveText("Hidden (1)");

  // Folded: one line with what's listed, and still so after a reload.
  await yw.locator("[data-yw-fold]").click();
  await expect(yw.locator("[data-yw-unfold]")).toHaveText("Conversations (1)");
  await expect(yw.locator("[data-conversation]")).toHaveCount(0);
  await expect.poll(() => JSON.parse(readFileSync(join(state, "conversations-view.json"), "utf8"))).toEqual({ folded: true, hidden: [join(work, "ledgerly")] });
  await open(page);
  await expect(home(page).locator("[data-yw-unfold]")).toHaveText("Conversations (1)");
  await expect(home(page).locator(".page-head")).toHaveCount(0);

  // Opened again, and the hidden folder shown again.
  await home(page).locator("[data-yw-unfold]").click();
  await expect(home(page).locator(".page-head h1")).toHaveText("Your work");
  await home(page).locator("[data-hidden-toggle]").click();
  const hidden = home(page).locator(`[data-hidden-folder="${join(work, "ledgerly")}"]`);
  await expect(hidden.locator(".yw-repo-name")).toHaveText("ledgerly");
  await hidden.getByRole("button", { name: "Show" }).click();
  await expect(folders).toHaveText(["tiny-kv", "ledgerly"]);
  await expect(home(page).locator("[data-hidden-toggle]")).toHaveCount(0);
  await open(page);
  await expect(home(page).locator("[data-repo] .yw-repo-name")).toHaveText(["tiny-kv", "ledgerly"]);
  rmSync(join(claude, "projects"), { recursive: true, force: true });
});
