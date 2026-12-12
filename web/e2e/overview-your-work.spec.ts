// Your work on the Overview (Arugula #1400, back on the kit's Overview in
// #2078): a signed-in person's personal project's Overview lists the
// Claude Code and Codex conversations on their own machines under the boards, in the Boards pane, by repo, read
// from the machine itself; Continue here opens the conversation's pane on
// its machine's page. So signing in never empties the screen. A team's
// project shows none.
//
// The app's frame (app-frame-page.tsx) over a daemon of this spec's own,
// with a Claude and a Codex directory of its own, so what it lists is only
// what it seeds. The platform's projects are the fixture's: Default is
// sam's personal project, Arugula a team's; no boards.

import { spawn, type ChildProcess } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { open } from "./helpers";
import { ANY, daemonPort } from "./ports";

const PERSONAL = "prj_aaaa0001";
const TEAM = "prj_aaaa0002";

test.describe.configure({ mode: "serial" });
// A page a route fulfils has no address of its own, so Chrome counts it as
// public and won't let it reach the daemon on loopback without this.
test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

let APP = "";
let state = "";
let claude = "";
let codex = "";
let work = "";
let daemon: ChildProcess | undefined;
test.use({ baseURL: async ({}, use) => use(APP) });

test.beforeAll(async () => {
  state = mkdtempSync(join(tmpdir(), "ilg-e2e-ovyw-"));
  claude = mkdtempSync(join(tmpdir(), "ilg-e2e-ovyw-claude-"));
  codex = mkdtempSync(join(tmpdir(), "ilg-e2e-ovyw-codex-"));
  work = mkdtempSync(join(tmpdir(), "ilg-e2e-ovyw-work-"));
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

/** A conversation Claude Code had at a terminal in `repo` (a folder under
 * the run's work), `ago` minutes ago. */
function seed(repo: string, prompt: string, ago: number): string {
  const cwd = join(work, repo);
  mkdirSync(cwd, { recursive: true });
  const id = crypto.randomUUID();
  const dir = join(claude, "projects", cwd.replace(/[/.]/g, "-"));
  mkdirSync(dir, { recursive: true });
  const at = new Date(Date.now() - ago * 60_000);
  const base = (type: string, uuid: string, parentUuid: string | null) => ({
    type, uuid, parentUuid, sessionId: id, cwd, gitBranch: "main", version: "2.1.288",
    entrypoint: "cli", timestamp: at.toISOString(), isSidechain: false,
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

/** The app on `project`'s Overview: no boards, and no sessions by card. */
async function overview(page: Page, project: string) {
  for (const p of [PERSONAL, TEAM]) {
    await page.route(`**/api/projects/${p}/boards`, (r) => r.fulfill({ json: { project: p, boards: [] } }));
    await page.route(`**/api/projects/${p}/boards/views`, (r) => r.fulfill({ json: [] }));
    await page.route(`**/api/projects/${p}/sessions/by-card`, (r) => r.fulfill({ status: 404, json: { error: "not found" } }));
  }
  const body = await fixturePage("./app-frame-page.tsx", { appLast: true });
  await page.route(/\/p\/prj_/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${project}`);
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
}

test("a personal project's Overview shows its machine's Claude Code history under Boards, and Continue here opens it in a pane there", async ({ page }) => {
  const older = seed("ledgerly", "Add a --dry-run flag to bin/reconcile", 30);
  const newest = seed("ledgerly", "CSV import drops the first row when the file starts with a BOM", 3);
  const kv = seed("tiny-kv", "Implement leveled compaction", 60);

  await overview(page, PERSONAL);
  // In the Boards pane, under its (empty) boards: the kit's pane head.
  const yw = page.locator('[data-ov-default="boards"] [data-ov-boards-pane] [data-ov-your-work]');
  await expect(yw.locator(".ov-head h2")).toHaveText("Your work");
  await expect(page.locator("[data-ov-empty]")).toBeVisible();
  // By repo, newest first, read from the machine.
  await expect(yw.locator(".yw-repo-name")).toHaveText(["ledgerly", "tiny-kv"]);
  await expect(yw.locator(`[data-repo="${join(work, "ledgerly")}"] [data-conversation]`)).toHaveCount(2);
  expect(await yw.locator("[data-conversation]").evaluateAll((els) => els.map((e) => e.getAttribute("data-conversation")))).toEqual([newest, older, kv]);
  await expect(yw.locator(`[data-conversation="${kv}"] .yw-first`)).toHaveText("Implement leveled compaction");
  // One machine: no machine headings, the repo is the only one.
  await expect(yw.locator("[data-host-head]")).toHaveCount(0);
  // Over the Running footer, not under it.
  const [list, running] = await Promise.all([yw.boundingBox(), page.locator("[data-ov-main] > [data-ov-running]").boundingBox()]);
  expect(list!.y).toBeLessThan(running!.y);

  // Continue here: a terminal tab named after it on the machine's page, on its pane.
  const row = yw.locator(`[data-conversation="${older}"]`);
  await row.click();
  await row.locator("[data-continue-here]").click();
  await expect(page).toHaveURL(new RegExp(`/p/${PERSONAL}[^/]*/machines.*pane=\\d+`));
  const pane = Number(new URL(page.url()).searchParams.get("pane"));
  await expect
    .poll(() =>
      page.evaluate((pane) => {
        const c = (window as unknown as { __app: { client: { state: { tabs: { id: number; name: string; layout: { panes: [number, unknown][] } }[] } | null } } }).__app.client;
        return c.state?.tabs.find((t) => t.layout.panes.some(([p]) => p === pane))?.name ?? null;
      }, pane),
    )
    .toBe("Add a --dry-run flag to bin/reconcile");
});

test("a team's project lists no one's conversations", async ({ page }) => {
  seed("ledgerly", "Bump Rails to 7.2", 5);
  // Nor asks for the project's Cloud workspaces where the reader has none
  // (the fixture's platform says hosted is off): a 404 there (Arugula #2208).
  const asked: string[] = [];
  page.on("request", (q) => /\/api\/projects\/[^/]+\/workspaces$/.test(new URL(q.url()).pathname) && asked.push(q.url()));
  await overview(page, TEAM);
  await expect(page.locator("[data-ov-empty]")).toBeVisible();
  await expect(page.locator("[data-ov-your-work]")).toHaveCount(0);
  expect(asked).toEqual([]);
});

// Arugula #2135: folded on the Overview, it's folded after a reload and on
// the machine's own page too, as the machine keeps it for its owner; a
// folder hides from its ⋯ and Hidden (1) brings it back. Left open, with
// nothing hidden.
test("folded on the Overview stays folded, and on the machine's own page; a hidden folder comes back from Hidden (1)", async ({ page }) => {
  rmSync(join(claude, "projects"), { recursive: true, force: true });
  seed("ledgerly", "Reconcile the March statements", 3);
  seed("tiny-kv", "Implement leveled compaction", 1);
  await overview(page, PERSONAL);
  const yw = page.locator("[data-ov-your-work]");
  await expect(yw.locator("[data-repo] .yw-repo-name")).toHaveText(["tiny-kv", "ledgerly"]);

  await yw.locator("[data-yw-fold]").click();
  await expect(yw.locator("[data-yw-unfold] h2")).toHaveText("Conversations (2)");
  await expect(yw.locator("[data-conversation]")).toHaveCount(0);
  await page.reload();
  await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
  await expect(yw.locator("[data-yw-unfold] h2")).toHaveText("Conversations (2)");

  // The machine's own page, with nothing open: its Your work is folded too.
  await page.addInitScript(() => Object.assign(window, { __arugulaFirstRun: true }));
  await open(page);
  await page.evaluate(() => {
    const c = window.__arugula.client;
    for (const s of c.state!.sessions) c.intent({ op: "close_session", session: s.id });
  });
  const home = page.locator("[data-your-work-home]");
  await expect(home.locator("[data-yw-unfold]")).toHaveText("Conversations (2)");
  // Opened there, it's open on the Overview.
  await home.locator("[data-yw-unfold]").click();
  await expect(home.locator(".page-head h1")).toHaveText("Your work");
  await overview(page, PERSONAL);
  await expect(yw.locator(".ov-head h2")).toHaveText("Your work");

  // Hide this folder from its ⋯, then Hidden (1) and Show.
  await yw.locator(`[data-repo="${join(work, "ledgerly")}"] [data-folder-more]`).click();
  await page.getByRole("menuitem", { name: "Hide this folder" }).click();
  await expect(yw.locator("[data-repo] .yw-repo-name")).toHaveText(["tiny-kv"]);
  await expect(yw.locator("[data-hidden-toggle]")).toHaveText("Hidden (1)");
  await yw.locator("[data-hidden-toggle]").click();
  await yw.locator(`[data-hidden-folder="${join(work, "ledgerly")}"]`).getByRole("button", { name: "Show" }).click();
  await expect(yw.locator("[data-repo] .yw-repo-name")).toHaveText(["tiny-kv", "ledgerly"]);
  await expect(yw.locator("[data-hidden-toggle]")).toHaveCount(0);
});

// Arugula #2135: a daemon from before answers neither `folded` nor
// `hidden`. Its list shows open with nothing hidden, and there's no fold
// or Hide this folder to try on it, so it's never asked to keep one.
test("a daemon from before #2135 shows its list open, with no fold or Hide this folder", async ({ page }) => {
  rmSync(join(claude, "projects"), { recursive: true, force: true });
  seed("ledgerly", "Reconcile the March statements", 3);
  const asked: string[] = [];
  await page.route(/\/api\/conversations(\?|$)/, async (r) => {
    const res = await r.fetch();
    const { folded: _f, hidden: _h, ...old } = await res.json();
    await r.fulfill({ response: res, json: old });
  });
  page.on("request", (q) => q.url().includes("/api/conversations/view") && asked.push(q.url()));
  await overview(page, PERSONAL);
  const yw = page.locator("[data-ov-your-work]");
  await expect(yw.locator("[data-repo] .yw-repo-name")).toHaveText(["ledgerly"]);
  await expect(yw.locator(".ov-head h2")).toHaveText("Your work");
  await expect(yw.locator("[data-yw-fold]")).toHaveCount(0);
  await expect(yw.locator("[data-folder-more]")).toHaveCount(0);
  await expect(yw.locator("[data-hidden-toggle]")).toHaveCount(0);
  expect(asked).toEqual([]);
});

// Arugula #2208: on the personal project, the reader's own Cloud workspace
// is one of their machines, beside their laptop. A stand-in fleet
// (your-work-cloud-page.tsx): the app frame's fixture has no session to
// say a box is the reader's, so which machines are theirs is
// machine-list.test.mjs's (`yourWorkHosts`).
async function cloud(page: Page, query = "") {
  const body = await fixturePage("./your-work-cloud-page.tsx");
  await page.route(/\/your-work-cloud(\?|$)/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/your-work-cloud${query}`);
}

test("your Cloud workspace's conversations list beside your laptop's, and Continue here goes on there", async ({ page }) => {
  await cloud(page);
  const yw = page.locator("[data-ov-your-work]");
  await expect(yw.locator("[data-host-head]")).toHaveText([/^mini/, /^ws/]);
  await expect(yw.locator('[data-host="ws"] .yw-repo-name')).toHaveText(["tiny-kv"]);
  await expect(yw.locator('[data-host="mini"] .yw-repo-name')).toHaveText(["ledgerly"]);
  const row = yw.locator('[data-conversation="c-ws"]');
  await row.click();
  await row.locator("[data-continue-here]").click();
  await expect.poll(() => page.evaluate(() => window.__fx.shown)).toEqual([{ host: "ws", pane: 7 }]);
  expect(await page.evaluate(() => window.__fx.asked.filter((a) => a.method === "POST"))).toEqual([{ host: "ws", method: "POST", path: "/api/conversations/continue", body: { id: "c-ws", home: false } }]);
});

test("a paused Cloud workspace isn't woken to be read: it says it's asleep, Wake it wakes it, then its list shows", async ({ page }) => {
  const opened: string[] = [];
  await page.route("**/api/projects/prj_1/workspaces/hw_1", (r) => {
    opened.push(r.request().method());
    return r.fulfill({ json: { id: "hw_1", project: "prj_1", state: "paused", asked: "wake", error: null } });
  });
  await cloud(page, "?only=ws&asleep");
  const yw = page.locator("[data-ov-your-work]");
  const asleep = yw.locator('[data-yw-asleep="ws"]');
  await expect(asleep).toContainText("ws, your Cloud workspace, is asleep.");
  await expect(yw.locator("[data-conversation]")).toHaveCount(0);
  // Asked nothing while it sleeps, and the page has a line to show.
  await expect.poll(() => page.evaluate(() => window.__fx.counted.at(-1))).toBe(1);
  expect(await page.evaluate(() => window.__fx.asked)).toEqual([]);
  await asleep.locator("[data-yw-wake]").click();
  await expect(asleep.locator("[data-yw-wake]")).toHaveText("Waking…");
  await expect(asleep.locator("[data-yw-wake]")).toBeDisabled();
  expect(opened).toEqual(["GET"]);
  // Its daemon back: the fleet has it connected, and its list is read.
  await page.evaluate(() => window.__fx.set("connected"));
  await expect(asleep).toHaveCount(0);
  await expect(yw.locator('[data-conversation="c-ws"]')).toBeVisible();
});
