// M6b in the client: an agent block started from the pane menu (desktop)
// and from the sheet (phone), with its permission card, tool-call output in
// a read-only terminal, and the composer. The agent is the scripted fake
// ACP server the daemon's tests use, so nothing here costs anything.

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { devices, expect, test, type Page } from "@playwright/test";
import { menu, paneEl, panes, reset, text, settingsRow, closeSettingsPage } from "./helpers";

const fake = fileURLToPath(new URL("../../crates/daemon/tests/fake_acp.py", import.meta.url));

async function startFake(page: Page, prompt: string) {
  const dialog = page.getByRole("dialog", { name: "Start an agent" });
  await expect(dialog).toBeVisible();
  await dialog.locator("select[name=agent]").selectOption("acp");
  await dialog.locator("input[name=acp]").fill(`python3 ${fake}`);
  await dialog.locator("textarea[name=prompt]").fill(prompt);
  await dialog.getByRole("button", { name: "Start" }).click();
  await expect(dialog).toBeHidden();
}

const agentBlock = (page: Page) =>
  page.evaluate(() => window.__arugula.client.state!.panes.find((p) => p.type === "agent")?.id ?? null);

test.describe("desktop", () => {
  test("an agent block asks, runs, shows its output, and takes messages", async ({ page }) => {
    // The expanded launcher must keep Start reachable on a short desktop.
    await page.setViewportSize({ width: 1280, height: 500 });
    await reset(page);
    const [term] = await panes(page);
    await menu(page, paneEl(page, term), "Start an agent…");
    await startFake(page, "run ls --color");
    await expect.poll(() => agentBlock(page)).not.toBeNull();
    const id = (await agentBlock(page))!;
    expect(await panes(page)).toEqual([term, id]);
    const block = paneEl(page, id);

    // The permission card; approving runs it.
    const card = block.getByRole("alertdialog", { name: "Allow ls --color?" });
    await expect(card).toContainText("Bash wants to run");
    await expect(block.locator(".agent-status")).toHaveCount(0);
    await card.getByRole("button", { name: "Approve" }).click();
    await expect(card).toBeHidden();
    // Its output, in a read-only terminal (colours and all).
    const tool = block.locator(".agent-tool").first();
    await expect(tool.locator(".agent-tool-status")).toHaveText("completed");
    await expect(tool.locator(".xterm-rows")).toContainText("ran: ls --color");
    await expect(block.locator(".agent-msg")).toContainText("Ran it.");
    await expect(block.locator(".agent-cost")).toContainText("$0.01");

    // The composer.
    await block.locator(".agent-composer textarea").fill("hello");
    await block.locator(".agent-composer textarea").press("Enter");
    await expect(block.locator(".agent-user").last()).toHaveText("hello");
    await expect(block.locator(".agent-msg").last()).toHaveText("Hello! I am fake.");
    await expect(block.locator(".agent-cost")).toContainText("$0.02 (last $0.01)");

    // Deny, then Stop a slow turn.
    await block.locator(".agent-composer textarea").fill("run rm -rf /tmp/nope");
    await block.getByRole("button", { name: "Send" }).click();
    await block.getByRole("button", { name: "Deny", exact: true }).click();
    await expect(block.locator(".agent-msg").last()).toHaveText("Not allowed.");
    await block.locator(".agent-composer textarea").fill("slow");
    await block.getByRole("button", { name: "Send" }).click();
    await expect(block.locator(".agent-msg").last()).toContainText("tick 2");
    await block.getByRole("button", { name: "Stop" }).click();
    await expect(block.getByRole("button", { name: "Stop" })).toBeHidden();
    await expect(block.locator(".agent-status")).toHaveText("Ready");

    // The tab is named after it once it's active; it closes like any pane.
    await page.evaluate((b) => window.__arugula.client.intent({ op: "close_pane", pane: b }), id);
    await expect.poll(() => panes(page)).toEqual([term]);
  });

  // Arugula #2289: the header's ⋯ restarts a working (stuck) agent in the
  // same block on the same conversation, after a confirm; idle, at once.
  test("Restart agent in the header's ⋯ brings the agent back on the same conversation", async ({ page }) => {
    await reset(page);
    const [term] = await panes(page);
    await menu(page, paneEl(page, term), "Start an agent…");
    await startFake(page, "remember kestrel");
    await expect.poll(() => agentBlock(page)).not.toBeNull();
    const id = (await agentBlock(page))!;
    const block = paneEl(page, id);
    await expect(block.locator(".agent-msg").last()).toHaveText("OK");
    const session = () => page.evaluate((b) => window.__arugula.client.request("GET", `/api/blocks/${b}`).then((r) => r.json<{ state: { session_id: string | null } }>()).then((s) => s.state.session_id), id);
    const before = await session();
    expect(before).not.toBeNull();

    await block.locator(".agent-composer textarea").fill("slow");
    await block.getByRole("button", { name: "Send" }).click();
    await expect(block.locator(".agent-msg").last()).toContainText("tick 1");
    await page.locator(`[data-pane-more="${id}"]`).click();
    await page.getByRole("menuitem", { name: /^Restart agent/ }).click();
    // Working, it asks first; a click straight after is a double-click's, ignored.
    const confirm = page.getByRole("menuitem", { name: /restart it anyway/ });
    await expect(confirm).toBeVisible();
    await page.waitForTimeout(600);
    await confirm.click();
    const notes = block.locator(".agent-note", { hasText: "Restarted the agent" });
    await expect(notes).toHaveText(["Restarted the agent, cutting its turn off"]);
    await expect(block.locator(".agent-status")).toHaveText("Ready");
    expect(await session()).toBe(before);

    // The conversation is the same one: the agent remembers.
    await block.locator(".agent-composer textarea").fill("recall");
    await block.locator(".agent-composer textarea").press("Enter");
    await expect(block.locator(".agent-msg").last()).toHaveText("You said kestrel.");

    // Idle, there's nothing to confirm.
    await page.locator(`[data-pane-more="${id}"]`).click();
    await page.getByRole("menuitem", { name: /^Restart agent/ }).click();
    await expect(notes).toHaveText(["Restarted the agent, cutting its turn off", "Restarted the agent"]);
    await expect(block.locator(".agent-status")).toHaveText("Ready");
    expect(await session()).toBe(before);
  });

  // Arugula #1386: on the pane menu itself, not only in a submenu, and it
  // starts the agent beside the pane as the palette's does.
  test("the pane menu's own Start an agent… opens the dialog", async ({ page }) => {
    await reset(page);
    const [term] = await panes(page);
    await paneEl(page, term).click({ button: "right", position: { x: 60, y: 60 } });
    await page.locator(".menu > .menu-item:not(.menu-parent)", { hasText: "Start an agent…" }).click();
    await startFake(page, "hello");
    await expect.poll(() => agentBlock(page)).not.toBeNull();
    expect(await panes(page)).toEqual([term, (await agentBlock(page))!]);
  });
});

test("a command's plain output is text, ending at its last line; only colours get a terminal", async ({ page }) => {
  await reset(page);
  const [term] = await panes(page);
  await menu(page, paneEl(page, term), "Start an agent…");
  await startFake(page, "plain make");
  await expect.poll(() => agentBlock(page)).not.toBeNull();
  const block = paneEl(page, (await agentBlock(page))!);
  await block.getByRole("button", { name: "Approve" }).click();
  const tool = block.locator(".agent-tool").first();
  await expect(tool.locator(".agent-tool-status")).toHaveText("completed");
  await expect(tool.locator("pre.agent-tool-text")).toContainText("line 40");
  // Each terminal restyles the whole page: plain text doesn't get one.
  await expect(tool.locator(".xterm")).toHaveCount(0);
  // Longer than its box, it shows the end, as a terminal does.
  const shows = await tool.locator("pre.agent-tool-text").evaluate((pre) => {
    const box = pre.getBoundingClientRect();
    const text = document.createRange();
    text.selectNodeContents(pre);
    const rects = [...text.getClientRects()];
    return { overflows: pre.scrollHeight > pre.clientHeight, end: rects[rects.length - 1].bottom <= box.bottom + 1, start: rects[0].top >= box.top };
  });
  expect(shows).toEqual({ overflows: true, end: true, start: false });

  await block.locator(".agent-composer textarea").fill("run ls --color");
  await block.getByRole("button", { name: "Send" }).click();
  await block.getByRole("button", { name: "Approve" }).click();
  await expect(block.locator(".agent-tool").last().locator(".xterm-rows")).toContainText("ran: ls --color");
  await expect(block.locator(".agent-tool .xterm")).toHaveCount(1);
});

// M71: an image pasted into the composer goes with the prompt as an image
// (the fake agent says it takes them), and the transcript shows it; one
// dropped on the block waits beside it until it's removed.
test("an image pasted into the composer reaches the agent and shows in the transcript", async ({ page }) => {
  await reset(page);
  const [term] = await panes(page);
  await menu(page, paneEl(page, term), "Start an agent…");
  const dialog = page.getByRole("dialog", { name: "Start an agent" });
  await dialog.locator("select[name=agent]").selectOption("acp");
  await dialog.locator("input[name=acp]").fill(`python3 ${fake} --images`);
  await dialog.locator("textarea[name=prompt]").fill("hello");
  await dialog.getByRole("button", { name: "Start" }).click();
  await expect.poll(() => agentBlock(page)).not.toBeNull();
  const block = paneEl(page, (await agentBlock(page))!);
  await expect(block.locator(".agent-msg").last()).toHaveText("Hello! I am fake.");

  const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
  const give = (selector: string, event: "paste" | "drop", name: string) =>
    block.locator(selector).evaluate(
      (el, [b64, event, name]) => {
        const dt = new DataTransfer();
        dt.items.add(new File([Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))], name, { type: "image/png" }));
        el.dispatchEvent(
          event === "paste"
            ? new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true })
            : new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true }),
        );
      },
      [png, event, name] as const,
    );
  const composer = block.locator(".agent-composer");
  // A long-press or right-click in the box is the browser's (its Paste
  // pastes an image on a phone); elsewhere on the block, the pane's menu.
  await composer.locator("textarea").click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Start an agent…" })).toHaveCount(0);
  await block.locator(".agent-log").click({ button: "right" });
  await expect(page.getByRole("menuitem").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menuitem")).toHaveCount(0);
  await give(".agent-composer textarea", "paste", "shot.png");
  await expect(composer.locator(".agent-attached-file img")).toHaveCount(1);
  await expect(composer.locator(".agent-attached-file img")).toHaveAttribute("src", /^data:image\/png;base64,/);
  await expect(composer.locator("textarea")).toHaveValue("");
  await give(".agent-log", "drop", "other.png");
  await expect(composer.locator(".agent-attached-file")).toHaveCount(2);
  await composer.getByRole("button", { name: "Remove other.png" }).click();
  await expect(composer.locator(".agent-attached-file")).toHaveCount(1);

  await composer.locator("textarea").fill("look");
  await composer.locator("textarea").press("Enter");
  await expect(block.locator(".agent-msg").last()).toHaveText("Saw 1 image(s) ['image/png']; text []");
  await expect(composer.locator(".agent-attached-file")).toHaveCount(0);
  const shown = block.locator(".agent-user").last().locator(".agent-image img");
  await expect(shown).toBeVisible();
  expect(await shown.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1);
  // Arugula #85: from a data: URL (control's page allows no blob:), and a
  // click shows it full size over the page, which Escape closes.
  expect(await shown.getAttribute("src")).toMatch(/^data:image\/png;base64,/);
  await shown.click();
  const viewer = page.locator("[data-image-viewer] img");
  await expect(viewer).toBeVisible();
  expect(await viewer.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-image-viewer]")).toHaveCount(0);
});

// #166: "From now on…" on a card makes a standing rule the daemon keeps:
// the next agent block started there never asks, the session menu lists
// the rule, and forgetting it there brings the card back.
test("a standing rule outlives its block and is forgotten from the account menu", async ({ page }) => {
  await reset(page);
  await page.evaluate(() => window.__arugula.client.request("DELETE", "/api/rules"));
  const [term] = await panes(page);
  const agents = () => page.evaluate(() => window.__arugula.client.state!.panes.filter((p) => p.type === "agent").map((p) => p.id));

  await menu(page, paneEl(page, term), "Start an agent…");
  await startFake(page, "run make -j4");
  await expect.poll(agents).toHaveLength(1);
  const first = paneEl(page, (await agents())[0]);
  const card = first.getByRole("alertdialog", { name: "Allow make -j4?" });
  await card.getByRole("button", { name: "From now on…" }).click();
  const form = card.getByRole("form", { name: "A standing rule" });
  // Bash's first word by default; this directory by default.
  await expect(form.locator("input[name=prefix]")).toHaveValue("make");
  await expect(form.locator("select[name=scope]")).toHaveValue("cwd");
  await form.getByRole("button", { name: "Allow from now on" }).click();
  await expect(card).toBeHidden();
  await expect(first.locator(".agent-note").filter({ hasText: /Allowed make -j4, and from now on: Bash make… in / })).toBeVisible();

  // Another block in the same place: no card.
  await menu(page, paneEl(page, term), "Start an agent…");
  await startFake(page, "run make test");
  await expect.poll(agents).toHaveLength(2);
  const second = paneEl(page, (await agents())[1]);
  await expect(second.locator(".agent-msg")).toContainText("Ran it.");
  await expect(second.locator(".agent-note").filter({ hasText: /Allowed make test \(standing rule: Bash make… in / })).toBeVisible();

  // Settings lists it; Forget, and the next request asks again.
  await settingsRow(page, "Permission rules…");
  const dialog = page.getByRole("dialog", { name: "Permission rules" });
  await expect(dialog.locator("[data-rule]")).toHaveCount(1);
  await expect(dialog.locator("[data-rule=\"0\"] .rule-text")).toContainText("Bash commands starting “make” in ");
  await dialog.locator("[data-rule=\"0\"]").getByRole("button", { name: "Forget" }).click();
  await expect(dialog.locator("[data-rule]")).toHaveCount(0);
  await expect(dialog).toContainText("No standing tool rules yet");
  await dialog.getByRole("button", { name: "Close" }).click();
  await closeSettingsPage(page);
  await second.locator(".agent-composer textarea").fill("run make install");
  await second.getByRole("button", { name: "Send" }).click();
  await expect(second.getByRole("alertdialog", { name: "Allow make install?" })).toBeVisible();
  await second.getByRole("button", { name: "Deny", exact: true }).click();
});

// #111: Codex's adapter isn't in the run's agents directory (Claude Code's
// is the fake), and Install runs a stand-in npm (playwright.config.ts).
test("an adapter that isn't installed: its command to copy, and Install in a pane", async ({ page }) => {
  rmSync(join(process.env.ARUGULA_AGENTS_DIR!, "codex"), { recursive: true, force: true });
  await reset(page);
  const status = () =>
    page.evaluate(async () => {
      const r = await window.__arugula.client.request("GET", "/api/agents/adapters");
      return (await r.json<{ adapters: { kind: string; state: string; on_path?: boolean; npm: string }[] }>()).adapters.find((a) => a.kind === "codex")!;
    });
  const before = await status();
  test.skip(before.state === "installed", "codex-acp is on this machine's PATH");
  expect(before.state).toBe("missing");
  const pinned = /^npm install --prefix \S+\/codex @agentclientprotocol\/codex-acp@\d+\.\d+\.\d+$/;
  expect(before.npm).toMatch(pinned);
  const [term] = await panes(page);

  // A block started anyway says why once, with the command and Install.
  await page.evaluate((t) => window.__arugula.client.newAgent({ config: { agent: "codex" }, vm: false, split: t, from: t }), term);
  await expect.poll(() => agentBlock(page)).not.toBeNull();
  const id = (await agentBlock(page))!;
  const block = paneEl(page, id);
  await expect(block.locator(".agent-error")).toHaveText("the agent couldn't start: Codex's adapter isn't installed");
  await expect(block.locator("[data-adapter-npm]")).toHaveText(pinned);
  await expect(block.getByRole("button", { name: "Install" })).toBeVisible();
  await expect(block.getByRole("button", { name: "Copy" })).toBeVisible();

  // The dialog says so before Start, which waits for it.
  await menu(page, paneEl(page, term), "Start an agent…");
  const dialog = page.getByRole("dialog", { name: "Start an agent" });
  await dialog.locator("select[name=agent]").selectOption("codex");
  await expect(dialog.locator(".adapter-help")).toContainText("Codex's adapter isn't installed");
  await expect(dialog.locator("[data-adapter-npm]")).toHaveText(pinned);
  await expect(dialog.getByRole("button", { name: "Start" })).toBeDisabled();
  // Claude Code's is installed: nothing to say.
  await dialog.locator("select[name=agent]").selectOption("claude");
  await expect(dialog.locator(".adapter-help")).toBeHidden();
  await expect(dialog.getByRole("button", { name: "Start" })).toBeEnabled();
  // On a VM it installs its own (where VMs are set up, #180).
  await dialog.locator("select[name=agent]").selectOption("codex");
  if (await page.evaluate(() => window.__arugula.client.has("vms"))) {
    await dialog.locator("input[name=vm]").check();
    await expect(dialog.locator(".adapter-help")).toBeHidden();
    await dialog.locator("input[name=vm]").uncheck();
  } else {
    await expect(dialog.locator("input[name=vm]")).toHaveCount(0);
  }

  // Install: the command runs in a new pane to watch.
  await dialog.getByRole("button", { name: "Install" }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(() => panes(page)).toHaveLength(3);
  const pane = (await panes(page)).find((p) => p !== term && p !== id)!;
  // (The pane is narrow: its lines wrap.)
  await expect.poll(async () => (await text(page, pane)).replace(/\s/g, ""), { timeout: 15_000 }).toContain("Installed@agentclientprotocol/codex-acp@");
  await expect.poll(() => text(page, pane)).toContain("exited with code 0");
  expect((await status()).state).toBe("installed");

  // Then the block starts.
  await block.getByRole("button", { name: "Resume" }).click();
  await expect(block.locator(".agent-status")).toHaveText("Ready");
  await expect(block.locator(".agent-error")).toBeHidden();
  await expect(block.locator(".adapter-help")).toBeHidden();
});

// #335: one click installs an adapter (`POST /api/setup/agents/…`, the
// daemon waiting for npm: the stand-in here), then says what changed; an
// install older than the pin is out of date, and the same click updates
// it. (Its state is the Start-an-agent dialog's and the agent block's since
// Lift 7 cut Getting started's Agents step.) Codex's, since Claude Code's
// would also add Arugula's MCP server to the Claude Code on the test
// machine.
test("an adapter's state, and one click that installs or updates it", async ({ page }) => {
  const dir = join(process.env.ARUGULA_AGENTS_DIR!, "codex");
  rmSync(dir, { recursive: true, force: true });
  await reset(page);
  type A = { kind: string; state: string; outdated?: boolean; found: boolean; version?: string; pinned: string };
  const codex = () =>
    page.evaluate(async () => {
      const r = await fetch("/api/setup?part=agents");
      return ((await r.json()) as { adapters: A[] }).adapters.find((a) => a.kind === "codex")!;
    });
  const before = await codex();
  test.skip(before.state === "installed", "codex-acp is on this machine's PATH");
  expect(before.state).toBe("missing");
  expect(typeof before.found).toBe("boolean");

  // One click: installed, and said so.
  const use = () => page.evaluate(async () => (await fetch("/api/setup/agents/codex", { method: "POST", headers: { "content-type": "application/json" }, body: "{}" })).json());
  let o = await use();
  expect(o.ok).toBe(true);
  expect(o.done).toEqual([`Installed Codex's adapter (${before.pinned}): Codex runs as agent panes here.`]);
  expect(await codex()).toMatchObject({ state: "installed", version: before.pinned, outdated: false });
  // Again: nothing to do.
  o = await use();
  expect(o.done).toEqual(["Already set up: Codex runs as agent panes here."]);

  // An older install is out of date, in the status.
  writeFileSync(join(dir, "node_modules/@agentclientprotocol/codex-acp/package.json"), '{"version": "0.0.1"}');
  expect(await codex()).toMatchObject({ state: "installed", version: "0.0.1", outdated: true });
  // The same click updates it.
  o = await use();
  expect(o.done).toEqual([`Updated Codex's adapter from 0.0.1 to ${before.pinned}: agent panes use it from their next start.`]);
  expect(await codex()).toMatchObject({ state: "installed", version: before.pinned, outdated: false });

  // No such agent: said.
  const bad = await page.evaluate(async () => (await fetch("/api/setup/agents/nope", { method: "POST" })).json());
  expect(bad.ok).toBe(false);
});

// Discovery 1, #906: while Arugula's hooks aren't all in Claude Code's
// settings (the run's own CLAUDE_CONFIG_DIR, playwright.config.ts): none,
// or an older install without SessionStart, Getting started at `agents`
// (the hooks' nudge, the hint's Set it up) offers Claude Code's one click
// under Add a machine (Lift 7).
test("Getting started at agents offers Claude Code's one click while its hooks aren't all there", async ({ page }) => {
  const settings = join(process.env.CLAUDE_CONFIG_DIR!, "settings.json");
  rmSync(settings, { force: true });
  try {
    await reset(page);
    const panel = page.getByRole("dialog", { name: "Add a machine" });
    const open = () => page.evaluate(() => dispatchEvent(new CustomEvent("arugula:getting-started", { detail: "agents" })));
    await open();
    await expect(panel.locator("[data-start-offer] [data-start-claude]")).toHaveText("Use Claude Code with Arugula");
    await page.keyboard.press("Escape");

    execFileSync("../target/debug/arugula", ["hooks", "install"], { env: process.env, stdio: "ignore" });
    const v = JSON.parse(readFileSync(settings, "utf8"));
    delete v.hooks.SessionStart;
    writeFileSync(settings, JSON.stringify(v));
    await open();
    await expect(panel.locator("[data-start-offer] [data-start-claude]")).toBeVisible();
    await page.keyboard.press("Escape");
  } finally {
    rmSync(settings, { force: true });
  }
});

test.describe("phone", () => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
  test.use({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch });

  test("start an agent from the sheet and approve it with a thumb", async ({ page }) => {
    await reset(page);
    await page.locator(".sheet-button").click();
    await page.getByRole("button", { name: "New agent" }).click();
    await startFake(page, "run make deploy");
    await expect.poll(() => agentBlock(page)).not.toBeNull();
    const id = (await agentBlock(page))!;
    // It's what the phone shows, full screen, without the terminal key bar.
    await expect.poll(() => page.evaluate(() => window.__arugula.client.active())).toBe(id);
    const block = paneEl(page, id);
    await expect(page.locator(".keybar")).toBeHidden();
    // On a terminal the key bar fits the row without scrolling, and has no "-" key.
    await page.setViewportSize({ width: 360, height: 740 });
    await page.evaluate(() => window.__arugula.client.setActive(window.__arugula.client.state!.panes[0].id));
    const keys = page.locator(".keybar-keys");
    await expect(keys).toBeVisible();
    await expect(page.locator(".keybar").getByRole("button", { name: "Pipe" })).toBeVisible();
    await expect(page.locator(".keybar").getByRole("button", { name: "-", exact: true })).toHaveCount(0);
    expect(await keys.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    mkdirSync("/tmp/claude-arugula-813", { recursive: true });
    await page.locator(".keybar").screenshot({ path: "/tmp/claude-arugula-813/keybar.png" });
    await page.evaluate((id) => window.__arugula.client.setActive(id), id);
    // Its tab was sized to the wider phone while hidden: until the daemon
    // takes this one's size it's drawn scaled down to fit, buttons and all
    // (Arugula #1074).
    await expect(page.locator(".tab-area.scaled")).toHaveCount(0);
    const approve = block.getByRole("button", { name: "Approve" });
    await expect(approve).toBeVisible();
    const box = (await approve.boundingBox())!;
    expect(box.height).toBeGreaterThanOrEqual(40);
    await approve.tap();
    await expect(block.locator(".agent-tool .xterm-rows")).toContainText("ran: make deploy");
    await expect(block.locator(".agent-msg").last()).toHaveText("Ran it.");
    // Needs-you shows in the sheet while it waits, and goes when answered.
    await block.locator(".agent-composer textarea").fill("run git push");
    await block.getByRole("button", { name: "Send" }).tap();
    await expect(block.getByRole("button", { name: "Approve" })).toBeVisible();
    await page.evaluate(() => window.__arugula.client.setActive(window.__arugula.client.state!.panes[0].id));
    await page.locator(".sheet-button").click();
    await expect(page.locator(".needs-you")).toContainText("Needs you");
    await page.locator(".needs-you .sheet-item").first().click();
    await paneEl(page, id).getByRole("button", { name: "Deny", exact: true }).tap();
    await expect(paneEl(page, id).locator(".agent-msg").last()).toHaveText("Not allowed.");
  });

  test("a long-press on a link in the transcript is the browser's; elsewhere, the pane's menu", async ({ page }) => {
    await reset(page);
    await page.locator(".sheet-button").click();
    await page.getByRole("button", { name: "New agent" }).click();
    await startFake(page, "hello");
    await expect.poll(() => agentBlock(page)).not.toBeNull();
    const block = paneEl(page, (await agentBlock(page))!);
    await expect(block.locator(".agent-msg").last()).toHaveText("Hello! I am fake.");
    await block.locator(".agent-log").evaluate((log) => {
      const a = document.createElement("a");
      a.id = "t619-link";
      a.href = "https://example.com/";
      a.textContent = "a link";
      log.append(a);
    });
    const press = (selector: string) =>
      page.evaluate((selector) => {
        const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
        document.querySelector(selector)!.dispatchEvent(e);
        return e.defaultPrevented;
      }, selector);
    expect(await press("#t619-link")).toBe(false);
    await expect(page.getByRole("menuitem")).toHaveCount(0);
    // Selected transcript text keeps the browser's Copy.
    await block.locator(".agent-msg").last().evaluate((el) => {
      getSelection()!.selectAllChildren(el);
    });
    expect(await press(".agent-msg:last-of-type")).toBe(false);
    await page.evaluate(() => getSelection()!.removeAllRanges());
    expect(await press(".agent-log")).toBe(true);
    await expect(page.getByRole("menuitem").first()).toBeVisible();
  });
});
