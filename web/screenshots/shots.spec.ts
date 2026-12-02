// `just screenshots`: the images on the project page and in the README,
// made from a throwaway daemon with a demo HOME (a prompt, a small repo, a
// stand-in `cargo`) and a scripted agent (./demo.ts), so they can be redone
// whenever the UI changes and never show anything real.

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { devices, expect, test, type Page } from "@playwright/test";
import type { PaneId } from "../src/shared/proto";
import { menu, menuItem, open, paneEl, panes, ready, reset, text } from "../e2e/helpers";
import { agentBlock, appText, atPane, CLOCK_RS, codeServer, Demo, inApp, intent, line, newSession, newTab, onCard, prompted, session, SESSION_RS, settled, split, SWEEP, tabId } from "./demo";
import { LAUNCH, P, ROOMS, STAFF } from "./team";
import "../e2e/local-token";

// SHOTS_PORT moves the daemon (and its block port, the next one up) and
// SHOTS_DEV_PORT the demo dev server, when these are taken.
const PORT = Number(process.env.SHOTS_PORT ?? 7689);
const DEV_PORT = Number(process.env.SHOTS_DEV_PORT ?? 5173);
const base = `http://127.0.0.1:${PORT}`;
const here = dirname(fileURLToPath(import.meta.url));
// `just screenshots` sets SHOTS_OUT (arugula-salad/site's apps/site/public/img).
const out = process.env.SHOTS_OUT ?? join(here, "../../../site/apps/site/public/img");

let demo: Demo;

// The app's pages are a fixture page this origin serves (./app-page.tsx):
// Chrome counts it as public, so it needs this to reach the daemon.
test.use({ baseURL: base, permissions: ["local-network-access"] });
// xterm's WebGL renderer draws at the wrong size at an emulated 2x pixel
// ratio; the DOM renderer (what phones get, chosen by this query) is right.
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const mm = window.matchMedia.bind(window);
    window.matchMedia = (q: string) =>
      q === "(pointer: coarse)" ? ({ ...mm(q), matches: true, media: q } as MediaQueryList) : mm(q);
  });
});
test.describe.configure({ mode: "serial" });

/** A Claude Code session from a terminal in the game-night repo, for the
 * conversations shot: in the demo HOME's ~/.claude, as Claude Code writes it. */
function seedConversation(cwd: string) {
  const id = "3b6f0c1e-5a2d-4c8e-9f7a-1d2e3c4b5a69";
  const dir = join(demo.home, ".claude/projects", cwd.replace(/[/.]/g, "-"));
  mkdirSync(dir, { recursive: true });
  let n = 0;
  let parent: string | null = null;
  const lines: object[] = [];
  const t0 = Date.parse("2026-09-28T09:12:00Z");
  const add = (type: string, message: object) => {
    const uuid = `00000000-0000-4000-8000-${String(++n).padStart(12, "0")}`;
    lines.push({
      type, uuid, parentUuid: parent, sessionId: id, cwd, gitBranch: "fix-flaky-expiry", entrypoint: "cli", version: "2.1.288",
      timestamp: new Date(t0 + n * 9000).toISOString(), isSidechain: false, message,
    });
    parent = uuid;
  };
  const model = "claude-opus-5-5";
  const say = (text: string) => add("assistant", { id: `msg_${n}`, role: "assistant", model, content: [{ type: "text", text }] });
  const tool = (name: string, input: object, result: string) => {
    const tid = `toolu_${n}`;
    add("assistant", { id: `msg_${n}`, role: "assistant", model, content: [{ type: "tool_use", id: tid, name, input }] });
    add("user", { role: "user", content: [{ type: "tool_result", tool_use_id: tid, content: result }] });
  };
  add("user", { role: "user", content: "expires_after_ttl fails about one run in five on CI. find out why" });
  say("I'll look at the test and the store's expiry check.");
  tool("Bash", { command: "grep -n 'Instant::now\\|sleep' src/session.rs" }, "18:        let expires = Instant::now() + self.ttl;\n26:        let now = Instant::now();\n204:        std::thread::sleep(ttl + Duration::from_millis(5));");
  tool("Read", { file_path: "src/session.rs", offset: 196, limit: 20 }, "196  #[test]\n197  fn expires_after_ttl() {\n198      let ttl = Duration::from_millis(50);\n...");
  say(
    "Found it. The test sleeps for the TTL plus 5 ms and then expects the session to be gone, but get compares against an Instant::now() taken after the lookup starts. On a loaded CI runner the sleep can return early relative to the store's clock reads, so the session is still live.\n\nThe fix is to stop sleeping: give the store a Clock and have the test advance a fake one past the TTL.",
  );
  add("user", { role: "user", content: "do that, and add a sweep while you're there" });
  tool("Write", { file_path: "src/clock.rs", content: CLOCK_RS }, "File created successfully");
  tool("Edit", { file_path: "src/session.rs", old_string: "Instant::now()", new_string: "self.clock.now()", replace_all: true }, "The file has been updated.");
  tool("Bash", { command: "cargo test session" }, "running 6 tests\ntest session::tests::expires_after_ttl ... ok\n...\ntest result: ok. 6 passed; 0 failed");
  say("Done: Store takes a Clock, the test uses a fake one, and sweep() drops expired sessions. All 6 tests pass, 50 runs in a row.");
  lines.push({ type: "ai-title", aiTitle: "Fix flaky expires_after_ttl", sessionId: id });
  writeFileSync(join(dir, `${id}.jsonl`), lines.map((l) => JSON.stringify(l)).join("\n") + "\n");
  return id;
}

test.beforeAll(async () => {
  demo = new Demo(PORT, DEV_PORT);
  mkdirSync(out, { recursive: true });
  await demo.start();
});

test.afterAll(() => demo.stop());

let editor: PaneId;
let tests: PaneId;
let gitPane: PaneId;
let authTab: number;

test.describe("desktop", () => {
  test.use({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });

  test("tabs and splits", async ({ page }) => {
    await reset(page);
    [editor] = await panes(page);
    await prompted(page, editor, 1);
    await intent(page, { op: "rename_session", session: await session(page), name: "work" });
    authTab = await tabId(page);
    await intent(page, { op: "rename_tab", tab: authTab, name: "server" });

    tests = await split(page, editor, "right");
    gitPane = await split(page, tests, "bottom");
    await prompted(page, tests, 1);
    await line(page, tests, "cd ~/src/game-night && cargo test session");
    await prompted(page, tests, 2);
    await line(page, tests, "cargo test session");
    await prompted(page, tests, 3);
    await prompted(page, gitPane, 1);
    await line(page, gitPane, "cd ~/src/game-night && git log --oneline --graph --decorate --color && git status -sb");
    await prompted(page, gitPane, 2);
    await line(page, editor, "cd ~/src/game-night && nvim src/session.rs");
    await expect.poll(() => text(page, editor)).toContain("pub struct Store");

    // Two more tabs, then back to the first.
    for (const name of ["web", "notes"]) await newTab(page, name);
    await atPane(page, tests);
    await page.screenshot({ path: join(out, "desktop.png") });

    // The pane menu.
    await paneEl(page, tests).click({ button: "right", position: { x: 220, y: 120 } });
    await expect(page.getByRole("menuitem").first()).toBeVisible();
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(out, "menu.png") });
    await page.keyboard.press("Escape");
  });

  test("panes come back with their scrollback", async ({ page }) => {
    await demo.restart();
    await atPane(page, tests);
    await expect.poll(() => appText(page, tests)).toContain("restored");
    await expect.poll(() => appText(page, gitPane)).toContain("restored");
    await settled(page);
    await page.screenshot({ path: join(out, "restored.png") });
  });

  test("an agent beside its terminal", async ({ page }) => {
    await open(page);
    // A tab of its own: a shell, and the agent beside it.
    await newSession(page, "launch");
    const [shell] = await panes(page);
    await ready(page, shell);
    await prompted(page, shell, 1);
    await line(page, shell, "cd ~/src/game-night && git diff --stat && git status -sb");
    await prompted(page, shell, 2);
    // What the Start an agent dialog sends (the pane menu's Start an agent…).
    await page.evaluate(async (shell) => {
      const config = { agent: "acp", command: "demo-agent", prompt: "fix the flaky session test" };
      await window.__arugula.client.newAgent({ config, split: shell, from: shell } as never);
    }, shell);
    const id = await page.evaluate(async () => {
      for (;;) {
        const a = window.__arugula.client.state!.panes.find((p) => p.type === "agent");
        if (a) return a.id;
        await new Promise((r) => setTimeout(r, 50));
      }
    });
    await expect(paneEl(page, id).getByRole("button", { name: "Approve" })).toBeVisible();
    // It works on #14, on Launch: the Overview's pictures show it there.
    await onCard(page, id);
    await atPane(page, id);
    const block = paneEl(page, id);
    await expect(block.locator(".agent-tool .xterm-rows").first()).toContainText("expires_after_ttl");
    await settled(page);
    await page.screenshot({ path: join(out, "agent.png") });

    await block.getByRole("button", { name: "Approve" }).click();
    await expect(block.locator(".agent-msg").last()).toContainText("Committed");
    await block.locator(".agent-composer textarea").fill("and the other sleeps?");
    await block.getByRole("button", { name: "Send" }).click();
    await expect(block.getByText("Inject the clock everywhere")).toBeVisible();
    await settled(page, 500);
    await block.screenshot({ path: join(out, "question.png") });
  });
});

test.describe("blocks", () => {
  test.use({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });

  const openBlock = (page: Page, body: object) =>
    page.evaluate(async (b) => (await window.__arugula.client.openBlock(b as never))!, body);
  const repo = () => demo.repo;

  test("what an agent changed, beside its terminal", async ({ page }) => {
    await open(page);
    await newSession(page, "review");
    const [shell] = await panes(page);
    await ready(page, shell);
    await prompted(page, shell, 1);
    // The agent's fix: a Clock, the store reading it, and a sweep.
    writeFileSync(join(repo(), "src/clock.rs"), CLOCK_RS);
    writeFileSync(join(repo(), "src/lib.rs"), "pub mod clock;\npub mod session;\npub mod token;\n");
    writeFileSync(
      join(repo(), "src/session.rs"),
      SESSION_RS.replace("use crate::token", "use crate::clock::Clock;\nuse crate::token").replace(/\n}\n$/, "\n" + SWEEP),
    );
    await line(page, shell, "cd ~/src/game-night && cargo test session");
    await prompted(page, shell, 2);
    const diff = await openBlock(page, { type: "diff", config: {}, from_pane: shell, split: shell });
    const view = page.locator(`[data-diff="${diff}"]`);
    const row = view.locator('.diff-file[data-file="src/session.rs"]');
    await expect(row).toBeVisible({ timeout: 30_000 });
    await row.locator(".diff-file-head").click();
    const at = row.locator(".dl.add", { hasText: "pub fn sweep" });
    await expect(at).toBeVisible();
    await at.click();
    const file = await page.evaluate(async () => {
      for (;;) {
        const f = window.__arugula.client.state!.panes.find((p) => p.type === "file");
        if (f) return f.id;
        await new Promise((r) => setTimeout(r, 50));
      }
    });
    await atPane(page, file);
    await expect(page.locator(`[data-file-block="${file}"] .cm-mark-line`)).toContainText("pub fn sweep", { timeout: 30_000 });
    await expect(page.locator(`[data-diff="${diff}"] .dl.add`, { hasText: "pub fn sweep" })).toBeVisible();
    await settled(page);
    await page.screenshot({ path: join(out, "changes.png") });
  });

  test("a dev server beside its terminal", async ({ page }) => {
    await open(page);
    await newSession(page, "game-night-web");
    const [shell] = await panes(page);
    await ready(page, shell);
    await prompted(page, shell, 1);
    await line(page, shell, "cd ~/src/game-night && npm run dev");
    await expect.poll(() => text(page, shell)).toContain("ready in");
    for (let i = 0; i < 50; i++) {
      try {
        if ((await fetch(`http://127.0.0.1:${DEV_PORT}/`)).ok) break;
      } catch {
        // not up yet
      }
      await page.waitForTimeout(100);
    }
    const block = await openBlock(page, { type: "browser", config: { port: DEV_PORT, path: "/" }, split: shell });
    await atPane(page, block);
    await expect(paneEl(page, block).frameLocator("iframe").getByText("Ticket to Ride")).toBeVisible({ timeout: 30_000 });
    await settled(page);
    await page.screenshot({ path: join(out, "port.png") });
  });

  test("VS Code where the pane runs", async ({ page }) => {
    test.skip(!codeServer, "code-server isn't in ~/.cache/arugula yet");
    test.setTimeout(180_000);
    await open(page);
    await newSession(page, "edit");
    const [shell] = await panes(page);
    await ready(page, shell);
    await prompted(page, shell, 1);
    await line(page, shell, "cd ~/src/game-night && cargo test session");
    await prompted(page, shell, 2);
    const block = await openBlock(page, {
      type: "editor",
      config: { path: join(repo(), "src/session.rs"), line: 47 },
      from_pane: shell,
      split: shell,
    });
    const frame = paneEl(page, block).frameLocator("iframe");
    await expect(frame.locator(".monaco-editor .view-lines").first()).toContainText("pub fn sweep", { timeout: 120_000 });
    await atPane(page, block);
    const editor = paneEl(page, block).frameLocator("iframe");
    await expect(editor.locator(".monaco-editor .view-lines").first()).toContainText("pub fn sweep", { timeout: 120_000 });
    // VS Code asks to open the repository in the file's parent folders: Never, as a person would.
    const never = editor.locator(".notifications-toasts").getByRole("button", { name: "Never" });
    if (await never.waitFor({ timeout: 10_000 }).then(() => true, () => false)) await never.click();
    await settled(page, 2500);
    await page.screenshot({ path: join(out, "editor.png") });
  });

  test("a Claude Code conversation from a terminal", async ({ page }) => {
    const id = seedConversation(repo());
    await open(page);
    await newSession(page, "claude");
    const [shell] = await panes(page);
    await ready(page, shell);
    await prompted(page, shell, 1);
    await line(page, shell, "cd ~/src/game-night && git log --oneline -3 && git status -sb");
    await prompted(page, shell, 2);
    await menu(page, paneEl(page, shell), "Your work…");
    const dialog = page.getByRole("dialog", { name: "Your work" });
    const row = dialog.locator(`[data-conversation="${id}"]`);
    await expect(row.locator(".yw-first")).toHaveText("expires_after_ttl fails about one run in five on CI. find out why");
    const agents = await page.evaluate(() => window.__arugula.client.state!.panes.filter((p) => p.type === "agent").map((p) => p.id));
    await row.click();
    await row.locator("[data-conv-more]").click();
    await (await menuItem(page, "Open as agent block")).click();
    await expect(dialog).toBeHidden();
    const block = await page.evaluate(async (old) => {
      for (;;) {
        const a = window.__arugula.client.state!.panes.find((p) => p.type === "agent" && !old.includes(p.id));
        if (a) return a.id;
        await new Promise((r) => setTimeout(r, 50));
      }
    }, agents);
    await atPane(page, block);
    await expect(paneEl(page, block).locator(".agent-msg").last()).toContainText("50 runs in a row");
    await settled(page);
    await page.screenshot({ path: join(out, "conversation.png") });
  });
});

/** The Overview with the chief of staff's proposal open (#1278): under
 * Needs you, and its message in the staff room's tab. */
async function proposalOverview(page: Page) {
  await open(page);
  await onCard(page, await agentBlock(page));
  await page.evaluate(() => sessionStorage.setItem("shots.proposal", "open"));
  await inApp(page, `/p/${P}`, true, OVERVIEW);
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await expect(page.locator(`[data-ov-staff="${STAFF}"] [data-msg="2"]`)).toBeVisible({ timeout: 20_000 });
  await settled(page, 2500);
}

/** The phone Overview's pages (app/overview.tsx): Chief of staff, Needs you, then Boards (the place's home tab). */
const CHIEF = "ov:chief";
const NEEDS = "ov:needs";
const HOME = "home";

/** On a phone, the Overview's page `id`, picked from the menu on the pane's name. */
async function phonePane(page: Page, id: string) {
  await page.locator("[data-ov-pager-name]").click();
  await page.locator(`[data-ov-pane-pick="${id}"]`).click();
}

/** The sessions the Overview's pictures show: Priya's agent's and her terminals'. */
const OVERVIEW = ["launch", "work"];


test.describe("the app", () => {
  test.use({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });

  test("the Overview", async ({ page }) => {
    await open(page);
    await onCard(page, await agentBlock(page));
    // The other pictures' sessions aren't the team's work: not on the Overview.
    await inApp(page, `/p/${P}`, true, OVERVIEW);
    await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
    await expect(page.locator(`[data-ov-board="${LAUNCH}"]`)).toBeVisible();
    await settled(page, 2500);
    await page.screenshot({ path: join(out, "overview.png") });
  });

  test("the chief of staff asks to start an agent: under Needs you, and its card in the staff room", async ({ page }) => {
    await proposalOverview(page);
    await page.screenshot({ path: join(out, "overview-proposal.png") });
    // Approved from Needs you: a receipt, and its room says what came of it.
    const row = page.locator('[data-needs-list] [data-need="approval"]');
    await row.locator("button[aria-expanded]").first().click();
    await row.locator('[data-answer="0"]').click();
    await expect(row).toContainText("Approve by you");
    await page.reload();
    // The teammates' machines again: a reload drops what inApp added.
    await page.waitForFunction(() => !!(window as unknown as { __app?: unknown }).__app, null, { timeout: 30_000 });
    await page.evaluate(() => (window as unknown as { __shots: { machines(): void } }).__shots.machines());
    await expect(page.locator(`[data-ov-staff="${STAFF}"] [data-ask-state="answered"]`)).toBeVisible({ timeout: 20_000 });
    await settled(page, 1500);
    await page.screenshot({ path: join(out, "overview-proposal-approved.png") });
  });

  test("a board", async ({ page }) => {
    await inApp(page, `/p/${P}/boards/${LAUNCH}`);
    await expect(page.getByText("Fix the flaky session expiry test").first()).toBeVisible({ timeout: 20_000 });
    await settled(page, 1500);
    await page.screenshot({ path: join(out, "board.png") });
  });

  test("the machines", async ({ page }) => {
    await inApp(page, `/p/${P}/machines`);
    await expect(page.locator("[data-machines-list]")).toBeVisible({ timeout: 20_000 });
    await expect(page.locator('[data-machines-group="a11a00000000aa01"]')).toBeVisible();
    await settled(page, 1500);
    await page.screenshot({ path: join(out, "machines.png") });
  });

  test("chat", async ({ page }) => {
    await inApp(page, `/p/${P}/chat/${ROOMS[0].id}`, false);
    await expect(page.getByText("Let's test the whole thing for real")).toBeVisible({ timeout: 20_000 });
    await settled(page, 1500);
    await page.screenshot({ path: join(out, "chat.png") });
  });

  test("issues", async ({ page }) => {
    await inApp(page, `/p/${P}/issues`, false);
    await expect(page.getByText("Let the host close the vote")).toBeVisible({ timeout: 20_000 });
    await settled(page, 1500);
    await page.screenshot({ path: join(out, "issues.png") });
  });
});

test.describe("phone", () => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
  test.use({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch });

  test("one pane at a time, and what needs you", async ({ page }) => {
    await atPane(page, tests);
    await page.screenshot({ path: join(out, "phone-terminal.png") });
    // The agent's question, answered with a thumb.
    await open(page);
    const agent = await agentBlock(page);
    await atPane(page, agent);
    await expect(page.getByText("Inject the clock everywhere")).toBeVisible();
    // The card's line is one line, its question under it from the content's
    // edge, and the conversation's last message ends above it (Arugula #1752).
    await settled(page, 500);
    const at = await page.locator(".agent-asks").evaluate((asks) => {
      const line = asks.querySelector(".k-row-line")!;
      const box = (e: Element) => e.getBoundingClientRect();
      const log = asks.parentElement!.querySelector(".agent-log")!;
      return {
        heads: [".k-state", ".k-row-kind", ".k-row-meta"].map((s) => box(line.querySelector(s)!).top),
        markGap: box(line.querySelector(".k-row-kind")!).left - box(line.querySelector(".k-state")!).right,
        // Each row of answers' first button (Skip sits after Submit).
        answers: [...asks.querySelectorAll(".k-row-body button")].map(box).filter((b, i, all) => i === 0 || b.top !== all[i - 1].top).map((b) => b.left),
        title: box(line.querySelector(".k-row-title")!),
        edge: box(line).left + parseFloat(getComputedStyle(line).paddingLeft),
        lastBottom: box(log.lastElementChild!).bottom,
        card: box(asks).top,
      };
    });
    expect(Math.max(...at.heads) - Math.min(...at.heads)).toBeLessThanOrEqual(6);
    expect(Math.abs(at.title.left - at.edge)).toBeLessThanOrEqual(0.5);
    expect(at.markGap).toBeLessThanOrEqual(10.5);
    for (const x of at.answers) expect(Math.abs(x - at.title.left)).toBeLessThanOrEqual(0.5);
    expect(at.lastBottom).toBeLessThanOrEqual(at.card);
    await page.screenshot({ path: join(out, "phone.png") });
    await atPane(page, tests);
    await page.locator(".sheet-button").click();
    await expect(page.locator(".needs-you")).toContainText("Needs you");
    await settled(page, 500);
    await page.screenshot({ path: join(out, "phone-sheet.png") });
  });

  test("the Overview on a phone", async ({ page }) => {
    await inApp(page, `/p/${P}`, true, OVERVIEW);
    await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
    await phonePane(page, HOME);
    await expect(page.locator(`[data-ov-board="${LAUNCH}"]`)).toBeVisible();
    await settled(page, 2500);
    await page.screenshot({ path: join(out, "phone-overview.png") });
  });

  test("the chief of staff's proposal on a phone: Needs you on top, the staff room below", async ({ page }) => {
    await proposalOverview(page);
    // Its pages, as a person picks them from the pane's name: Needs you, then the staff room.
    await phonePane(page, NEEDS);
    await expect(page.locator('[data-needs-list] [data-need="approval"]')).toBeVisible();
    await settled(page, 800);
    await page.screenshot({ path: join(out, "phone-overview-proposal.png") });
    await phonePane(page, CHIEF);
    await expect(page.locator(`[data-ov-staff="${STAFF}"] [data-msg="2"]`)).toBeVisible();
    await settled(page, 800);
    await page.screenshot({ path: join(out, "phone-overview-proposal-staff.png") });
  });

  test("the machines on a phone", async ({ page }) => {
    // The Overview, then Machines in the bottom bar.
    await inApp(page, `/p/${P}`);
    await page.locator("[data-phone-tabs] [data-tab-machines]").click();
    await expect(page.locator("[data-machines-list]")).toBeVisible({ timeout: 20_000 });
    await expect(page.locator('[data-machines-group="a11a00000000aa01"]')).toBeVisible();
    await settled(page, 1500);
    await page.screenshot({ path: join(out, "machines-phone.png") });
  });
});
