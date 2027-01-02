// A board card's live session in the app (Arugula
// iss_c62e00eee3b4b953ff054d2951827de8): the drawer draws the card's agent
// pane live with the app's own client to its machine, with Hand off to me
// and Give it back (today's driver), says while you drive, answers the
// pane's question at its top as Swarm does, opens the pane on its machine,
// says when a card has no session yet, and on a phone fills the screen with
// the key bar while you drive. The board's title block says who leads it and
// on what machine, and its panel on the right third has, for your own lead's
// pane, Terminal (Arugula iss_89b78ece43ac3d6271f78d797cdbdc61, Lift 5a). On the app's fixture page
// (app-frame-page.tsx), where the machine `m_suite` is the suite's daemon;
// the board is made up, its agent block a real terminal of the daemon.
import { fileURLToPath } from "node:url";
import { devices, expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { panes, reset } from "./helpers";

const P = "prj_aaaa0002";
const B = "brd_0123456789abcdef0123456789abcdef";
const hookInput = fileURLToPath(new URL("../../crates/daemon/tests/fixtures/s13-hook-ask.json", import.meta.url));
const cli = fileURLToPath(new URL("../../target/debug/arugula", import.meta.url));

test.use({ permissions: ["local-network-access"] });

const row = (id: string, note: string, attachments: unknown[]) => ({ id, rev: 1, pointer: { kind: "none" }, note, status: "none", lane: "doing", attachments, updated_at: 1 });

/** The board: a card whose agent block is `pane` of the suite's daemon, with a PR beside it, and a card with no session; led by `lead`, if given. */
function board(pane: number, lead?: (pane: number) => unknown, grant?: unknown) {
  const agent = { id: "att_agent", role: "work", pointer: { kind: "block", machine: "m_suite", pane: String(pane) }, block: { state: "working", title: "Fixer", branch: "arugula/fix", head: "abc1234", diffstat: { files: 2, added: 5, removed: 1 } } };
  const pr = { id: "att_pr", role: "work", pointer: { kind: "forge_item", id: "fi_7" }, live: { state: "checks_failed", kind: "pr", repo: "arugula-salad/arugula", number: 7, title: "Fix the parser", url: "https://github.com/arugula-salad/arugula/pull/7" } };
  return {
    board: { id: B, project: P, title: "Launch", created_by: "acct_a", created_at: 1, updated_at: 1, goal: "", done_note: "", closed_by: "", progress: { done: 0, total: 0, proven: 0, review: 0, doing: 0 }, ...(lead ? { lead: lead(pane) } : {}) },
    zones: [{ id: "z_doing", rev: 1, title: "Doing", kind: "doing", rows: [row("r_live", "The live one", [agent, pr]), row("r_none", "Not started", [])] }],
    groups: [],
    docs: [],
    ...(grant ? { grant } : {}),
  };
}

/** A fresh pane on the daemon, then the board in the app, led by `lead` if given. */
async function openBoard(page: Page, lead?: (pane: number) => unknown, grant?: unknown): Promise<number> {
  await reset(page);
  const [pane] = await panes(page);
  // The suite's daemon by control's id, `m_suite`, as the hub lists it: the agent panel's lead tab reaches it (#1520).
  await page.route("**/api/hosts", async (r) => {
    const list = (await (await r.fetch()).json()) as { this: string; hosts: unknown[] };
    await r.fulfill({ json: { ...list, hosts: [...list.hosts, { name: list.this, id: "m_suite", urls: [], transport: "tailnet", added_ms: 0, last_seen_ms: null }] } });
  });
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(new RegExp(`/p/${P}`), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.route(new RegExp(`/api/boards/${B}$`), (r) => r.fulfill({ contentType: "application/json", body: JSON.stringify(board(pane, lead, grant)) }));
  await page.goto(`/p/${P}/boards/${B}`);
  return pane;
}

/** The board in the app, with a row's drawer open. */
async function openDrawer(page: Page, which: string): Promise<number> {
  await page.route("**/api/forge/items/fi_7/checks", (r) =>
    r.fulfill({ json: { item: "fi_7", head_sha: "abc", checks: [{ kind: "check_run", name: "web/unit", status: "completed", conclusion: "success", url: null, updated_at: 1 }, { kind: "check_run", name: "e2e (10)", status: "completed", conclusion: "failure", url: "https://github.com/x/runs/1", updated_at: 1 }] } }),
  );
  const pane = await openBoard(page);
  await page.locator(`[data-board-row="${which}"] [data-board-title]`).click();
  await expect(page.locator(`[data-board-drawer="${which}"]`)).toBeVisible();
  return pane;
}

/** Type a line into a terminal through the daemon's API, as another device would. */
async function send(page: Page, pane: number, line: string) {
  await page.evaluate(
    async ({ pane, line }) => {
      await fetch(`/api/panes/${pane}/send`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: line, enter: true }) });
    },
    { pane, line },
  );
}

/** The pane's screen, as its machine has it. */
const text = (page: Page, pane: number) => page.evaluate(async (p) => (await fetch(`/api/panes/${p}/capture?format=text`)).text(), pane);

/** What the drawer's own client shows of the pane. */
const shown = (page: Page, pane: number) =>
  page.evaluate((p) => (window as unknown as { __live: { client(m: string): { panes: Map<number, { view: { text(): string } }> } | undefined } }).__live.client("m_suite")?.panes.get(p)?.view.text() ?? "", pane);

test.describe("on a computer", () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test("the card's session is drawn live; Hand off to me drives it, Give it back lets go; Attached keeps the PR", async ({ page }, info) => {
    const pane = await openDrawer(page, "r_live");
    const drawer = page.locator('[data-board-drawer="r_live"]');
    const live = drawer.locator("[data-board-drawer-live]");
    // The state card, with the block's hooks, and the pane under it.
    await expect(live.locator("[data-board-live-card]")).toHaveAttribute("data-board-attachment", "att_agent");
    await expect(live.locator("[data-board-block-facts]")).toHaveText("arugula/fix@abc1234 · 2 files, +5 −1");
    await expect(live.locator(`[data-live-slot="${pane}"] .xterm`)).toBeVisible();
    // What runs there shows here, drawn by the drawer's own client.
    await send(page, pane, "echo live-$((6*7))");
    await expect.poll(() => shown(page, pane)).toContain("live-42");
    // The agent block left Attached; the PR stayed.
    await expect(drawer.locator("[data-board-drawer-attachments] [data-board-attachment]")).toHaveCount(1);
    await expect(drawer.locator('[data-board-drawer-attachments] [data-board-attachment="att_pr"]')).toBeVisible();
    // A PR it works on is a ForgeRef (Arugula #1629): its mark with failed checks, its id in mono, one link; no state word.
    const ref = drawer.locator('[data-board-attachment="att_pr"] a.k-ref');
    await expect(ref.locator('[data-pr="open"][data-checks="failed"]')).toBeVisible();
    await expect(ref.locator(".k-ref-id")).toHaveText("arugula#7");
    await expect(drawer.locator('[data-board-attachment="att_pr"]')).not.toContainText("checks failed");
    // Its checks are a CheckList: failed first, the passed folded.
    const checks = drawer.locator("[data-board-drawer-checks] [data-kit=checks]");
    await expect(checks.locator('[data-check="failure"]')).toContainText("e2e (10)");
    await expect(checks.locator("[data-checks-passed]")).toContainText("1 passed");
    await drawer.screenshot({ path: info.outputPath("drawer-pr-ref.png") });

    // Hand off to me: you drive, the card says so, and the slot is outlined.
    await live.locator("[data-live-hand-off]").click();
    await expect(live.locator("[data-live-you-drive]")).toHaveText("you are driving");
    await expect(live.locator(".live-pane.driving")).toBeVisible();
    await page.screenshot({ path: info.outputPath("board-live-driving.png") });
    // Typed in the drawer, run on the machine.
    await live.locator(`[data-live-slot="${pane}"]`).click();
    await page.keyboard.type("echo drove-$((2*21))\n");
    await expect.poll(() => text(page, pane)).toContain("drove-42");
    // Escape is the terminal's while you drive: the drawer stays.
    await page.keyboard.press("Escape");
    await expect(drawer).toBeVisible();
    // Give it back.
    await live.locator("[data-live-give-back]").click();
    await expect(live.locator("[data-live-hand-off]")).toBeVisible();
    await expect(live.locator("[data-live-you-drive]")).toHaveCount(0);

    // Open on its machine: the pane, on its machine's page in the app.
    await live.locator("[data-board-live-open]").click();
    // Its machine's page, in the project of the pane's session (the page moves there once it knows, #1161).
    await expect(page).toHaveURL(new RegExp(`/p/prj_[^/]+/machines.*pane=${pane}`));
  });

  test("a pane whose link goes quiet without closing comes back on its own (Arugula #1874)", async ({ page }) => {
    const lines: string[] = [];
    page.on("console", (m) => lines.push(m.text()));
    const pane = await openDrawer(page, "r_live");
    await send(page, pane, "echo before-$((6*7))");
    await expect.poll(() => shown(page, pane)).toContain("before-42");
    // The link stays open and brings nothing more: a laptop that slept, a
    // network that changed under it. Its drawer used to show the pane as
    // it was, taking no keys, until a refresh.
    await page.evaluate(() => {
      const c = (window as unknown as { __live: { client(m: string): { link: { onText(): void; onBinary(): void } } } }).__live.client("m_suite");
      c.link.onText = () => {};
      c.link.onBinary = () => {};
    });
    await send(page, pane, "echo after-$((6*7))");
    // Asked to answer, it doesn't: dropped, dialed again, and drawn.
    await expect.poll(() => shown(page, pane), { timeout: 20_000 }).toContain("after-42");
    expect(lines.some((l) => /arugula: link to .* closed after \d+ms up: no answer to a heartbeat/.test(l))).toBe(true);
  });

  test("the session's question is at the top of the drawer, answered in place", async ({ page }) => {
    const pane = await openDrawer(page, "r_live");
    await send(page, pane, `out=$(${cli} ask < ${hookInput}); echo "$out" | grep -o '"Which [a-z ]*?":"[^"]*"'`);
    const drawer = page.locator('[data-board-drawer="r_live"]');
    const ask = drawer.locator("[data-board-drawer-ask]");
    await expect(ask).toBeVisible();
    await expect(ask.locator("h3")).toHaveText("Claude Code asks");
    // Above everything else the drawer says.
    const top = await ask.boundingBox();
    const lane = await drawer.locator(".board-drawer-lane").boundingBox();
    expect(top!.y).toBeLessThan(lane!.y);
    await ask.locator('[data-question="0"]').getByRole("radio", { name: /^Blue/ }).click();
    await ask.locator('[data-question="1"]').getByRole("checkbox", { name: /Pear/ }).check();
    await ask.locator('[data-question="2"]').getByRole("radio", { name: /^Cat/ }).click();
    await ask.getByRole("button", { name: "Submit" }).click();
    await expect(ask).toHaveCount(0);
    await expect.poll(() => text(page, pane)).toContain('"Which colour do you prefer?":"Blue"');
  });

  test("on a teammate's computer you watch: Hand off is off, and the slot says why", async ({ page }) => {
    const pane = await openDrawer(page, "r_live");
    const live = page.locator('[data-board-drawer="r_live"] [data-board-drawer-live]');
    await expect(live.locator("[data-live-hand-off]")).toBeVisible();
    // As the daemon tells a guest: the roles it has in each session (a teammate's machine).
    await page.evaluate((p) => {
      const c = (window as unknown as { __live: { client(m: string): { state: { roles?: unknown; tabs: unknown }; sessionOfPane(p: number): number | null; emit(): void } } }).__live.client("m_suite");
      c.state.roles = [[c.sessionOfPane(p), "editor"]];
      c.emit();
    }, pane);
    await expect(live.locator("[data-live-watching]")).toContainText("teammate's computer");
    await expect(live.locator("[data-live-hand-off]")).toHaveCount(0);
    await expect(live.locator(`[data-live-slot="${pane}"] .xterm`)).toBeVisible();
  });

  test("watching, the session's question says who answers it, with no answers of yours", async ({ page }) => {
    const pane = await openDrawer(page, "r_live");
    // Its live pane is up (its client is held) before it's told the role.
    await expect(page.locator('[data-board-drawer="r_live"] [data-board-drawer-live] [data-live-hand-off]')).toBeVisible();
    // As the daemon tells a guest who only watches the session.
    await page.evaluate((p) => {
      const c = (window as unknown as { __live: { client(m: string): { state: { roles?: unknown }; sessionOfPane(p: number): number | null; emit(): void } } }).__live.client("m_suite");
      c.state.roles = [[c.sessionOfPane(p), "viewer"]];
      c.emit();
    }, pane);
    await send(page, pane, `${cli} ask < ${hookInput} > /dev/null`);
    const need = page.locator('[data-board-drawer="r_live"] [data-board-drawer-ask] [data-need]');
    // Its machine's owner: by name where the hub's directory says it (not this page, a daemon's own).
    await expect(need).toContainText("asks its owner");
    await expect(need).toContainText("an editor answers it");
    await expect(need.getByRole("button", { name: "Submit" })).toHaveCount(0);
  });

  test("a card with no session says so, and starts none", async ({ page }) => {
    await openDrawer(page, "r_none");
    const live = page.locator('[data-board-drawer="r_none"] [data-board-drawer-live]');
    await expect(live.locator("[data-board-live-none]")).toHaveText("No session yet.");
    await expect(live.locator("button")).toHaveCount(0);
  });
});

test.describe("its lead", () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test("your own lead whose pane is here: the board's one tab, Chat its channel and Agent its lead, live (#1520, Arugula #2387), and not in the title block (#1571)", async ({ page }, info) => {
    await openBoard(page, (pane) => ({ machine: "m_suite", machine_name: "suite-box", session: "Product Improvements", pane, at: 1 }));
    await expect(page.locator("[data-board-head]")).not.toContainText("suite-box");
    await expect(page.locator("[data-board-head]")).not.toContainText(/\blead\b/);
    const side = page.locator(".board-desk-side [data-kit=panel]");
    // The board's tab, on its channel; no switch beside it.
    await expect(side.locator("[role=tab][aria-selected=true]")).toHaveText("# Launch");
    await expect(side.locator('[data-panel-view="chat"]')).toHaveAttribute("aria-pressed", "true");
    // Chat is off on this page: the channel says so, and no terminal.
    await expect(side.locator("[data-panel-body]")).toContainText("Rooms come with chat");
    await expect(side.locator("[data-panel-terminal]")).toHaveCount(0);
    // Agent: its lead, live in a well; Chat again, its channel.
    await side.locator('[data-panel-view="agent"]').click();
    await expect(side.locator("[role=tab][aria-selected=true]")).toHaveText("# Launch");
    await expect(side.locator("[data-kit=well] [data-panel-terminal]")).toBeVisible({ timeout: 20_000 });
    await page.screenshot({ path: info.outputPath("board-lead.png") });
    await side.locator('[data-panel-view="chat"]').click();
    await expect(side.locator("[data-panel-terminal]")).toHaveCount(0);
  });

  test("a lead whose pane isn't here, or a teammate's: Agent says why", async ({ page }) => {
    // Its pane is gone from your machine.
    await openBoard(page, (pane) => ({ machine: "m_suite", machine_name: "suite-box", session: "lead", pane: pane + 1000, at: 1 }));
    const side = page.locator(".board-desk-side [data-kit=panel]");
    await side.locator('[data-panel-view="agent"]').click();
    await expect(side.locator("[role=tab][aria-selected=true]")).toHaveText("# Launch");
    await expect(side.locator("[data-panel-agent-why]")).toBeVisible();
    // A teammate's machine, which this page doesn't reach.
    await openBoard(page, () => ({ machine: "m_team", machine_name: "jos-box", session: "Jo's lead", pane: 99_999, at: 1 }));
    await side.locator('[data-panel-view="agent"]').click();
    await expect(side.locator("[data-panel-agent-why]")).toBeVisible();
  });

  test("a board no one leads: its row says so, and Agent says how it gets one (Arugula #2387)", async ({ page }) => {
    await openBoard(page);
    await expect(page.locator("[data-board-heading]")).toHaveText("Launch");
    const side = page.locator(".board-desk-side [data-kit=panel]");
    await expect(side.locator("[role=tab][aria-selected=true]")).toHaveText("# Launch");
    await expect(side.locator("[data-panel-head]")).toHaveAttribute("data-panel-head", "No lead yet");
    await side.locator('[data-panel-view="agent"]').click();
    await expect(side.locator("[data-panel-no-lead]")).toBeVisible();
    // Ask your chief of staff: its conversation, opened in place from its strip (Arugula #2466).
    await side.locator("[data-panel-no-lead-ask]").click();
    await expect(side).toHaveAttribute("data-panel", "chief");
    await expect(page.locator(".board-desk-side [data-chief-strip]")).toHaveAttribute("data-chief-strip", "open");
  });
});

test.describe("on a phone", () => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
  test.use({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch });

  test("the drawer is the whole screen, with the key bar while you drive", async ({ page }, info) => {
    const pane = await openDrawer(page, "r_live");
    const drawer = page.locator('[data-board-drawer="r_live"]');
    const live = drawer.locator("[data-board-drawer-live]");
    await expect(live.locator(`[data-live-slot="${pane}"] .xterm`)).toBeVisible();
    const box = await drawer.boundingBox();
    expect(box!.y).toBeLessThanOrEqual(1);
    expect(box!.height).toBeGreaterThanOrEqual(viewport.height - 2);
    await expect(live.locator(".keybar")).toHaveCount(0);
    await live.locator("[data-live-hand-off]").tap();
    await expect(live.locator(".keybar")).toBeVisible();
    await page.screenshot({ path: info.outputPath("board-live-phone.png") });
    // A key from the bar reaches the pane.
    await send(page, pane, "IFS= read -r x; printf 'got[%q]\\n' \"$x\"");
    await live.locator(".keybar").getByRole("button", { name: "Tab" }).tap();
    await send(page, pane, "");
    await expect.poll(() => text(page, pane)).toContain("got[$'\\t']");
  });
});

test.describe("its grant (Arugula #1416)", () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  const GRANT = {
    id: "grt_1",
    person: "acct_a",
    person_name: "Sam",
    lead_machine: { id: "m_geek", name: "geek" },
    machines: [
      { id: "m_geek", name: "geek" },
      { id: "m_mini", name: "jake-mini" },
    ],
    cap: 3,
    running: 1,
    created_at: 1,
    mine: true,
  };

  test("the board's grant is a line under its lead, and Revoke takes it off", async ({ page }, info) => {
    const lead = (pane: number) => ({ machine: "m_suite", machine_name: "suite-box", session: "Lead · Launch", pane, at: 1 });
    const pane = await openBoard(page, lead, GRANT);
    const line = page.locator("[data-board-head] [data-board-grant]");
    await expect(line.locator("[data-board-grant-line]")).toHaveText("Grant: lead on geek · agents on geek, jake-mini · up to 3 · until the board closes");
    await page.screenshot({ path: info.outputPath("board-grant.png") });
    const revoked: string[] = [];
    await page.route(new RegExp(`/api/boards/${B}/grant$`), async (r) => {
      revoked.push(r.request().method());
      await r.fulfill({ json: board(pane, lead) });
    });
    await line.locator("[data-board-grant-revoke]").click();
    await expect.poll(() => revoked).toEqual(["DELETE"]);
    // Led, with no grant now: Lead this board gives one again (Arugula #1829).
    await expect(page.locator("[data-board-head] [data-board-grant-line]")).toHaveCount(0);
    await expect(page.locator("[data-board-head] [data-board-run]")).toHaveText("Lead this board");
  });

  test("a teammate's grant has no Revoke; a board with no grant offers Lead this board, whose card goes in Needs you", async ({ page }, info) => {
    await openBoard(page, (pane) => ({ machine: "m_team", machine_name: "jos-box", session: "Jo's lead", pane, at: 1 }), { ...GRANT, person: "acct_jo", person_name: "Jo", mine: false, lapses_at: Date.UTC(2026, 11, 3, 12) });
    const line = page.locator("[data-board-head] [data-board-grant]");
    await expect(line.locator("[data-board-grant-line]")).toContainText("Grant (Jo's): lead on geek");
    await expect(line.locator("[data-board-grant-line]")).toContainText("· up to 3 · until Dec 3");
    await expect(line.locator("[data-board-grant-revoke]")).toHaveCount(0);

    await openBoard(page);
    const run = page.locator("[data-board-head] [data-board-run]");
    await expect(run).toHaveText("Lead this board");
    await page.screenshot({ path: info.outputPath("board-run.png") });
    const asked: string[] = [];
    await page.route(new RegExp(`/api/boards/${B}/run$`), async (r) => {
      asked.push(r.request().method());
      await r.fulfill({ json: { ask: "prp_run", room: "dm_cos", seq: 4, again: false } });
    });
    await run.click();
    await expect.poll(() => asked).toEqual(["POST"]);
    await expect(page.locator("[data-platform-toast]")).toContainText("approve its card in Needs you");
  });
});
