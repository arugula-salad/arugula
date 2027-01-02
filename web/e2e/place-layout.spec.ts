// The lead arranges the board (Lift 5b, design lift §3.12; Arugula #1497):
// the board is the home tab's default pane (#1565), its header and lanes
// scrolling inside it. The lead (MCP `show` with
// a place target) and you open Docs, PRs, runs and prompts beside them or in
// tabs, from the board's place-layout record (#1496), which the stream's
// `layout` event keeps live. The lead never takes the focus, a busy person
// gets its pane quietly with a dot, a fourth agent pane closes the oldest
// untouched one, Reset puts the board back alone, and what waits on
// you goes to a tab of its own with a Needs-you row pointing at it. The
// panes are worked by their buttons and drags (#1589): no new keys until
// #1534's list. On the app's frame fixture, with the cloud made up here (./place-layout-fake.ts).
import { expect, test, type Locator, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { fakeLayouts, type FakeLayouts } from "./place-layout-fake";
import { panes, reset } from "./helpers";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const P = "prj_aaaa0002";
const B = "brd_0d01";
const PLACE = `board:${B}`;

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const row = (id: string, lane: string, number: number, title: string, group: string) => ({ id, rev: 1, group, pointer: { kind: "issue", id: `iss_${number}` }, note: "", status: "none", lane, attachments: [], live: { state: "open", kind: "native", number, title }, created_at: 1, updated_at: 1 });
const pr = { id: "att_pr", role: "work", pointer: { kind: "forge_item", id: "fi_2868" }, live: { state: "checks_running", kind: "pr", repo: "arugula-salad/arugula", number: 2868, title: "Sidebar caret sits beside the crumb" } };
const rows = {
  next: [row("row_1622", "next", 1622, "Chat: polls, as cards", "zon_ux"), row("row_89", "next", 89, "A tab created while hidden", "zon_fn")],
  doing: [row("row_1448", "doing", 1448, "Row hover shows actions", "zon_ux")],
  review: [{ ...row("row_1443", "review", 1443, "Sidebar caret beside the crumb", "zon_ux"), attachments: [pr] }],
  done: [],
};
const progress = { done: 0, total: 4, proven: 0, review: 1, doing: 1 };
const VIEW = {
  board: { id: B, project: P, title: "Product improvements", goal: "", created_by: "acct_a", created_at: 1, updated_at: 1, done_note: "", closed_by: "", progress, lead: { machine: "mch_dust", machine_name: "dust", session: "claude@dust", at: 1 } },
  zones: (["next", "doing", "review", "done"] as const).map((lane) => ({ id: `lane_${lane}`, rev: 1, title: lane, kind: "lane", rows: rows[lane] })),
  groups: [
    { id: "zon_ux", rev: 1, title: "UX", progress },
    { id: "zon_fn", rev: 1, title: "Functionality", progress },
  ],
  docs: [{ id: "bdc_1", pointer: { kind: "doc", id: "pdc_design" }, title: "Design pass", sections: 1, written: 1, added_by: "acct_a", created_at: 1 }],
};
const DOC = { kind: "doc" as const, ref: "pdc_design", title: "Design pass" };
const doc = (n: number) => ({ kind: "doc" as const, ref: `pdc_${n}`, title: `Doc ${n}` });

/** The board's page, its layout served by a fake platform; `before` runs ahead of the page (a record already arranged). */
async function openBoard(page: Page, before?: (l: FakeLayouts) => void, onDaemon?: (pane: number) => Promise<unknown>): Promise<FakeLayouts> {
  await reset(page);
  if (onDaemon) await onDaemon((await panes(page))[0]!);
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => r.fulfill({ json: { project: P, boards: r.request().url().includes(P) ? [VIEW.board] : [] } }));
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: VIEW }));
  // The PR's mirror (Arugula #1629): a PR pane reads it.
  await page.route("**/api/forge/items/fi_2868", (r) =>
    r.fulfill({ json: { id: "fi_2868", repo: "arugula-salad/arugula", number: 2868, kind: "pr", state: "open", title: "Sidebar caret sits beside the crumb", labels: ["ux"], assignees: [], reviewers: ["jake"], draft: false, merge_state: "blocked", head_ref: "fix/caret", base_ref: "main", url: "https://github.com/arugula-salad/arugula/pull/2868" } }),
  );
  await page.route("**/api/forge/items/fi_2868/checks", (r) =>
    r.fulfill({ json: { item: "fi_2868", head_sha: "c41e0a2", checks: [{ kind: "check_run", name: "e2e (3)", status: "in_progress", conclusion: null, url: null, updated_at: 1 }, { kind: "check_run", name: "web/unit", status: "completed", conclusion: "success", url: null, updated_at: 1 }] } }),
  );
  await page.route("**/api/forge/items/fi_2868/content", (r) => r.fulfill({ json: { item: "fi_2868", from: "mirror", body: { kind: "body", id: 1, author: "alec", body: "The caret sits beside the crumb now.", path: null, line: null, reply_to: null, created_at: 1, updated_at: 1 }, comments: [] } }));
  await page.route(`**/api/projects/${P}/ci-alerts`, (r) => r.fulfill({ json: { project: P, on: false, url: "", people: [], assign: false, key_made_by: null, key_made_at: null, last_event_at: null, open: [] } }));
  await page.route(`**/api/projects/${P}/sessions/by-card`, (r) => r.fulfill({ json: { project: P, groups: [] } }));
  await page.route(`**/api/projects/${P}/docs/*`, (r) => {
    const id = new URL(r.request().url()).pathname.split("/").pop()!;
    const d = { id, project: P, title: id === "pdc_design" ? "Design pass" : id, author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: 1, updated_at: 1 };
    return r.fulfill({ json: { doc: d, sections: [{ id: "s1", heading: "Flat by default", intent: "", body: "A third of the width for Needs you.", rev: 1 }], assets: [], writer: true, deleter: true, link: null } });
  });
  const l = await fakeLayouts(page, PLACE);
  before?.(l);
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route((u) => u.pathname.startsWith("/p/"), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${P}/boards/${B}`);
  await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
  await expect(page.locator('[data-board-group="zon_ux"]')).toBeVisible();
  return l;
}

test("a Doc beside the board fills its pane to the bottom (#1603)", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead(DOC);
  const d = page.locator('[data-layout-pane][data-pane-kind="doc"]');
  const doc = d.locator("[data-doc-page]");
  await expect(doc).toBeVisible();
  await expect
    .poll(async () => {
      const [p, c] = [await d.boundingBox(), await doc.boundingBox()];
      return p && c ? p.y + p.height - (c.y + c.height) : -1;
    })
    .toBeLessThanOrEqual(16);
  expect((await d.boundingBox())!.height).toBeGreaterThan(600);
});

const tabs = (page: Page) => page.locator("[data-board-tabs] [role=tab]");
const pane = (page: Page, title: string) => page.locator(`[data-layout-pane]`, { has: page.locator(".k-pane-title", { hasText: title }) });
/** Long enough since the last key or click that the person isn't busy. */
const idle = (page: Page) => page.waitForTimeout(4_300);

test("Review on a board's PR pane opens the review block beside it on the board, not in Machines (Arugula #2368)", async ({ page }) => {
  const l = await openBoard(page);
  await page.locator('[data-board-pr="fi_2868"] .k-row-line').click();
  const p = pane(page, "#2868 Sidebar caret");
  await expect(p.locator("[data-pr-pane-review]")).toBeVisible();
  const at = page.url();
  await p.locator("[data-pr-pane-review]").click();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "block", ref: expect.stringMatching(/^%\d+$/), title: "Review arugula-salad/arugula#2868" }, intent: "beside", tab: "home" });
  const review = pane(page, "Review arugula-salad/arugula#2868");
  await expect(review).toHaveAttribute("data-pane-kind", "block");
  await expect(review).toHaveAttribute("data-pane-focused", "");
  // Still the board, its PR beside the review.
  expect(page.url()).toBe(at);
  await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
  await expect(p).toBeVisible();
});

test("the board is its tab's default pane; a PR from the fold opens beside it, yours and focused, and the agent column keeps its width (Arugula #2465)", async ({ page }, info) => {
  const l = await openBoard(page);
  await expect(tabs(page)).toHaveText(["Product improvements1"]);
  // The board is quiet: its own heading, no title row.
  await expect(page.locator('[data-board-default="lanes"] .k-pane-title')).toHaveCount(0);
  const side = async () => (await page.locator(".board-desk-side").boundingBox())!.width;
  const wide = await side();
  await page.locator('[data-board-pr="fi_2868"] .k-row-line').click();
  await expect.poll(() => l.posted).toEqual([{ op: "show", pane: { kind: "pr", ref: "arugula-salad/arugula#2868", title: "#2868 Sidebar caret sits beside the crumb", machine: null, state: null }, intent: "beside", tab: "home", in_place_of: null }]);
  const p = pane(page, "#2868");
  await expect(p).toHaveAttribute("data-pane-by", "you");
  await expect(p).toHaveAttribute("data-pane-focused", "");
  // The PR itself (Arugula #1629): its item block from the mirror, checks running.
  await expect(p.locator('[data-pr-pane="fi_2868"] [data-item-head] .item-title')).toHaveText("Sidebar caret sits beside the crumb");
  await expect(p.locator("[data-item-pill]")).toHaveText("Open");
  await expect(p.locator('[data-check="running"]')).toContainText("e2e (3)");
  // The board compacts beside it.
  await expect(page.locator('[data-board-default="lanes"]')).toHaveAttribute("data-pane-compact", "");
  await expect(page.locator(`[data-board-desk="${B}"]`)).toHaveAttribute("data-board-beside", "");
  expect(Math.abs((await side()) - wide)).toBeLessThan(1);
  // "changed by you · Reset", while it differs from the default.
  await expect(page.locator("[data-board-changed]")).toContainText("changed by you");
  await page.screenshot({ path: info.outputPath("board-pr-beside.png") });
  await p.hover();
  await p.locator("[data-pane-close]").click();
  await expect(page.locator("[data-layout-pane]")).toHaveCount(0);
  await expect(page.locator(`[data-board-desk="${B}"]`)).not.toHaveAttribute("data-board-beside", "");
});

test("the lead opens a pane without taking the focus or the tab; busy in the last 4 seconds, it arrives quietly with a dot", async ({ page }, info) => {
  const l = await openBoard(page);
  await idle(page);
  // Idle: it slides in, with no dot, and the keys stay where they were.
  await page.keyboard.press("/");
  const find = page.locator("[data-board-find-input] input, input[data-board-find-input]").first();
  await expect(find).toBeFocused();
  await page.evaluate(() => (document.activeElement as HTMLElement).blur());
  await idle(page);
  await l.lead(DOC);
  const d = pane(page, "Design pass");
  await expect(d).toBeVisible();
  await expect(d).toHaveAttribute("data-pane-by", "lead");
  await expect(d.locator("[data-pane-dot]")).toHaveCount(0);
  await expect(d).not.toHaveAttribute("data-pane-focused", "");
  await expect(d.locator(".k-pane-meta")).toHaveText("lead");
  await expect(page.locator("[data-board-changed]")).toContainText("changed by lead");
  // Busy: typing in the find box, then the lead's next pane comes with a dot and the box keeps the keys.
  await page.keyboard.press("/");
  await expect(find).toBeFocused();
  await page.keyboard.type("caret");
  await l.lead({ kind: "run", ref: "run_deploy", title: "Run · deploy-preview" });
  const run = pane(page, "Run · deploy-preview");
  await expect(run.locator("[data-pane-dot]")).toBeVisible();
  await expect(find).toBeFocused();
  await expect(find).toHaveValue("caret");
  await page.screenshot({ path: info.outputPath("board-busy-dot.png") });
  // Looking at it takes the dot away.
  await page.keyboard.press("Escape");
  await run.click();
  await expect(run.locator("[data-pane-dot]")).toHaveCount(0);
});

test("a fourth agent pane closes the oldest the lead opened and you haven't touched; yours stay", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead(doc(1));
  await l.lead(doc(2));
  await l.lead(doc(3));
  // You maximise Doc 1 (⤢, then esc): it's yours now.
  await pane(page, "Doc 1").hover();
  await pane(page, "Doc 1").locator("[data-pane-max]").click();
  await expect(page.locator("[data-place-pane]")).toHaveCount(1);
  await expect(page.locator('[data-board-group="zon_ux"]')).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.locator('[data-board-group="zon_ux"]')).toBeVisible();
  await expect.poll(() => l.posted.map((c) => c.op)).toContain("maximise");
  await l.lead(doc(4));
  await expect(page.locator("[data-layout-pane] .k-pane-title")).toHaveText(["Doc 1", "Doc 3", "Doc 4"]);
  // What was closed is on the ⋯'s closed list.
  await page.locator("[data-board-more]").click();
  await expect(page.locator(`[role=menu] [data-board-reopen="${l.layout.closed[0]!.id}"]`)).toHaveText("Reopen Doc 2");
});

test("the lead's panes stack in a column of their own beside the board, and yours go on the right (#1589)", async ({ page }, info) => {
  const l = await openBoard(page);
  for (const n of [1, 2, 3]) await l.lead(doc(n));
  await expect(page.locator("[data-layout-pane]")).toHaveCount(3);
  // The board, and the lead's column: two children of the row, the lead's three stacked.
  const row = page.locator('[data-kit="tree-panes"] > [data-tree-dir="row"]');
  await expect(row.locator(":scope > [data-tree-child]")).toHaveCount(2);
  await expect(row.locator(':scope > [data-tree-child] > [data-tree-dir="column"] [data-layout-pane]')).toHaveCount(3);
  for (const c of await row.locator(":scope > [data-tree-child]").all()) expect((await c.boundingBox())!.width).toBeGreaterThanOrEqual(279);
  // Every pane's controls show, not only on hover.
  await page.mouse.move(5, 5);
  await expect(pane(page, "Doc 3").locator("[data-pane-close]")).toBeVisible();
  await page.screenshot({ path: info.outputPath("board-lead-column-1440.png"), animations: "disabled" });
});

test("a pane's title row drags it to any edge of another, its middle swaps them, and onto the strip's end it's a tab of its own (#1589)", async ({ page }, info) => {
  const l = await openBoard(page);
  await l.lead(doc(1));
  await l.lead(doc(2));
  const drag = async (from: string, to: string, at: (b: { x: number; y: number; width: number; height: number }) => [number, number]) => {
    const h = (await page.locator(`[data-layout-pane] .k-pane-head`, { hasText: from }).boundingBox())!;
    const t = (await page.locator(to).first().boundingBox())!;
    await page.mouse.move(h.x + 40, h.y + h.height / 2);
    await page.mouse.down();
    const [x, y] = at(t);
    await page.mouse.move(x, y, { steps: 8 });
    return async () => (await page.mouse.up(), undefined);
  };
  // Doc 2 under the board: the half it would take shows.
  const up = await drag("Doc 2", '[data-board-default="lanes"]', (b) => [b.x + b.width / 2, b.y + b.height - 20]);
  await expect(page.locator('[data-board-default="lanes"] [data-drop-edge="bottom"]')).toBeVisible();
  await page.screenshot({ path: info.outputPath("board-drag-edge.png") });
  await up();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "place", target: "lanes", edge: "bottom" });
  await expect(pane(page, "Doc 2")).toHaveAttribute("data-pane-touched", "");
  const col = page.locator('[data-tree-dir="column"]', { has: page.locator('[data-board-default="lanes"]') });
  await expect(col.locator("[data-layout-pane]")).toHaveCount(1);
  // Its middle: Doc 1 and Doc 2 swap.
  await (await drag("Doc 1", '[data-layout-pane]:has(.k-pane-title:text("Doc 2"))', (b) => [b.x + b.width / 2, b.y + b.height / 2]))();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "place", edge: "center" });
  await expect(col.locator(".k-pane-title")).toHaveText(["Doc 1"]);
  // Onto the tab strip's end: a tab of its own.
  await (await drag("Doc 2", "[data-board-tabs]", (b) => [b.x + b.width - 20, b.y + b.height / 2]))();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "move", tab: null });
  await expect(tabs(page)).toHaveCount(2);
});

test("a pane dragged between two tabs is a tab of its own there, and a tab's chip dragged onto a pane's edge joins it there, its panes as they sat (Arugula #1897)", async ({ page }, info) => {
  const l = await openBoard(page);
  await l.lead(doc(1));
  const two = (await l.lead(doc(2))).pane;
  const three = (await l.lead(doc(3))).pane;
  await pane(page, "Doc 1").locator("[data-pane-move]").click();
  await tabs(page).first().click();
  await expect(tabs(page)).toHaveCount(2);
  /** Press on `from`, move to (x, y) of `to`'s box; the drop is the returned function. */
  const drag = async (from: Locator, to: Locator, at: (b: { x: number; y: number; width: number; height: number }) => [number, number]) => {
    const h = (await from.boundingBox())!;
    await page.mouse.move(h.x + Math.min(40, h.width / 2), h.y + h.height / 2);
    await page.mouse.down();
    const [x, y] = at((await to.boundingBox())!);
    await page.mouse.move(x, y, { steps: 8 });
    return async () => (await page.mouse.up(), undefined);
  };
  const head = (t: string) => pane(page, t).locator(".k-pane-head");
  // Doc 2 onto the left half of Doc 1's chip: Machines' marker before it, then a tab of its own there.
  let up = await drag(head("Doc 2"), tabs(page).nth(1), (b) => [b.x + 6, b.y + b.height / 2]);
  await expect(page.locator("[data-board-tabs] .k-tab-marker")).toHaveCount(1);
  await expect(page.locator("[data-board-tabs] .k-tab-marker + [role=tab]")).toContainText("Doc 1");
  await page.screenshot({ path: info.outputPath("board-drag-pane-to-strip.png") });
  await up();
  await expect(page.locator("[data-board-tabs] .k-tab-marker")).toHaveCount(0);
  await expect.poll(() => l.posted.slice(-2)).toMatchObject([{ op: "move", pane: two, tab: null }, { op: "move_tab", index: 1 }]);
  await expect(tabs(page)).toHaveCount(3);
  await expect(tabs(page).nth(1)).toContainText("Doc 2");
  await expect(tabs(page).nth(2)).toContainText("Doc 1");
  // Doc 3 rests on Doc 2's chip, which shows its tab, and drops under Doc 2 there.
  up = await drag(head("Doc 3"), tabs(page).nth(1), (b) => [b.x + b.width / 2, b.y + b.height / 2]);
  await expect(tabs(page).nth(1)).toHaveAttribute("aria-selected", "true");
  const b2 = (await pane(page, "Doc 2").boundingBox())!;
  await page.mouse.move(b2.x + b2.width / 2, b2.y + b2.height - 20, { steps: 6 });
  await up();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "place", pane: three, target: two, edge: "bottom" });
  await expect(page.locator("[data-layout-pane]")).toHaveCount(2);
  await tabs(page).first().click();
  // Doc 2's chip onto the board's right edge: the half it would take shows, then its panes join the board there, Doc 3 still under Doc 2.
  const lanes = page.locator('[data-board-default="lanes"]');
  up = await drag(tabs(page).nth(1), lanes, (b) => [b.x + b.width - 20, b.y + b.height / 2]);
  await expect(lanes.locator('[data-drop-edge="right"]')).toBeVisible();
  await expect(page.locator(".k-drag-ghost")).toContainText("Doc 2");
  await page.screenshot({ path: info.outputPath("board-drag-tab-to-pane.png") });
  await up();
  await expect.poll(() => l.posted.slice(-2)).toMatchObject([
    { op: "place", pane: two, target: "lanes", edge: "right" },
    { op: "place", pane: three, target: two, edge: "bottom" },
  ]);
  await expect(tabs(page)).toHaveCount(2);
  await expect(tabs(page).nth(1)).toContainText("Doc 1");
  const col = page.locator('[data-tree-dir="column"]', { has: pane(page, "Doc 2") });
  await expect(col.locator(".k-pane-title")).toHaveText(["Doc 2", "Doc 3"]);
  await expect(pane(page, "Doc 2")).toHaveAttribute("data-pane-touched", "");
  // The shown tab's chip has no target on its own panes: Doc 1's tab, over Doc 1.
  await tabs(page).nth(1).click();
  up = await drag(tabs(page).nth(1), pane(page, "Doc 1"), (b) => [b.x + b.width - 20, b.y + b.height / 2]);
  await expect(page.locator("[data-drop-edge]")).toHaveCount(0);
  const n = l.posted.length;
  await up();
  await page.waitForTimeout(300);
  expect(l.posted.length).toBe(n);
});

test("a divider drags across or down and keeps its split; a tab drags into order and renames in place (#1589)", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead(doc(1));
  await l.lead(doc(2));
  // The lead's column: its divider drags down.
  const div = page.locator('[data-tree-dir="column"] > [data-tree-divider]').first();
  const b = (await div.boundingBox())!;
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2, b.y + 120, { steps: 6 });
  await page.mouse.up();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "weights", tab: "home" });
  const w = (l.posted.at(-1) as { weights: number[] }).weights;
  expect(w[0]!).toBeGreaterThan(w[1]!);
  await page.reload();
  await expect(page.locator('[data-tree-dir="column"] > [data-tree-child]').first()).toHaveCSS("flex-grow", String(w[0]));
  // Two tabs of their own; the second dragged before the first, then renamed.
  for (const t of ["Doc 1", "Doc 2"]) {
    await pane(page, t).locator("[data-pane-move]").click();
    await tabs(page).first().click();
  }
  await expect(tabs(page)).toHaveCount(3);
  const second = (await tabs(page).nth(2).boundingBox())!;
  const first = (await tabs(page).nth(1).boundingBox())!;
  await page.mouse.move(second.x + 20, second.y + second.height / 2);
  await page.mouse.down();
  await page.mouse.move(first.x + 10, first.y + first.height / 2, { steps: 6 });
  await page.mouse.up();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "move_tab", index: 1 });
  await expect(tabs(page).nth(1)).toContainText("Doc 2");
  await tabs(page).nth(1).dblclick();
  await page.locator("input.k-tab-rename").fill("Review");
  // The record read again while you type (the stream's `layout` event) keeps what you typed (Arugula #2259).
  const read = page.waitForResponse((r) => r.url().includes("/api/layouts/") && r.request().method() === "GET");
  await l.say();
  await read;
  await page.evaluate(() => new Promise(requestAnimationFrame));
  await expect(page.locator("input.k-tab-rename")).toHaveValue("Review");
  await page.keyboard.press("Enter");
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "rename_tab", title: "Review" });
  await expect(tabs(page).nth(1)).toContainText("Review");
});

test("Reset puts the board back alone and sends what was opened to the closed list; Reopen brings one back", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead(DOC);
  await l.lead(doc(2));
  await expect(page.locator("[data-layout-pane]")).toHaveCount(2);
  // The board is a pane like the rest (#1589): its own ⤢ and ×.
  await expect(page.locator('[data-board-default="lanes"] [data-pane-close]')).toHaveCount(1);
  await page.locator("[data-board-reset]").click();
  await expect(page.locator("[data-layout-pane]")).toHaveCount(0);
  await expect(page.locator("[data-place-pane]")).toHaveCount(1);
  await expect(page.locator("[data-board-changed]")).toHaveCount(0);
  await page.locator("[data-board-more]").click();
  await page.locator(`[role=menu] [data-board-reopen]`, { hasText: "Design pass" }).click();
  await expect(pane(page, "Design pass")).toBeVisible();
});

test("the lead shows a run in place of a group for a while; ↺ puts the group back", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead({ kind: "run", ref: "run_main", title: "Run · main" }, "beside", "zon_ux");
  const run = pane(page, "Run · main");
  await expect(run.locator(".k-pane-meta")).toHaveText("in place of UX · lead");
  await expect(page.locator('[data-board-group="zon_ux"]')).toHaveCount(0);
  await run.hover();
  await run.locator('[data-pane-restore="zon_ux"]').click();
  await expect(page.locator('[data-board-group="zon_ux"]')).toBeVisible();
});

test("for_you: a prompt opens a tab of its own that never becomes current, with a Needs-you row pointing at it; answered, both go", async ({ page }, info) => {
  const l = await openBoard(page);
  await page.locator('[data-board-group="zon_ux"]').click();
  const r = await l.lead({ kind: "prompt", ref: "%7", title: "Allow git clone", machine: "dust" }, "for_you");
  const item = { id: "fy_1", kind: "for_you", group: "decide", counts: true, title: "Allow git clone", lines: [], from: { agent: "claude@dust", machine: "mch_dust" }, subject: { type: "tab", id: r.tab, url: `/p/${P}/boards/${B}`, project: P, place: PLACE, tab: r.tab }, since: Date.now() };
  await page.evaluate((items) => (window as unknown as { __inboxSay(i: unknown[]): void }).__inboxSay(items), [item]);
  await expect(tabs(page)).toHaveCount(2);
  await expect(tabs(page).nth(1)).toHaveAttribute("aria-selected", "false");
  await expect(tabs(page).nth(1).locator("[data-tab-dot]")).toBeVisible();
  await expect(page.locator('[data-board-group="zon_ux"]')).toBeVisible();
  const row = page.locator('[data-needs-list] [data-need-item="fy_1"]');
  await expect(row).toContainText("Allow git clone");
  await expect(row).toContainText("tab 2");
  await page.screenshot({ path: info.outputPath("board-for-you.png") });
  // You go there from the row: the prompt pane, answered in place.
  await row.locator("button[aria-expanded]").first().click();
  await row.getByRole("button", { name: /^Open/ }).click();
  await expect(tabs(page).nth(1)).toHaveAttribute("aria-selected", "true");
  const p = page.locator('[data-pane-kind="prompt"]');
  await expect(p).toBeVisible();
  await expect(p.locator(".k-mark")).toBeVisible();
  // Answered (on its machine): the platform closes the pane and its tab, and the row goes.
  l.layout.tabs = l.layout.tabs.filter((t) => t.id !== r.tab);
  l.layout.rev++;
  await l.say();
  await page.evaluate(() => (window as unknown as { __inboxSay(i: unknown[]): void }).__inboxSay([]));
  await expect(tabs(page)).toHaveCount(1);
  await expect(tabs(page).first()).toHaveAttribute("aria-selected", "true");
  await expect(row).toHaveCount(0);
});

test("the panes' controls: ⤢ maximises and esc comes back, × closes a pane, a tab's × closes the tab; 1–4 pick a tab (no new keys until #1534)", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead(DOC);
  await l.lead({ kind: "run", ref: "run_deploy", title: "Run · deploy-preview" }, "for_you");
  const d = pane(page, "Design pass");
  await d.hover();
  await d.locator("[data-pane-max]").click();
  await expect(page.locator("[data-place-pane]")).toHaveCount(1);
  await page.locator("body").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("Escape");
  await expect(page.locator('[data-board-group="zon_ux"]')).toBeVisible();
  await d.hover();
  await d.locator("[data-pane-close]").click();
  await expect(d).toHaveCount(0);
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "close" });
  await page.keyboard.press("2");
  await expect(tabs(page).nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(pane(page, "Run · deploy-preview")).toBeVisible();
  await page.locator("[data-board-tabs] [data-tab-x]").click();
  await expect(tabs(page)).toHaveCount(1);
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "close_tab" });
  // No key beyond main's: `w`, `[` and `]` do nothing to the panes.
  const ids = await page.evaluate(() => (window as unknown as { __arugulaKeys(): string[] }).__arugulaKeys());
  for (const k of ["board.pane.next", "board.pane.prev", "board.pane.close", "board.tab.close", "board.pane.max", "board.reset"]) expect(ids).not.toContain(k);
  expect(ids).toContain("board.tab");
});

test("the layout follows across reloads, and a moved pane is a tab of its own", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead(DOC);
  const d = pane(page, "Design pass");
  await d.hover();
  await d.locator("[data-pane-move]").click();
  await expect(tabs(page)).toHaveCount(2);
  await expect(tabs(page).first()).toHaveAttribute("aria-selected", "true");
  await page.reload();
  await expect(tabs(page)).toHaveCount(2);
  await expect(tabs(page).nth(1)).toContainText("Design pass");
  await expect(page.locator("[data-layout-pane]")).toHaveCount(0);
  await page.keyboard.press("2");
  await expect(pane(page, "Design pass")).toBeVisible();
  expect(l.layout.tabs[1]!.panes[0]!.touched).toBe(true);
});

test("a linked Doc opens from + pane as yours, and its ⋯ takes it off the board (Arugula #1524)", async ({ page }) => {
  const gone: string[] = [];
  await page.route(`**/api/boards/${B}/docs/bdc_1`, (r) => (gone.push(r.request().method()), r.fulfill({ json: { ...VIEW, docs: [] } })));
  await openBoard(page);
  await page.locator("[data-place-add]").click();
  await page.locator('[data-add-pane-sheet] [data-open-anything-row="pdc_design"] .k-row-line').click();
  const d = pane(page, "Design pass");
  await expect(d).toHaveAttribute("data-pane-by", "you");
  await d.locator("[data-doc-more]").click();
  await page.locator('[role=menu] [data-board-doc-remove="bdc_1"]').click();
  await expect.poll(() => gone).toEqual(["DELETE"]);
  await expect(d).toHaveCount(0);
});

test("a run beside the board is its run page, with no way back to the Runs list (Lift 6a, #1483)", async ({ page }) => {
  const run = { id: "run_deploy", project: P, workspace: null, trigger: "manual", source: {}, op: "", op_hash: "", daemon: "", state: "succeeded", started_by: "acct_a", started_by_agent: null, grant: null, last_seq: 0, created_at: Date.now() - 60_000, started_at: Date.now() - 60_000, ended_at: Date.now(), exit_code: 0, pane: null, events: [] };
  await page.route(/\/api\/runs\/run_deploy(\?.*)?$/, (r) => r.fulfill({ json: run }));
  const l = await openBoard(page);
  await l.lead({ kind: "run", ref: "run_deploy", title: "Run · deploy-preview" });
  const p = pane(page, "Run · deploy-preview");
  await expect(p.locator('[data-run="run_deploy"]')).toBeVisible();
  await expect(p.locator("[data-run-back]")).toHaveCount(0);
});

test("+ pane splits the tab's body: the pane is the board's sibling at full height, the board scrolls alone, the divider drags, and a reload keeps the split (#1565)", async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 640 });
  const l = await openBoard(page);
  await page.locator("[data-place-add]").click();
  await page.locator('[data-add-pane-sheet] [data-open-anything-row="pdc_design"] .k-row-line').click();
  const d = pane(page, "Design pass");
  await expect(d).toBeVisible();
  const board = page.locator('[data-board-default="lanes"]');
  // Siblings in the tab body's panes, not the pane inside the board.
  const row = '.board-desk-main > [data-kit="tree-panes"] > [data-tree-dir="row"] > [data-tree-child]';
  await expect(page.locator(`${row} > [data-board-default]`)).toHaveCount(1);
  await expect(page.locator(`${row} > [data-layout-pane]`)).toHaveCount(1);
  await expect(board.locator("[data-layout-pane]")).toHaveCount(0);
  // Both full height: the same top and bottom, the board's header inside the board.
  const panes = (await page.locator('.board-desk-main > [data-kit="tree-panes"]').boundingBox())!;
  for (const b of [(await board.boundingBox())!, (await d.boundingBox())!]) {
    expect(Math.abs(b.y - panes.y)).toBeLessThan(1.5);
    expect(Math.abs(b.y + b.height - (panes.y + panes.height))).toBeLessThan(1.5);
  }
  await expect(board.locator("[data-board-head]")).toBeVisible();
  // The board scrolls alone: its body moves, the pane beside it doesn't.
  const body = board.locator(":scope > .k-pane-body");
  expect(await body.evaluate((e) => e.scrollHeight > e.clientHeight)).toBe(true);
  const top = (await d.boundingBox())!.y;
  await body.evaluate((e) => (e.scrollTop = 200));
  expect(await body.evaluate((e) => e.scrollTop)).toBeGreaterThan(0);
  expect((await d.boundingBox())!.y).toBe(top);
  expect(await page.locator(".board-desk-main").evaluate((e) => e.scrollTop)).toBe(0);
  await page.screenshot({ path: info.outputPath("board-pane-split-1440.png") });
  // At 2000 the board's PR strip ellipsises inside its pane: nothing runs past it sideways.
  await page.setViewportSize({ width: 2000, height: 1000 });
  await body.evaluate((e) => (e.scrollTop = 0));
  await expect.poll(() => body.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  await page.screenshot({ path: info.outputPath("board-pane-split-2000.png") });
  await page.setViewportSize({ width: 1440, height: 640 });
  // The divider drags, and the board's share is kept.
  const line = (await page.locator("[data-tree-divider]").boundingBox())!;
  await page.mouse.move(line.x + line.width / 2, line.y + 100);
  await page.mouse.down();
  await page.mouse.move(line.x - 120, line.y + 100, { steps: 4 });
  await page.mouse.up();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "weights", panes: ["lanes", l.layout.tabs[0]!.panes[0]!.id] });
  // A reload keeps the split.
  await page.reload();
  await expect(pane(page, "Design pass")).toBeVisible();
  await expect(page.locator(`${row} > [data-board-default]`)).toHaveCount(1);
  await expect(page.locator(`${row}`)).toHaveCount(2);
});

test("a Doc beside the board at 1440 is its reading view: no margin, contents or agent panel, the Overview title's size, On this page in its ⋯; ⤢ gives the page back (Arugula #1592, #1716)", async ({ page }, info) => {
  const l = await openBoard(page);
  await page.route(`**/api/projects/${P}/docs/pdc_design`, (r) => {
    const d = { id: "pdc_design", project: P, title: "Design pass", author: "acct_a", agent: { machine: "mch_dust", machine_name: "dust", session: "design" }, sections: 2, written: 2, rev: 1, created_at: 1, updated_at: 1 };
    const sections = [
      { id: "s1", heading: "Flat by default", intent: "", body: "A third of the width for Needs you.", rev: 1 },
      { id: "s2", heading: "One frame", intent: "", body: "Work and panel on the same lines.", rev: 1 },
    ];
    return r.fulfill({ json: { doc: d, sections, assets: [], writer: true, deleter: true, link: null } });
  });
  await l.lead(DOC);
  const d = pane(page, "Design pass");
  const place = d.locator("[data-doc-page=pdc_design]");
  await expect(place).toHaveAttribute("data-doc-pane", "");
  await expect(d.locator("[data-section=s2]")).toBeVisible();
  await expect(d.locator("[data-doc-margin]")).toHaveCount(0);
  await expect(d.locator("[data-doc-toc]")).toHaveCount(0);
  await expect(d.locator("[data-panel-col]")).toHaveCount(0);
  await expect(d.locator("[data-doc-public], [data-doc-writer]")).toHaveCount(0);
  // The title heads the pane as the Overview's title heads it (--text-display, #1716), not at the page's Doc size.
  const size = (loc: typeof d) => loc.locator(".doc-title").evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
  const display = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--text-display")));
  expect(await size(d)).toBe(display);
  // The body reaches across the pane, up to its measure.
  const work = await d.locator(".doc-place-work").boundingBox();
  const body = await d.locator(".project-doc").boundingBox();
  expect(body!.width).toBeGreaterThan(work!.width - 8);
  await d.locator("[data-doc-more]").click();
  const menu = page.locator("[role=menu]");
  await expect(menu.getByText("On this page")).toBeVisible();
  await expect(menu.locator("[data-doc-toc-go]")).toHaveText(["Flat by default", "One frame"]);
  await page.screenshot({ path: info.outputPath("doc-in-pane.png") });
  await page.keyboard.press("Escape");
  // ⤢: the reading page back, but still in the board's frame, with no agent
  // column, Needs you or list of its own (Arugula #2482). Beside the board's
  // desk its column is under the rail's room (Arugula #2467), so its
  // contents are in its ⋯, with the page's title size; `↵` on the board's
  // row of the boards' list folds it to its strip (the zoom, #2468).
  await page.locator('[data-work-list-of="boards"] [data-work-row] > .k-row-line[aria-current]').focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-work-frame].boards-work")).toHaveAttribute("data-list", "folded");
  await d.hover();
  await d.locator("[data-pane-max]").click();
  await expect(place).not.toHaveAttribute("data-doc-pane", "");
  await expect(place).toHaveAttribute("data-doc-placed", "max");
  await expect(d.locator("[data-agent-column], [data-panel-col], [data-needs-list], [data-work-list], [data-work-frame]")).toHaveCount(0);
  expect(await size(d)).toBeGreaterThan(display);
  await expect(d.locator("[data-toc-away]")).toHaveCount(1);
  await d.locator("[data-doc-more]").click();
  await expect(page.locator("[role=menu] [data-doc-toc-go]")).toHaveText(["Flat by default", "One frame"]);
});

/** How many characters of the Doc's body text a line holds: its first
 * paragraph's width over its font's mean letter, as English sets it. */
const lineChars = (d: Locator) =>
  d.locator("[data-section] .doc-body p").first().evaluate((p) => {
    const ctx = document.createElement("canvas").getContext("2d")!;
    ctx.font = getComputedStyle(p).font;
    const sample = "The launch plan keeps one frame for the work and its agent, flat by default.";
    return p.getBoundingClientRect().width / (ctx.measureText(sample).width / sample.length);
  });

for (const width of [1280, 1440, 1920])
  test(`a Doc in a board's pane at ${width}, maximised or not, is the Doc alone at a reading width: no agent column, Needs you or list of its own (Arugula #2482)`, async ({ page }, info) => {
    await page.setViewportSize({ width, height: 900 });
    const l = await openBoard(page);
    await l.lead(DOC);
    const d = pane(page, "Design pass");
    const place = d.locator("[data-doc-page=pdc_design]");
    const own = d.locator("[data-agent-column], [data-panel-col], [data-needs-list], [data-work-list], [data-work-frame]");
    await expect(place).toHaveAttribute("data-doc-pane", "");
    await expect(d.locator("[data-section=s1]")).toBeVisible();
    await expect(own).toHaveCount(0);
    // Beside the board, the paper takes the pane's width, up to its measure:
    // 68 characters where the pane has room for them.
    const room = (await d.locator(".doc-place-work").boundingBox())!.width;
    const chars = await lineChars(d);
    if (room >= 640) expect(chars).toBeGreaterThanOrEqual(68);
    else expect((await d.locator("[data-section] .doc-body p").first().boundingBox())!.width).toBeGreaterThanOrEqual(room - 80);
    await d.hover();
    await d.locator("[data-pane-max]").click();
    await expect(place).not.toHaveAttribute("data-doc-pane", "");
    await expect(own).toHaveCount(0);
    expect(await lineChars(d)).toBeGreaterThanOrEqual(68);
    await page.screenshot({ path: info.outputPath(`doc-max-${width}.png`) });
  });

test("+ Pane is Open anything, the board's own first in each kind, and says where the pane goes: below the board, or a tab of its own (#1589, #1602)", async ({ page }, info) => {
  await page.route(`**/api/projects/${P}/docs`, (r) => r.fulfill({ json: { project: P, docs: [{ id: "pdc_design", title: "Design pass", sections: 1, written: 1 }, { id: "pdc_other", title: "Release plan", sections: 2, written: 2 }] } }));
  const l = await openBoard(page);
  await page.locator("[data-place-add]").click();
  const sheet = page.locator("[data-add-pane-sheet]");
  await expect(sheet.locator('[data-open-anything-kind="doc"] [data-open-anything-row]')).toHaveText([/Design pass/, /Release plan/]);
  await expect(sheet.locator('[data-open-anything-row="arugula-salad/arugula#2868"]')).toContainText("Sidebar caret");
  // Up to 3 of a kind while the box is empty.
  await expect(sheet.locator('[data-open-anything-kind="issue"] [data-open-anything-row]')).toHaveCount(3);
  await sheet.locator("[data-open-anything-box]").fill("release");
  await expect(sheet.locator('[data-open-anything-kind="doc"] [data-open-anything-row]')).toHaveCount(1);
  await sheet.getByRole("radio", { name: "Below the board" }).click();
  await page.screenshot({ path: info.outputPath("board-add-pane-sheet.png") });
  await sheet.locator('[data-open-anything-row="pdc_other"] .k-row-line').click();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "doc", ref: "pdc_other" }, beside: "lanes", edge: "bottom" });
  await expect(page.locator('[data-tree-dir="column"] [data-board-default="lanes"]')).toBeVisible();
  // A tab of its own: shown, then moved there.
  await page.locator("[data-place-add]").click();
  await sheet.getByRole("radio", { name: "A tab of its own" }).click();
  await sheet.locator('[data-open-anything-row="pdc_design"] .k-row-line').click();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "move", tab: null });
  await expect(tabs(page)).toHaveCount(2);
});

test("Open anything: an address is a web page, Enter opens the top one, the arrows move and Escape closes (#1602)", async ({ page }) => {
  const l = await openBoard(page);
  await page.locator("[data-place-add]").click();
  const sheet = page.locator("[data-add-pane-sheet]");
  const box = sheet.locator("[data-open-anything-box]");
  await expect(box).toBeFocused();
  await box.press("ArrowDown");
  await expect(sheet.locator(".k-row-line").first()).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await expect(box).toBeFocused();
  await box.fill("example.com/docs");
  await expect(sheet.locator("[data-open-anything-kind]")).toHaveCount(1);
  await expect(sheet.locator('[data-open-anything-kind="web"]')).toContainText("Open https://example.com/docs");
  await box.press("Enter");
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "preview", ref: "https://example.com/docs", title: "example.com" } });
  await expect(sheet).toHaveCount(0);
  await page.locator("[data-place-add]").click();
  await expect(sheet).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
});

test("New shell on a machine starts a shell there and places it; one the machine refuses says why in the sheet (Arugula #1713)", async ({ page }) => {
  // dust is the suite's daemon (app-frame-page's `__machines`).
  await page.addInitScript(() => void ((window as unknown as { __machines: unknown }).__machines = [{ machine: "m_suite", name: "dust" }]));
  const l = await openBoard(page);
  await page.locator("[data-place-add]").click();
  const sheet = page.locator("[data-add-pane-sheet]");
  const row = sheet.locator('[data-open-anything-row="new:m_suite"] .k-row-line');
  await expect(row).toHaveText(/New shell on dust/);
  // Refused: the machine's reason, in the sheet, which stays open.
  await page.route("**/api/run", (r) => r.fulfill({ status: 503, json: { error: "too many panes" } }), { times: 1 });
  await row.click();
  await expect(sheet.locator("[data-open-anything-failed]")).toHaveText("Couldn't start a shell on dust: too many panes");
  const shown = l.posted.length;
  // Started: a real shell on the daemon, right of the board.
  await row.click();
  await expect.poll(() => l.posted.length).toBeGreaterThan(shown);
  expect(l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "terminal", ref: expect.stringMatching(/^%\d+$/), machine: "m_suite", title: "dust shell" }, beside: "lanes", edge: "right" });
  await expect(sheet).toHaveCount(0);
});

/** A shell on the suite's daemon, started there as Machines starts one, shown beside the board: its pane there, and its pane in the layout. */
async function shellBeside(page: Page, l: FakeLayouts): Promise<{ pane: number; shown: string }> {
  const pane = await page.evaluate(async () => (await (await fetch("/api/run", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" })).json()).pane as number);
  const shown = await l.lead({ kind: "terminal", ref: `%${pane}`, title: "dust shell", machine: "m_suite" });
  return { pane, shown: shown.pane };
}
/** A new shell started in the board with Open anything: its pane on the daemon, and its pane in the layout. */
async function newShellHere(page: Page, l: FakeLayouts): Promise<{ pane: number; shown: string }> {
  await page.locator("[data-place-add]").click();
  await page.locator('[data-add-pane-sheet] [data-open-anything-row="new:m_suite"] .k-row-line').click();
  await expect.poll(() => panesOfFake(l).find((p) => p.kind === "terminal")).toBeTruthy();
  const p = panesOfFake(l).find((p) => p.kind === "terminal")!;
  return { pane: Number(p.ref.slice(1)), shown: p.id };
}
const panesOfFake = (l: FakeLayouts) => l.layout.tabs.flatMap((t) => t.panes);
const onDaemon = async (page: Page) => ((await (await page.request.get("/api/panes")).json()) as { id: number }[]).map((p) => p.id);
const suiteMachine = (page: Page) => page.addInitScript(() => void ((window as unknown as { __machines: unknown }).__machines = [{ machine: "m_suite", name: "dust" }]));

test("a terminal's shell exiting closes its pane in the board, as on Machines (Arugula #1863)", async ({ page }) => {
  await suiteMachine(page);
  const l = await openBoard(page);
  const { shown } = await shellBeside(page, l);
  const term = page.locator(`[data-layout-pane="${shown}"] [data-live-slot] .xterm`);
  await expect(term).toBeVisible();
  await term.click();
  await page.keyboard.type("exit\n");
  await expect.poll(() => l.posted).toContainEqual({ op: "close", pane: shown });
  await expect(page.locator(`[data-layout-pane="${shown}"]`)).toHaveCount(0);
});

test("a close for an exited shell that control refuses is sent once and says why, not again on the re-read or the stream (Arugula #2111)", async ({ page }) => {
  await suiteMachine(page);
  const l = await openBoard(page);
  const { shown } = await shellBeside(page, l);
  l.refuse = (c) => (c.op === "close" && c.pane === shown ? "this pane isn't yours to close" : null);
  const term = page.locator(`[data-layout-pane="${shown}"] [data-live-slot] .xterm`);
  await expect(term).toBeVisible();
  await term.click();
  await page.keyboard.type("exit\n");
  await expect.poll(() => l.posted).toContainEqual({ op: "close", pane: shown });
  await expect(page.getByText("Couldn't change the layout: this pane isn't yours to close")).toBeVisible();
  // The stream says the record changed (it didn't): read again, the close isn't sent again.
  await l.say();
  await l.say();
  await page.waitForTimeout(2_000);
  expect(l.posted.filter((c) => c.op === "close")).toEqual([{ op: "close", pane: shown }]);
  await expect(page.locator(`[data-layout-pane="${shown}"]`)).toHaveCount(1);
});

test("closing the pane of a shell the board started ends the shell, as on Machines (Arugula #1863)", async ({ page }) => {
  await suiteMachine(page);
  const l = await openBoard(page);
  const { pane: shell, shown } = await newShellHere(page, l);
  await expect(page.locator(`[data-layout-pane="${shown}"] [data-live-slot] .xterm`)).toBeVisible();
  await expect.poll(() => onDaemon(page)).toContain(shell);
  await page.locator(`[data-layout-pane="${shown}"] [data-pane-close]`).click();
  await expect.poll(() => onDaemon(page)).not.toContain(shell);
});

test("closing the pane of a shell the board didn't start (one from Machines) leaves the shell running (Arugula #1863)", async ({ page }) => {
  await suiteMachine(page);
  const l = await openBoard(page);
  const { pane: shell, shown } = await shellBeside(page, l);
  await expect(page.locator(`[data-layout-pane="${shown}"] [data-live-slot] .xterm`)).toBeVisible();
  await page.locator(`[data-layout-pane="${shown}"] [data-pane-close]`).click();
  await expect.poll(() => l.posted).toContainEqual({ op: "close", pane: shown });
  await page.waitForTimeout(1_500);
  expect(await onDaemon(page)).toContain(shell);
});

test("adding a pane is the layout's, as on Machines: no + pane in the board's header; a pane's + adds beside it, an empty tab offers one (#1589)", async ({ page }) => {
  const l = await openBoard(page);
  await expect(page.locator("[data-board-head] [data-place-add], .board-desk-head [data-place-add]")).toHaveCount(0);
  await expect(page.locator("[data-board-tabs] [data-place-add]")).toBeVisible();
  await l.lead(doc(1));
  await pane(page, "Doc 1").locator("[data-pane-split]").click();
  const sheet = page.locator("[data-add-pane-sheet]");
  await expect(sheet.getByRole("radio", { name: "Below Doc 1" })).toBeVisible();
  await sheet.getByRole("radio", { name: "Below Doc 1" }).click();
  await sheet.locator('[data-open-anything-row="pdc_design"] .k-row-line').click();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", beside: l.layout.tabs[0]!.panes[0]!.id, edge: "bottom" });
  // The board closed, nothing left: the empty tab offers a pane.
  for (const t of ["Design pass", "Doc 1"]) await pane(page, t).locator("[data-pane-close]").click();
  await page.locator('[data-board-default="lanes"] [data-pane-close]').click();
  await page.locator("[data-place-add-empty]").click();
  await expect(sheet).toBeVisible();
});

test("for_you: a terminal's tab shows the terminal's body, as the same pane beside does", async ({ page }) => {
  const l = await openBoard(page);
  const term = { kind: "terminal" as const, ref: "%3", title: "Terminal on dust", machine: "dust" };
  const beside = await l.lead(term);
  await expect(pane(page, "Terminal on dust").locator(".k-pane-body")).not.toBeEmpty();
  await page.locator(`[data-layout-pane="${beside.pane}"] [data-pane-close]`).click({ force: true });
  await l.lead(term, "for_you");
  await tabs(page).nth(1).click();
  const p = pane(page, "Terminal on dust");
  await expect(p).toBeVisible();
  await expect(p.locator(".k-pane-body")).toContainText(/reach/i);
  // It fills the tab: its body is most of the tab's height.
  const tree = (await page.locator(".k-tree").boundingBox())!;
  expect((await p.locator(".k-pane-body").boundingBox())!.height).toBeGreaterThan(tree.height * 0.8);
});

test("a machine's board, file and embed blocks placed as blocks draw their own views, as on the machine (Arugula #1799)", async ({ page }) => {
  // Google, made up: CI can't count on reaching it (embed.spec.ts).
  await page.route("https://docs.google.com/**", (r) => r.fulfill({ contentType: "text/html", body: `<title>Fixture</title><h1 id="h">google doc</h1>` }));
  const file = join(mkdtempSync(join(tmpdir(), "arugula-place-")), "notes.md");
  writeFileSync(file, "# Notes\nplaced in the board, drawn as on its machine\n");
  const made: Record<string, number> = {};
  const l = await openBoard(page, undefined, async (term) => {
    for (const [type, config] of [["board", { board: B }], ["file", { path: file, line: 2 }], ["embed", { url: "https://docs.google.com/document/d/1AbCdEfGhIjKlMnOpQrStUvWxYz0123456789/edit" }]] as const) {
      made[type] = await page.evaluate(
        async ([type, config, term]) => {
          const r = await window.__arugula.client.request("POST", "/api/blocks", { type, config, local: true, split: term, from_pane: term });
          return (await r.json<{ block: number }>()).block;
        },
        [type, config, term] as const,
      );
    }
  });
  await l.lead({ kind: "block", ref: `%${made.board}`, title: "Board on dust", machine: "m_suite" });
  await l.lead({ kind: "block", ref: `%${made.file}`, title: "notes.md on dust", machine: "m_suite" });
  await l.lead({ kind: "block", ref: `%${made.embed}`, title: "Launch doc on dust", machine: "m_suite" });
  // The board block's own view (board.tsx's), not the board place pane's.
  const board = pane(page, "Board on dust");
  await expect(board).toHaveAttribute("data-pane-kind", "block");
  await expect(board.locator(`[data-board-block="${B}"] [data-board-row]`).first()).toBeVisible();
  // The file block's own view, at its line.
  const shown = pane(page, "notes.md on dust").locator(`[data-file-block="${made.file}"]`);
  await expect(shown.locator(".cm-content")).toContainText("placed in the board, drawn as on its machine");
  // The embed block's own view: its provider's page, in its frame.
  const embed = pane(page, "Launch doc on dust");
  await expect(embed.locator("[data-embed]")).toBeVisible();
  await expect(embed.frameLocator("iframe").locator("#h")).toHaveText("google doc");
});

test("for_you: a PR's tab shows the PR", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead({ kind: "pr", ref: "arugula-salad/arugula#2868", title: "#2868 Sidebar caret sits beside the crumb", machine: null, state: null }, "for_you");
  await tabs(page).nth(1).click();
  await expect(pane(page, "#2868").locator('[data-pr-pane="fi_2868"]')).toBeVisible();
});

test("a Doc kept on a machine is the pane's own note on a board, not a project Doc (Arugula #1649)", async ({ page }) => {
  const l = await openBoard(page);
  await l.lead({ kind: "doc", ref: "0123456789abcdef", title: "My briefing", machine: "mch_dust", state: "Doc on dust" });
  await expect(pane(page, "My briefing").locator('[data-pane-machine-doc="0123456789abcdef"]')).toContainText("is kept on its machine");
});

/** A Doc an agent put in a tab for you, and its Needs you item (Arugula #1680). */
const LOOK = { kind: "doc" as const, ref: "pdc_0d0c", title: "Launch plan" };
const lookItem = (tab: string) => ({ id: `tab:${PLACE}:${tab}`, kind: "for_you", group: "decide", counts: true, title: "Launch plan", lines: [], from: { agent: "claude@dust", machine: "mch_dust" }, subject: { type: "tab", id: tab, url: `/p/${P}/boards/${B}`, project: P, place: PLACE, tab }, since: Date.now() });

test("a Doc put in front of you clears from Needs you when its Open is pressed; its tab stays (Arugula #1680)", async ({ page }) => {
  const l = await openBoard(page);
  const r = await l.lead(LOOK, "for_you");
  await page.evaluate((items) => (window as unknown as { __inboxSay(i: unknown[]): void }).__inboxSay(items), [lookItem(r.tab)]);
  const row = page.locator(`[data-needs-list] [data-need-item="tab:${PLACE}:${r.tab}"]`);
  await expect(row).toContainText("Launch plan");
  await row.locator("button[aria-expanded]").first().click();
  await row.getByRole("button", { name: /^Open/ }).click();
  await expect(tabs(page).nth(1)).toHaveAttribute("aria-selected", "true");
  expect(l.posted).toContainEqual({ op: "seen", tab: r.tab });
  await expect(row).toHaveCount(0);
  await expect(page.locator("[data-needs-list] [data-needs-count]")).toHaveText("");
  await expect(tabs(page)).toHaveCount(2);
});

test("a Doc put in front of you clears from Needs you when you open the Doc itself; its tab stays (Arugula #1680)", async ({ page }) => {
  const l = await openBoard(page);
  const r = await l.lead(LOOK, "for_you");
  const item = lookItem(r.tab);
  // The Inbox has it on every page, as the cloud does.
  await page.addInitScript((item) => ((window as unknown as { __inbox: unknown[] }).__inbox = [item]), item);
  await page.goto(`/p/${P}/docs/${LOOK.ref}`);
  await expect(page.locator(`[data-doc-page="${LOOK.ref}"]`)).toBeVisible();
  await expect.poll(() => l.posted).toContainEqual({ op: "seen", tab: r.tab });
  await expect(page.locator("[data-needs-list] [data-needs-count]")).toHaveText("");
  // Back on the board: the tab is where it was put, and nothing waits.
  await page.goto(`/p/${P}/boards/${B}`);
  await expect(tabs(page)).toHaveCount(2);
  await expect(tabs(page).nth(1).locator("[data-tab-dot]")).toHaveCount(0);
});

test("a Needs you row for a Doc put up for you lands on its board with its tab shown and its pane focused (Arugula #1882)", async ({ page }) => {
  const l = await openBoard(page);
  const r = await l.lead(LOOK, "for_you");
  await page.addInitScript((item) => ((window as unknown as { __inbox: unknown[] }).__inbox = [item]), lookItem(r.tab));
  // Away from the board: another Doc's page, with Needs you beside it.
  await page.goto(`/p/${P}/docs/pdc_0d0e`);
  await expect(page.locator('[data-doc-page="pdc_0d0e"]')).toBeVisible();
  // Folded to its line there: opened.
  await page.locator("[data-needs-list] [data-needs-unfold]").click();
  const row = page.locator(`[data-needs-list] [data-need-item="tab:${PLACE}:${r.tab}"]`);
  await row.locator("button[aria-expanded]").first().click();
  await row.getByRole("button", { name: /^Open/ }).click();
  await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
  await expect(tabs(page).nth(1)).toHaveAttribute("aria-selected", "true");
  const d = pane(page, "Launch plan");
  await expect(d).toBeVisible();
  await expect(d).toHaveAttribute("data-pane-focused", "");
  await expect.poll(() => l.posted).toContainEqual({ op: "seen", tab: r.tab });
  // The address names the tab no more: a reload shows the board's own.
  await expect.poll(() => page.evaluate(() => location.hash)).not.toContain("tab=");
});

test("a pane or tab the lead opens plays the news once, one you open never, nor with reduced motion (Arugula #1882)", async ({ page }) => {
  const l = await openBoard(page);
  // Each element the news played on, as it's put on.
  await page.evaluate(() => {
    const w = window as unknown as { __played: string[] };
    w.__played = [];
    new MutationObserver((ms) => {
      for (const m of ms) {
        const el = m.target as Element;
        if (el.hasAttribute("data-arrive")) w.__played.push(el.getAttribute("data-place-pane") ?? `tab ${el.getAttribute("data-tab")}`);
      }
    }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ["data-arrive"] });
  });
  const played = () => page.evaluate(() => (window as unknown as { __played: string[] }).__played);
  // Yours, from the fold: no news.
  await page.locator('[data-board-pr="fi_2868"] .k-row-line').click();
  await expect(pane(page, "#2868")).toHaveAttribute("data-pane-by", "you");
  await idle(page);
  // The lead's, beside: its pane plays, once.
  const beside = await l.lead(DOC);
  await expect(pane(page, "Design pass")).toBeVisible();
  await expect.poll(played).toEqual([beside.pane]);
  await expect(pane(page, "Design pass")).not.toHaveAttribute("data-arrive", { timeout: 2000 });
  // The lead's, in a tab for you: its chip plays.
  const fy = await l.lead({ kind: "run", ref: "run_deploy", title: "Run · deploy-preview" }, "for_you");
  await expect(tabs(page)).toHaveCount(2);
  await expect.poll(played).toEqual([beside.pane, `tab ${fy.tab}`]);
  // Looked at, and back: nothing plays again.
  await tabs(page).nth(1).click();
  await expect(pane(page, "Run · deploy-preview")).toBeVisible();
  await tabs(page).nth(0).click();
  await expect(pane(page, "Design pass")).toBeVisible();
  await page.waitForTimeout(300);
  expect(await played()).toEqual([beside.pane, `tab ${fy.tab}`]);
  expect(await page.locator("[data-arrive]").count()).toBe(0);
  // With reduced motion, the lead's next pane comes still.
  await page.emulateMedia({ reducedMotion: "reduce" });
  await idle(page);
  await l.lead(doc(2));
  await expect(pane(page, "Doc 2")).toBeVisible();
  await page.waitForTimeout(300);
  expect(await played()).toEqual([beside.pane, `tab ${fy.tab}`]);
});
