// A board's own page (Lift 5a, Arugula #1481): the desk. On the left its
// tabs (the board's own, then what's opened beside it: Lift 5b,
// place-layout.spec.ts),
// the red alert strip (a mark and an edge, no fill), the open PRs one row
// each, the board's Needs you as rows, a teammate's asks folded, and the
// title block (meta, lead, machine, progress); on the right the work
// sections' agent column with its lead (Arugula #2465). The sidebar is gone: Filter and Add row are in the title
// block, the rest in its ⋯. On the app's frame fixture (app-frame-page.tsx),
// with the cloud's answers made up here.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";
import { identityOf } from "../src/shared/kit/identity";

const P = "prj_aaaa0002";
const B = "brd_0d01";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const HOUR = 3_600_000;
const ask = (id: string, mine: boolean, question: string, options: string[]) => ({ id, who: mine ? "acct_a" : "acct_b", who_name: mine ? "you" : "Jo", question, options, asked_by: "claude@geek", raised: false, mine, can_answer: mine, created_at: Date.now() - 7 * 60_000 });
const row = (id: string, lane: string, number: number, title: string, more: Record<string, unknown> = {}) => ({ id, rev: 1, pointer: { kind: "issue", id: `iss_${number}` }, note: "", status: "none", lane, attachments: [], live: { state: "open", kind: "native", number, title }, created_at: 1, updated_at: 1, ...more });
const pr = { id: "att_pr", role: "work", pointer: { kind: "forge_item", id: "fi_2868" }, live: { state: "checks_running", kind: "pr", repo: null, number: 2868, title: "Sidebar caret sits beside the crumb", queued: true, queued_since: Date.now() - 2 * 60_000 } };

const ROWS = {
  next: [row("row_1622", "next", 1622, "Chat: polls, as cards")],
  doing: [row("row_1448", "doing", 1448, "Row hover shows actions", { ask: ask("ask_1", true, "Truncate the middle, or hide the project?", ["Truncate middle", "Hide project"]), attachments: [{ id: "att_w", role: "work", pointer: { kind: "block", machine: "m_geek", pane: "%3" }, block: { state: "working", title: "claude@geek" } }] })],
  review: [row("row_1443", "review", 1443, "Sidebar caret beside the crumb", { attachments: [pr] }), row("row_1416", "review", 1416, "Run this board card", { ask: ask("ask_2", false, "What should the card say?", []) })],
  done: [1444, 1445, 1446, 1447].map((n) => row(`row_${n}`, "done", n, `Done ${n}`, { live: { state: "merged", kind: "pr", number: n, title: `Done ${n}` }, proof: n === 1444 ? { by: "ci" } : undefined })),
};

const VIEW = {
  board: { id: B, project: P, title: "Product improvements", goal: "Make Arugula better to use.", created_by: "acct_a", created_at: 1, updated_at: 1, done_note: "", closed_by: "", progress: { done: 4, total: 8, proven: 1, review: 2, doing: 1 }, lead: { machine: "mch_dust", machine_name: "dust", session: "claude@dust", at: 1 } },
  zones: (["next", "doing", "review", "done"] as const).map((lane) => ({ id: `lane_${lane}`, rev: 1, title: lane[0].toUpperCase() + lane.slice(1), kind: "lane", rows: ROWS[lane] })),
  groups: [],
  docs: [{ id: "bdc_1", pointer: { kind: "doc", id: "pdc_design" }, title: "Design pass", sections: 3, written: 3, added_by: "acct_a", created_at: 1 }],
};

/** The board's asks as the project's Inbox lists them (Arugula #1654): Needs you reads them there, as on every page. */
const ASKS = VIEW.zones.flatMap((z) => z.rows.flatMap((r) => {
  const a = (r as { ask?: ReturnType<typeof ask> }).ask;
  return a ? [{ id: a.id, kind: "board_ask", group: "decide", counts: a.mine, for: a.who, title: a.question, from: { account: "acct_l" }, subject: { type: "board_row", id: r.id, url: `/p/${P}/boards/${B}#row=${r.id}`, project: P, board: B }, answer: { via: "board_answer", options: a.options }, since: a.created_at }] : [];
}));

/** The cloud's answers, then the board's page. `answers` hears each answer to an ask. */
async function openDesk(page: Page, answers: unknown[] = [], path = `/p/${P}/boards/${B}`) {
  await reset(page);
  await page.addInitScript((asks) => void ((window as unknown as { __inbox?: unknown[] }).__inbox ??= asks), ASKS);
  // Only this project has boards.
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => r.fulfill({ json: { project: P, boards: r.request().url().includes(P) ? [VIEW.board] : [] } }));
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: VIEW }));
  await page.route(`**/api/boards/${B}/asks/*/answer`, (r) => (answers.push(r.request().postDataJSON()), r.fulfill({ json: VIEW })));
  await page.route(`**/api/projects/${P}/ci-alerts`, (r) => r.fulfill({ json: { project: P, on: true, url: "", people: [], assign: false, key_made_by: null, key_made_at: null, last_event_at: null, open: [{ branch: "main", issue: "iss_red", number: 77, opened_at: Date.now() - 3 * HOUR - 60_000 }] } }));
  await page.route(`**/api/projects/${P}/sessions/by-card`, (r) => r.fulfill({ json: { project: P, groups: [] } }));
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route((u) => u.pathname.startsWith("/boards") || u.pathname.startsWith("/p/"), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(path);
  if (path.startsWith("/p/")) await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
}

test("the board on the left, its Needs you over its panes, and its lead in the agent column on the right; no sidebar", async ({ page }, info) => {
  await openDesk(page);
  const main = (await page.locator(".board-desk-main").boundingBox())!;
  const side = (await page.locator(".board-desk-side").boundingBox())!;
  expect(side.x).toBeGreaterThan(main.x + main.width - 1);
  // The project's boards beside it, on the left (Arugula #2467), so the board is wider than its side, not two thirds.
  const list = (await page.locator('[data-work-list="open"]').boundingBox())!;
  expect(list.x + list.width).toBeLessThanOrEqual(main.x);
  expect(main.width).toBeGreaterThan(side.width * 1.4);
  await expect(page.locator("[data-board-aside]")).toHaveCount(0);
  // The crumb climbs: Boards, then the board.
  await expect(page.locator('[data-path="board"]')).toHaveText("Product improvements");
  // Its asks are in Needs you, not on its tiles.
  await expect(page.locator(`[data-board="${B}"] .board-ask`)).toHaveCount(0);
  // The title block: the meta line and the progress line; the lead is the panel's alone (#1571).
  await expect(page.locator("[data-board-heading]")).toHaveText("Product improvements");
  // Its identity chip before the title (#1685): 14px, in the joy color its id picks, as the ledger and the list wear it (identity.spec.ts).
  const chip = page.locator("[data-board-heading] [data-id-chip]");
  expect((await chip.boundingBox())!.width).toBe(14);
  const [own, joy] = await chip.evaluate((e, n) => [getComputedStyle(e).getPropertyValue("--id"), getComputedStyle(document.documentElement).getPropertyValue(`--joy-${n}`)].map((v) => v.trim()), identityOf(B));
  expect(own).toBe(joy);
  await expect(page.locator("[data-board-meta]")).toContainText("4/8");
  await expect(page.locator("[data-board-meta]")).toContainText("1 asks you");
  await expect(page.locator("[data-board-meta]")).toContainText("#2868 queued");
  await expect(page.locator("[data-board-head]")).not.toContainText("dust");
  await expect(page.locator("[data-board-progress-words]")).toHaveText("50% · 4 of 8 done · 1 proven · 2 in review");
  // The tabs' + sits beside the last tab, as the Overview's does, not on a line of its own (#1734).
  const bar = (await page.locator("[data-board-tabs]").boundingBox())!;
  expect(bar.height).toBeLessThanOrEqual(40);
  const [tab, add] = [(await page.locator("[data-board-tabs] [role=tab]").last().boundingBox())!, (await page.locator("[data-board-tabs] [data-place-add]").boundingBox())!];
  expect(add.x).toBeGreaterThanOrEqual(tab.x + tab.width);
  expect(Math.abs(add.y + add.height / 2 - (tab.y + tab.height / 2))).toBeLessThanOrEqual(1);
  await page.screenshot({ path: info.outputPath("board-desk-1440.png") });
});

test("the board fills its tab body to the right panel, as a Doc tab does, at 1440, 2000 and 2560 wide (#1558)", async ({ page }, info) => {
  await openDesk(page);
  for (const width of [1440, 2000, 2560]) {
    await page.setViewportSize({ width, height: 900 });
    const main = (await page.locator(".board-desk-main").boundingBox())!;
    // The board is its tab's pane (#1565): that pane's body is its scroller.
    const board = (await page.locator(`.board-desk-main [data-board-default="lanes"] > .k-pane-body:has(> [data-board="${B}"])`).boundingBox())!;
    // Its scroller meets the card's edge (inside its 1px border), so no dead column and its scrollbar by the panel.
    expect(Math.abs(board.x + board.width - (main.x + main.width - 1))).toBeLessThan(1.5);
    await page.screenshot({ path: info.outputPath(`board-desk-fill-${width}.png`) });
  }
});

test("the agent column is the work sections' one (Arugula #2465): 420 from a 1440 window, 360 below it; no drag, no fold, no width keys", async ({ page }, info) => {
  await openDesk(page);
  const side = page.locator(".board-desk-side");
  const col = side.locator("[data-agent-column]");
  const width = async () => Math.round((await col.boundingBox())!.width);
  await expect(col).toHaveAttribute("data-agent-charge", `thread:${B}`);
  expect(await width()).toBe(420);
  await expect(side.locator("[data-panel-edge], [data-panel-collapse], [data-panel-open]")).toHaveCount(0);
  // [, ] and \ are nobody's now: the column stays as it is.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  for (const k of ["[", "]", "\\"]) await page.keyboard.press(k);
  expect(await width()).toBe(420);
  await expect(side.locator("[data-kit=panel]")).toBeVisible();
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect.poll(width).toBe(360);
  await page.setViewportSize({ width: 1439, height: 900 });
  await expect.poll(width).toBe(360);
  await page.screenshot({ path: info.outputPath("board-column-1439.png") });
});

test("the right third is the agent panel (#1520): ✦ Chief of staff's strip on top (Arugula #2466), and the board's one tab, Chat its channel and Agent its lead, with what else it leads (Arugula #2387)", async ({ page }, info) => {
  await openDesk(page);
  // The same lead (claude@dust on mch_dust) leads another board of the project.
  const other = { ...VIEW.board, id: "brd_0d02", title: "One Inbox" };
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => r.fulfill({ json: { project: P, boards: r.request().url().includes(P) ? [VIEW.board, other] : [] } }));
  await page.reload();
  const side = page.locator(".board-desk-side");
  const tabs = side.locator("[data-kit=panel] [role=tab]");
  const strip = side.locator("[data-agent-column] > [data-chief-strip]");
  // The chief of staff is the strip over the panel, named, whatever's in front; no tab of its own.
  await expect(strip).toHaveAttribute("data-chief-strip", "shut");
  await expect(strip).toContainText("Chief of staff");
  await expect(tabs).toHaveCount(1);
  // The board's tab, in front: its channel, its thread.
  await expect(tabs.first()).toHaveText("# Product improvements");
  await expect(tabs.first()).toHaveAttribute("aria-selected", "true");
  // Needs you is the board's, in the thing, not over the column (Arugula #2465).
  await expect(side.locator("[data-needs-list]")).toHaveCount(0);
  await expect(page.locator(".board-desk-main [data-needs-list]")).toBeVisible();
  await expect(side.locator('[data-panel-view="chat"]')).toHaveAttribute("aria-pressed", "true");
  // No switch in the tab row; Agent is its lead, with what else it leads, and the tab stays.
  await expect(side.locator("[data-panel-toggle]")).toHaveCount(0);
  await side.locator('[data-panel-view="agent"]').click();
  await expect(tabs.first()).toHaveText("# Product improvements");
  await expect(side.locator("[data-panel-note]")).toHaveText("Also leads: One Inbox");
  await page.screenshot({ path: info.outputPath("board-panel-lead.png") });
  // The ⋯ on Chat has the lead, privately: Agent.
  await side.locator('[data-panel-view="chat"]').click();
  await side.locator("[data-panel-head-more]").click();
  await page.getByRole("menuitem", { name: /^Message the lead privately/ }).click();
  await expect(side.locator('[data-panel-view="agent"]')).toHaveAttribute("aria-pressed", "true");
  // The chief of staff in front, opened in place from its strip; the board's tab stays, with no ×, and keeps its Agent.
  await strip.locator("[data-chief-strip-toggle]").click();
  await expect(strip).toHaveAttribute("data-chief-strip", "open");
  await expect(strip.locator("[data-chief-back]")).toHaveText("Back to # Product improvements");
  await expect(side.locator("[data-kit=panel]")).toHaveAttribute("data-panel", "chief");
  await expect(tabs.first()).toHaveAttribute("aria-selected", "false");
  await expect(side.locator("[data-tab-x]")).toHaveCount(0);
  await tabs.first().click();
  await expect(strip).toHaveAttribute("data-chief-strip", "shut");
  await expect(side.locator('[data-panel-view="agent"]')).toHaveAttribute("aria-pressed", "true");
});

test("the red alert strip says how long main has been red, with a mark and an edge and no fill", async ({ page }) => {
  await openDesk(page);
  const strip = page.locator('[data-board-alert="main"]');
  await expect(strip).toContainText("main has been red for 3 hours");
  await expect(strip.locator('[data-state="failing"]')).toBeVisible();
  await expect(strip).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await expect(strip.locator("[data-board-alert-issue]")).toHaveText("Open #77");
});

test("Needs you: your ask is a row with its options, on this board first; a teammate's folded under one row", async ({ page }) => {
  const answers: unknown[] = [];
  await openDesk(page, answers);
  const needs = page.locator("[data-needs-list]");
  await expect(needs.locator("[data-needs-count]")).toHaveText("1");
  await expect(needs.locator("[data-needs-here]")).toHaveText("On this board");
  const mine = needs.locator('[data-need-item="ask_1"]');
  await expect(mine).toContainText("Truncate the middle, or hide the project?");
  await expect(mine).toContainText("asks you");
  await mine.locator("button[aria-expanded]").first().click();
  await mine.getByRole("button", { name: /Truncate middle/ }).click();
  await expect.poll(() => answers).toEqual([{ option: "Truncate middle", text: null }]);
  // Jo's is folded: one row says so, and opens to hers.
  const others = needs.locator('[data-needs-for="acct_b"]');
  await expect(others).toContainText("1 ask for Jo");
  await expect(needs.locator('[data-need-item="ask_2"]')).toHaveCount(0);
  await others.locator(".k-row-line").first().click();
  await expect(needs.locator('[data-need-item="ask_2"]')).toContainText("asks Jo");
});

// The agents' items on the board's issues, from the project's Inbox (Arugula #1469): a to-do for you, an agent's ask for Jo.
const ITEMS = [
  { id: "prp_t1", kind: "todo", group: "decide", counts: true, title: "Rotate the CI deploy key", lines: ["Why: the deploy key expired"], from: { agent: "claude@geek", machine: "m_geek" }, subject: { type: "proposal", id: "prp_t1", url: "/inbox", project: P, issue: "iss_1622" }, answer: { via: "todo", options: ["Done", "Can't"] }, since: Date.now() - 3 * 60_000 },
  // Jo's to-do, as the cloud gives a teammate's card: what's asked is Jo's alone (no lines, no answer, no address).
  { id: "prp_j2", kind: "todo", group: "decide", counts: false, for: "acct_b", title: "A to-do", from: { agent: "claude@jo" }, subject: { type: "proposal", id: "prp_j2", url: "", project: P, issue: "iss_1443" }, since: Date.now() - 30_000 },
  { id: "ses_j:1", kind: "agent_ask", group: "decide", counts: false, for: "acct_b", title: "Which crumb width?", from: { agent: "ses_j" }, subject: { type: "session", id: "ses_j", url: `/p/${P}/chat/room_j?msg=1`, project: P, issue: "iss_1443" }, answer: { via: "session_action", options: [] }, since: Date.now() - 60_000 },
];

test("Needs you takes the agents' items on its issues: yours answered there, a teammate's neutral, folded and named; tiles say who is asked", async ({ page }, info) => {
  await page.addInitScript((items) => ((window as unknown as { __inbox: unknown }).__inbox = items), [...ASKS, ...ITEMS]);
  await openDesk(page);
  const needs = page.locator("[data-needs-list]");
  // Yours: your ask and your to-do, counted.
  await expect(needs.locator("[data-needs-count]")).toHaveText("2");
  const todo = needs.locator('[data-need-item="prp_t1"]');
  await expect(todo).toContainText("Rotate the CI deploy key");
  // Its issue, as its tile says it.
  await expect(todo).toContainText("#1622");
  await expect(needs.locator("[data-needs-todo]")).toContainText("To do");
  // A teammate's: one neutral fold, naming them, and no row of theirs until it opens.
  const jo = needs.locator('[data-needs-for="acct_b"]');
  await expect(jo).toContainText("3 asks for Jo");
  await expect(jo.locator(".k-row-line").first().locator(".k-mark")).toHaveCount(0);
  await expect(needs.locator('[data-need-item="ses_j:1"]')).toHaveCount(0);
  await jo.locator(".k-row-line").first().click();
  const theirs = needs.locator('[data-need-item="ses_j:1"]');
  await expect(theirs).toContainText("asks Jo");
  await expect(theirs).toHaveAttribute("data-need-for", "Jo");
  await expect(theirs).toHaveClass(/is-plain/);
  await expect(theirs.getByRole("button", { name: "Send" })).toHaveCount(0);
  // Jo's to-do: neutral, naming Jo, nothing of what's asked, and nothing to press.
  const card = needs.locator('[data-need-item="prp_j2"]');
  await card.locator(".k-row-line").first().click();
  await expect(card).toContainText("Jo");
  await expect(card).toHaveClass(/is-plain/);
  await expect(card.locator(".k-row-body p, .k-row-body pre")).toHaveCount(0);
  await expect(card.locator("[data-answer]")).toHaveCount(0);
  // Its mark isn't amber: yours is.
  const colour = (l: ReturnType<Page["locator"]>) => l.locator(".k-mark").first().evaluate((e) => getComputedStyle(e).color);
  expect(await colour(theirs)).not.toBe(await colour(needs.locator('[data-need-item="ask_1"]')));
  // The tiles name who is asked.
  await expect(page.locator('[data-board-row="row_1622"] [data-board-tile-word]')).toHaveText("waits on you");
  await expect(page.locator('[data-board-row="row_1443"] [data-board-tile-word]')).toHaveText("asks Jo");
  await page.screenshot({ path: info.outputPath("board-needs-1440.png") });
  // Your to-do answers in place, with its note.
  await todo.locator(".k-row-line").first().click();
  await todo.getByLabel("Note").fill("rotated in the vault");
  await todo.getByRole("button", { name: "Done" }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __inboxPosted?: unknown[] }).__inboxPosted)).toEqual([{ id: "prp_t1", choice: "Done", note: "rotated in the vault" }]);
  await page.setViewportSize({ width: 360, height: 800 });
  await needs.screenshot({ path: info.outputPath("board-needs-360.png") });
});

test("the board's own tab first; its PRs fold one row each, and + pane offers its Docs and PRs (Lift 5b: they open as panes, place-layout.spec)", async ({ page }) => {
  await openDesk(page);
  await expect(page.locator("[data-board-tabs] [role=tab]")).toHaveText(["Product improvements1"]);
  // The PR fold: one row a PR, its queue said.
  const fold = page.locator('[data-board-pr="fi_2868"]');
  await expect(fold).toContainText("#2868 Sidebar caret sits beside the crumb");
  await expect(fold).toContainText("queued");
  // GitHub's mark for its state (#1566): queued, and no "PR" word beside it.
  await expect(fold.locator('[data-pr="queued"]')).toBeVisible();
  await expect(fold.locator(".k-row-kind")).toHaveCount(0);
  await page.locator("[data-place-add]").click();
  await expect(page.locator('[data-add-pane-sheet] [data-open-anything-row="pdc_design"]')).toContainText("Design pass");
  await expect(page.locator('[data-add-pane-sheet] [data-open-anything-kind="pr"]')).toContainText("#2868");
});

test("before the platform keeps layouts (404), a PR from the fold still opens beside the board, for this page alone", async ({ page }) => {
  await page.route(`**/api/layouts/*`, (r) => r.fulfill({ status: 404, json: { error: "not found" } }));
  await openDesk(page);
  await page.locator('[data-board-pr="fi_2868"] .k-row-line').click();
  const pr = page.locator('[data-layout-pane][data-pane-kind="pr"]');
  // The PR pane (Arugula #1629); with no mirror to read here, what it names.
  await expect(pr.locator(".k-pane-body")).toContainText("#2868");
  await expect(page.locator("[data-board-changed]")).toContainText("changed by you");
  await pr.hover();
  await pr.locator("[data-pane-close]").click();
  await expect(pr).toHaveCount(0);
});

test("Filter (/) shows the find bar; Add row (+) its sheet; the sidebar's adds are in ⋯", async ({ page }) => {
  await openDesk(page);
  await expect(page.locator("[data-board-find]")).toHaveCount(0);
  await page.keyboard.press("/");
  await expect(page.locator("[data-board-find-input] input, input[data-board-find-input]").first()).toBeFocused();
  await page.keyboard.press("Escape");
  await page.locator("body").click({ position: { x: 5, y: 5 } });
  // `+`: `n` is the next need's (the ladder, Arugula #2468).
  await page.keyboard.press("+");
  await expect(page.getByRole("dialog", { name: "Add row" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "Add row" })).toHaveCount(0);
  await page.locator("[data-board-more]").click();
  for (const hook of ["[data-board-add-existing]", "[data-board-doc-add]", "[data-board-add-group]", "[data-board-workers]", "[data-copy-link]"]) await expect(page.locator(`[role=menu] ${hook}`)).toBeVisible();
});

test("one verb per letter (#1534): `a` writes to the lead, `l` focuses the panel, `f` floors it and `/` filters", async ({ page }) => {
  await openDesk(page);
  // Here the lead's machine is out of reach, so there's no box to write in: `a` is the board's all the same.
  const panel = page.locator(".board-desk-side [data-kit=panel]").first();
  await expect(panel.getByRole("button", { name: "Full screen" })).toBeVisible();
  await page.keyboard.press("a");
  await expect(page.getByRole("dialog", { name: "Add row" })).toHaveCount(0);
  await page.keyboard.press("l");
  await expect(panel).toBeFocused();
  await page.locator("body").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("f");
  await expect(page.locator("[data-panel-floor]")).toHaveCount(1);
  await page.keyboard.press("f");
  await expect(page.locator("[data-panel-floor]")).toHaveCount(0);
  await page.keyboard.press("/");
  await expect(page.locator("[data-board-find-input] input, input[data-board-find-input]").first()).toBeFocused();
});

test("every project's old Boards addresses still land, untouched: /boards (and ?all=1) on a project's Boards, /boards/:board on its page", async ({ page }) => {
  await openDesk(page, [], `/boards/${B}?all=1`);
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/${B}`));
  await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
  await page.goto("/boards/brd_0f0f");
  await expect(page.locator('[data-all-boards-missing="brd_0f0f"]')).toContainText("That board isn't here.");
  await page.goto("/boards");
  await expect(page).toHaveURL(/\/p\/prj_[^/]+\/boards$/);
  await expect(page.locator("[data-boards-page]")).toBeVisible();
  // Every project's, as it was (Arugula #881): the same, with nothing touched (#1525).
  await page.goto("/boards?all=1");
  await expect(page).toHaveURL(/\/p\/prj_[^/]+\/boards$/);
  await expect(page.locator("[data-boards-page]")).toBeVisible();
  await expect(page.getByText("Loading boards")).toHaveCount(0);
});

test("lanes read Next · Doing · Review · Done; a tile says its state and who it waits on, with no fill; Done folds to N more", async ({ page }, info) => {
  await openDesk(page);
  const lanes = page.locator(`[data-board="${B}"] [data-board-zone]`);
  const x = async (id: string) => (await page.locator(`[data-board-zone="${id}"]`).boundingBox())!.x;
  const xs = await Promise.all(["lane_next", "lane_doing", "lane_review", "lane_done"].map(x));
  expect([...xs].sort((a, b) => a - b)).toEqual(xs);
  await expect(lanes).toHaveCount(4);
  // Yours: its state word, an amber edge, no fill.
  const mine = page.locator('[data-board-row="row_1448"]');
  await expect(mine.locator("[data-board-tile-word]")).toHaveText("asks you");
  await expect(mine).toHaveAttribute("data-needs-you", "");
  await expect(mine).toHaveCSS("border-left-width", "2px");
  // A teammate's, who it waits on; the PR's, where its PR is.
  await expect(page.locator('[data-board-row="row_1416"] [data-board-tile-word]')).toHaveText("asks Jo");
  await expect(page.locator('[data-board-row="row_1443"] [data-board-tile-meta]')).toContainText("PR #2868 · queued");
  await expect(page.locator('[data-board-row="row_1622"] [data-board-tile-meta]')).toHaveText("no agent yet");
  // No tile is tinted by its lane, and none says "no proof".
  const fills = await page.locator("[data-board-row]").evaluateAll((els) => [...new Set(els.map((e) => getComputedStyle(e).backgroundColor))]);
  expect(fills).toHaveLength(1);
  await expect(page.locator(`[data-board="${B}"]`)).not.toContainText("no proof");
  // Done shows two, then 2 more.
  const done = page.locator('[data-board-zone="lane_done"]');
  await expect(done.locator("[data-board-row]")).toHaveCount(2);
  await expect(done.locator("[data-board-row]").first().locator("[data-board-tile-meta]")).toHaveText("merged · proven");
  await page.screenshot({ path: info.outputPath("board-lanes-1440.png") });
  await done.locator("[data-board-lane-more]").click();
  await expect(done.locator("[data-board-row]")).toHaveCount(4);
});

test("j and k move between tiles, peeking each card's worker in the panel; Enter opens the card's page (#1520)", async ({ page }) => {
  await openDesk(page);
  const tabs = page.locator(".board-desk-side [data-kit=panel] [role=tab]");
  const tiles = page.locator("[data-board-row]");
  // The board's tab alone: the chief of staff is the strip over it (Arugula #2466).
  await expect(tabs).toHaveCount(1);
  await page.keyboard.press("j");
  await expect(tiles.first()).toBeFocused();
  // #1448's worker, a visitor in italics, in front.
  await expect(tiles.first()).toHaveAttribute("data-board-row", "row_1448");
  await expect(tabs).toHaveCount(2);
  await expect(tabs.nth(1)).toHaveText("#1448");
  await expect(tabs.nth(1)).toHaveClass(/is-peek/);
  await expect(tabs.nth(1)).toHaveAttribute("aria-selected", "true");
  // The next has no worker: the board's tab is in front again.
  await page.keyboard.press("j");
  await expect(tiles.nth(1)).toBeFocused();
  await expect(tabs).toHaveCount(1);
  await expect(tabs.first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("k");
  await expect(tabs).toHaveCount(2);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/issues\/iss_1448$/);
});

test("Add row is a sheet: a title, a description and Start an agent on it; it opens the issue, puts it on the board and asks for its agent", async ({ page }, info) => {
  await openDesk(page);
  const made = { id: `iss_${"9".padStart(32, "0")}`, project: P, number: 1700, title: "Tabs keep their order", body: "", state: "open", close_reason: null, author: "acct_a", agent: null, labels: [], assignees: [], github: null, created_at: 1, updated_at: 1, closed_at: null };
  const calls: string[] = [];
  await page.route(`**/api/projects/${P}/issues`, (r) => (calls.push(`issue ${r.request().postDataJSON().title}`), r.fulfill({ json: made })));
  await page.route(`**/api/boards/${B}/entries`, (r) => (calls.push(`row ${r.request().postDataJSON().pointer.id}`), r.fulfill({ json: VIEW })));
  await page.route(`**/api/issues/${made.id}/agent`, (r) => (calls.push("agent"), r.fulfill({ json: { started: true } })));
  await page.locator("[data-board-add-row]").click();
  const sheet = page.getByRole("dialog", { name: "Add row" });
  await sheet.locator("[data-add-row-title]").fill("Tabs keep their order");
  await sheet.locator("[data-add-row-body]").fill("Across a reload.");
  await sheet.getByRole("switch", { name: "Start an agent on it" }).click();
  await page.screenshot({ path: info.outputPath("add-row.png") });
  await sheet.locator("[data-add-row-add]").click();
  await expect.poll(() => calls).toEqual(["issue Tabs keep their order", `row ${made.id}`, "agent"]);
  await expect(sheet).toHaveCount(0);
});

// The board as board_read orders it: Doing and Review are step 1; #1622 waits on #1443, so it is step 2 and the chain's end. #1416's PR is stacked on #1443's (its `after` mark), so that's an arrow too; #1448 links to nothing.
const at = (r: (typeof ROWS.next)[number], step: number, more: Record<string, unknown> = {}) => ({ ...r, step, place: step, ...more });
const rel = (kind: string, direction: string, n: number) => ({ id: `rel_${kind}_${direction}_${n}`, kind, direction, source: "agent", item: `iss_${n}`, removable: true });
const STEPPED = {
  ...VIEW,
  zones: VIEW.zones.map((z) => ({
    ...z,
    rows: z.rows.map((r) =>
      r.id === "row_1622"
        ? at(r, 2, { marks: [{ kind: "blocked_by", number: 1443, title: "Sidebar caret beside the crumb" }], relations: [rel("blocks", "in", 1443)] })
        : r.id === "row_1443"
          ? at(r, 1, { relations: [rel("blocks", "out", 1622)] })
          : r.id === "row_1416"
            ? at(r, 1, { marks: [{ kind: "after", number: 2868 }] })
            : r.lane === "done"
              ? r
              : at(r, 1),
    ),
  })),
  sequence: ["row_1443", "row_1448", "row_1416", "row_1622"],
  chain: ["row_1443", "row_1622"],
};
async function openStepped(page: Page) {
  await openDesk(page);
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: STEPPED }));
  await page.reload();
}

test("Lanes | Steps (#1614): Steps is the chart: bars by step, arrows for blocks and a stacked PR, the longest chain ringed, the rest in a strip; the pick stays across a reload", async ({ page }, info) => {
  await openStepped(page);
  const pick = page.getByRole("radiogroup", { name: "View" });
  await expect(pick.getByRole("radio", { name: "Lanes" })).toHaveAttribute("aria-checked", "true");
  await expect(page.locator("[data-board-steps-chart]")).toHaveCount(0);
  await pick.getByRole("radio", { name: "Steps" }).click();
  const chart = page.locator("[data-board-steps-chart]");
  await expect(chart).toBeVisible();
  await expect(page.locator("[data-board-steps]")).toHaveCount(0);
  // Linked rows are lines, in their step's column; #1448 links to nothing, so it's in the strip.
  const line = (n: number) => chart.locator(`.steps-line[data-board-steps-row="row_${n}"]`);
  await expect(chart.locator(".steps-line[data-step]")).toHaveCount(3);
  await expect(line(1443)).toHaveAttribute("data-step", "1");
  await expect(line(1622)).toHaveAttribute("data-step", "2");
  await expect(chart.locator('[data-board-steps-loose] [data-board-steps-row="row_1448"]')).toBeVisible();
  // The arrows: #1443 blocks #1622, on the chain; #1416's PR is stacked on #1443's.
  const arrow = (from: number, to: number) => chart.locator(`path[data-steps-from="row_${from}"][data-steps-to="row_${to}"]`);
  await expect(chart.locator("path[data-steps-link]")).toHaveCount(2);
  await expect(arrow(1443, 1622)).toHaveAttribute("data-steps-link-chain", "");
  await expect(arrow(1443, 1416)).toHaveAttribute("data-steps-link", "after");
  await expect(arrow(1443, 1416)).not.toHaveAttribute("data-steps-link-chain", "");
  await expect(chart.locator("[data-board-steps-links]")).toHaveAttribute("aria-hidden", "true");
  // The chain: its bars are ringed, and it's in words above the chart and on each of its lines.
  await expect(chart.locator(".steps-line[data-steps-chain]")).toHaveCount(2);
  await expect(chart.locator("[data-board-chain]")).toHaveText("Longest chain: #1443 → #1622");
  // The arrows' words: what each line waits on.
  // Said to a screen reader and as the line's tooltip, not on the line: the arrow shows it (#1734).
  await expect(line(1622).locator("[data-board-steps-waits]")).toHaveText("blocked by #1443");
  await expect(line(1622).locator("[data-board-steps-waits]")).toHaveClass("steps-sr");
  await expect(line(1622)).toHaveAttribute("title", "blocked by #1443");
  await expect(line(1416).locator("[data-board-steps-waits]")).toHaveText("after #1443");
  await expect(line(1416)).toHaveAttribute("title", "after #1443");
  await expect(line(1443)).not.toHaveAttribute("title");
  await expect(line(1622)).toHaveAccessibleName("#1622 Chat: polls, as cards blocked by #1443 on the longest chain, step 2");
  // Hovering a line draws only its links and fades the rest.
  await line(1416).hover();
  await expect(chart.locator("path[data-steps-link]")).toHaveCount(1);
  await expect(chart).toHaveAttribute("data-steps-held", "");
  await page.mouse.move(5, 5);
  await expect(chart.locator("path[data-steps-link]")).toHaveCount(2);
  // All arrows off: only the chain's.
  await chart.locator("[data-board-steps-arrows]").getByRole("switch", { name: "All arrows" }).click();
  await expect(chart.locator("path[data-steps-link]")).toHaveCount(1);
  await chart.locator("[data-board-steps-arrows]").getByRole("switch", { name: "All arrows" }).click();
  await page.screenshot({ path: info.outputPath("board-steps-dark.png") });
  // axe on the chart, WCAG A and AA with target-size, in both themes: the lines are named buttons, the arrows a hidden picture.
  const axe = async () => (await new AxeBuilder({ page }).include("[data-board-steps-chart]").options({ rules: { "target-size": { enabled: true } } }).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]).analyze()).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`);
  expect(await axe()).toEqual([]);
  // Kept for this board across a reload (in the light theme); Lanes brings the lanes back.
  await page.evaluate(() => localStorage.setItem("arugula-appearance", JSON.stringify({ theme: "light", preset: "arugula", light: null, warmth: 0, depth: 0 })));
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-scheme", "light");
  await expect(page.locator("[data-board-steps-chart] .steps-line[data-step]")).toHaveCount(3);
  await expect(page.locator("[data-board-steps-chart] path[data-steps-link]")).toHaveCount(2);
  await page.screenshot({ path: info.outputPath("board-steps-light.png") });
  expect(await axe()).toEqual([]);
  await page.getByRole("radiogroup", { name: "View" }).getByRole("radio", { name: "Lanes" }).click();
  await expect(page.locator("[data-board-steps-chart]")).toHaveCount(0);
  await expect(page.locator('[data-board-zone="lane_next"]')).toBeVisible();
  await page.reload();
  await expect(page.locator('[data-board-zone="lane_next"]')).toBeVisible();
  await expect(page.locator("[data-board-steps-chart]")).toHaveCount(0);
});

// #1717: done #1444 blocked #1622 (so it's a line); #1416 has no PR under it here, so it and #1448 are the loose ones.
const STEPPED_DONE = {
  ...STEPPED,
  zones: STEPPED.zones.map((z) => ({
    ...z,
    rows: z.rows.map((r) =>
      r.id === "row_1444"
        ? at(r, 1, { relations: [rel("blocks", "out", 1622)] })
        : r.id === "row_1622"
          ? at(r, 2, { relations: [rel("blocks", "in", 1443), rel("blocks", "in", 1444)] })
          : r.id === "row_1416"
            ? { ...r, marks: [] }
            : r,
    ),
  })),
};

test("Steps (#1717): a done line has a green check and a struck title (not while hovered); loose rows sit one a line; the toggles are centred in their bar", async ({ page }, info) => {
  await openDesk(page);
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: STEPPED_DONE }));
  await page.reload();
  await page.getByRole("radiogroup", { name: "View" }).getByRole("radio", { name: "Steps" }).click();
  const chart = page.locator("[data-board-steps-chart]");
  const done = chart.locator('.steps-line[data-board-steps-row="row_1444"]');
  await expect(done).toHaveAttribute("data-steps-done", "");
  await expect(done.locator('[data-state="done"] .k-mark')).toHaveText("✓");
  const ink = (v: string) => page.evaluate((v) => { const s = document.createElement("span"); s.style.color = `var(${v})`; document.body.append(s); const c = getComputedStyle(s).color; s.remove(); return c; }, v);
  await expect(done.locator(".k-mark")).toHaveCSS("color", await ink("--done"));
  await expect(done.locator(".k-row-title")).toHaveCSS("text-decoration-line", "line-through");
  await expect(chart.locator('.steps-line[data-board-steps-row="row_1443"] .k-row-title')).toHaveCSS("text-decoration-line", "none");
  await page.screenshot({ path: info.outputPath("board-steps-done.png") });
  await done.hover();
  await expect(done.locator(".k-row-title")).toHaveCSS("text-decoration-line", "none");
  await page.mouse.move(5, 5);
  // The loose rows: each its own line, one under the other.
  const loose = chart.locator("[data-board-steps-loose] [data-board-steps-row]");
  await expect(loose).toHaveCount(2);
  const [a, b] = [(await loose.nth(0).boundingBox())!, (await loose.nth(1).boundingBox())!];
  expect(b.x).toBe(a.x);
  expect(b.y).toBeGreaterThanOrEqual(a.y + a.height);
  // One grid for every line (#1734): ✓ (#1444), ◑ (#1443), ○ (#1622) and the loose ◑ (#1416) and ◐ (#1448) share the glyph's middle, #N's x and the title's x.
  const cols = async (n: number) => {
    const at = chart.locator(`[data-board-steps-row="row_${n}"]`);
    const [dot, id, title] = await Promise.all([".steps-dot > *", ".m-id", ".k-row-title"].map(async (s) => (await at.locator(s).boundingBox())!));
    return [dot.x + dot.width / 2, id.x, title.x];
  };
  const grid = await cols(1444);
  for (const n of [1443, 1622, 1416, 1448]) (await cols(n)).forEach((x, i) => expect(Math.abs(x - grid[i]), `row_${n} column ${i}`).toBeLessThanOrEqual(0.5));
  // Each toggle's middle is its bar's middle.
  const bar = (await chart.locator(".steps-tools").boundingBox())!;
  for (const name of ["Done", "All arrows"]) {
    const t = (await chart.getByRole("switch", { name }).boundingBox())!;
    expect(Math.abs(t.y + t.height / 2 - (bar.y + bar.height / 2))).toBeLessThanOrEqual(0.5);
  }
});

test("on a phone Lanes | Steps is a tab (#1579)", async ({ page }, info) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openStepped(page);
  await expect(page.getByRole("radiogroup", { name: "View" })).toHaveCount(0);
  await page.getByRole("tablist", { name: "View" }).getByRole("tab", { name: "Steps" }).click();
  await expect(page.locator("[data-board-steps] [data-board-row]")).toHaveCount(4);
  await page.screenshot({ path: info.outputPath("board-steps-phone.png"), fullPage: true });
});

test("an ask's link in the board's channel unfurls into the ask (#1581): answered there, the row and Needs you go with it", async ({ page }, info) => {
  const answers: unknown[] = [];
  await openDesk(page, answers);
  // Answered, the board's view keeps it as the row's history, as control does.
  const answered = { ...VIEW, zones: VIEW.zones.map((z) => ({ ...z, rows: z.rows.map((r) => (r.id === "row_1448" ? { ...r, ask: undefined, asked: [{ id: "ask_1", question: "Truncate the middle, or hide the project?", answer: "Truncate middle", asked_by: "claude@geek", answered_by: "sam", answered_at: Date.now() }] } : r)) })) };
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: answers.length ? answered : VIEW }));
  await expect(page.locator('[data-needs-list] [data-need-item="ask_1"]')).toBeVisible();
  // The board's thread: the lead posted the ask's link, and control unfurls it as the row's ask.
  await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
  await page.evaluate(
    ({ P, B, view }) => {
      const id = "ob_board";
      const seq = 7;
      const link = `${location.origin}/p/${P}/boards/${B}/asks/ask_1`;
      const room = { id, kind: "object", team: "t", name: "Product improvements", machine: null, machine_name: null, target: B, project: P, with: null, others: [], private: false, last: seq, read: seq, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true };
      const ask = view.zones.flatMap((z) => z.rows).find((r) => r.id === "row_1448")!.ask!;
      const w = window as unknown as { __answered?: boolean };
      const card = () => ({
        kind: "ask",
        url: link,
        board: B,
        board_title: "Product improvements",
        issue: 1448,
        ask: { ...ask, can_answer: !w.__answered },
        answered: w.__answered ? { id: "ask_1", question: ask.question, answer: "Truncate middle", asked_by: "claude@geek", answered_by: "sam", answered_at: Date.now() } : null,
      });
      const msg = { seq, at: Date.now() - 60_000, author: "", name: "claude@dust", text: `Sam, this one's yours: ${link}`, quote: null, pane: null, edited: null, deleted: null, imported: null, agent: { machine: "m_dust", machine_name: "dust" }, reactions: [], files: [], pinned: false, also: false, mentions: [] };
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === "/api/chat/targets") return json(room);
        if (url.pathname === `/api/chat/rooms/${id}/messages`) return json({ room, messages: [msg], more: false });
        if (url.pathname === `/api/chat/rooms/${id}/previews`) return json({ previews: { [seq]: [card()] }, web: true });
        if (url.pathname === `/api/boards/${B}/asks/ask_1/answer` && init?.method === "POST") {
          const r = await before(input, init);
          // As control does: the board changed.
          w.__answered = true;
          (c as unknown as { heard(ev: unknown): void }).heard({ type: "object", target: B });
          return r;
        }
        return before(input, init);
      };
      const c = (window as unknown as { __chat: { on: boolean | null; rooms: unknown[]; emit(): void } }).__chat;
      c.on = true;
      c.rooms = [...c.rooms, room];
      c.emit();
    },
    { P, B, view: VIEW },
  );
  const side = page.locator(".board-desk-side");
  // The board's channel is in front (#1617).
  const card = side.locator('[data-link-card-ask="ask_1"][data-ask-state="open"]');
  await expect(card).toContainText("Truncate the middle, or hide the project?");
  await expect(card).toContainText("#1448");
  // As wide as a card, its question shown, not clipped to its mark (#1593).
  await expect(card.locator("[data-row-title]")).toBeVisible();
  expect((await card.boundingBox())!.width).toBeGreaterThan(200);
  await expect(card.locator("[data-answer].is-primary")).toHaveCount(0);
  // It leads with its board and row; in the board's own channel, no Open (Arugula #2192).
  await expect(card.locator(".k-row-meta").first()).toContainText("#1448");
  await expect(card.locator("[data-link-card-open]")).toHaveCount(0);
  await page.screenshot({ path: info.outputPath("board-ask-unfurled.png") });
  await card.getByRole("button", { name: /Truncate middle/ }).click();
  expect(answers).toEqual([{ option: "Truncate middle", text: null }]);
  // The card is its receipt; the row's ask and its Needs you row are gone.
  const receipt = side.locator('[data-link-card-ask="ask_1"][data-ask-state="answered"]');
  await expect(receipt).toContainText("Truncate middle by sam");
  // Answered: its question, the answer and who gave it, each in sight.
  await expect(receipt.locator("[data-row-title]")).toHaveText("Truncate the middle, or hide the project?");
  await expect(receipt.locator("[data-row-title]")).toBeVisible();
  await expect(receipt.locator(".k-row-meta").first()).toBeVisible();
  expect((await receipt.boundingBox())!.width).toBeGreaterThan(200);
  await side.locator('[data-panel-view="agent"]').click();
  await expect(page.locator('[data-needs-list] [data-need-item="ask_1"]')).toHaveCount(0);
  await expect(page.locator("[data-board-meta]")).not.toContainText("asks you");
});

test("an ask's link opens its board at the ask: open in Needs you, as its row's #row= does (#1581, #1580)", async ({ page }) => {
  await openDesk(page, [], `/p/${P}/boards/${B}/asks/ask_1`);
  const ask = page.locator('[data-needs-list] [data-need-item="ask_1"]');
  await expect(ask.getByRole("button", { name: /Truncate middle/ })).toBeVisible();
  await expect(page.locator("[data-board-drawer]")).toHaveCount(0);
});

test("a board the page has read opens from what it read at once, never a blank page, while it's read again (Arugula #2043)", async ({ page }) => {
  await openDesk(page);
  const rows = page.locator(`[data-board-desk="${B}"] [data-board-row]`);
  await expect(rows.first()).toBeVisible();
  const n = await rows.count();
  // Off to the project's Boards, then back, with the board's read held.
  let release!: () => void;
  const hold = new Promise<void>((done) => (release = done));
  let asked = 0;
  await page.route(`**/api/boards/${B}`, async (r) => {
    asked++;
    await hold;
    await r.fulfill({ json: VIEW });
  });
  await page.locator('[data-path="boards"]').click();
  await expect(page.locator(`[data-board-desk="${B}"]`)).toHaveCount(0);
  await page.goBack();
  await expect(page.locator(`[data-board-desk="${B}"] [data-board-heading]`)).toHaveText("Product improvements");
  await expect(rows).toHaveCount(n);
  // Drawn while it's being read again.
  await expect.poll(() => asked).toBeGreaterThan(0);
  release();
});
