// How the work sections fold by the window's width (One layout, P11,
// Arugula #2469): from 1200 px the rail, the list, the thing and its agent
// all show. From 900 to 1200, with ✦ the one in the agent column (Settings,
// a plain issue, a Doc nobody writes, the Inbox with nobody asking), ✦
// folds to its strip and the list stays; with anyone else in charge (a
// board's lead, a Doc's writer) the list folds. Under 900 it's one part at
// a time: the thing between the list's strip and the agent's, Esc the list
// alone, a row back to the thing, the agent's strip the agent over it all.
// A board's lanes follow the board's own width: four across, two, one. On
// the app's frame fixture (app-frame-page.tsx), with the cloud's answers
// made up here.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";
import { away, openApp } from "./stack-steps";

const P = "prj_aaaa0002";
const B = "brd_0c01";
const B2 = "brd_0c02";
const iss = (n: number) => `iss_${String(n).padStart(32, "0")}`;

test.use({ permissions: ["local-network-access"], viewport: { width: 1280, height: 800 } });

const issue = (n: number, title: string) => ({ id: iss(n), project: P, number: n, title, body: "", state: "open", close_reason: null, author: "acct_a", agent: null, labels: [], assignees: [], github: null, created_at: n, updated_at: n, closed_at: null });
const ISSUES = [issue(1, "Sidebar caret"), issue(2, "Crumb at 900px"), issue(3, "On no board")];
const row = (n: number, lane: string) => ({ id: `row_${n}`, rev: 1, pointer: { kind: "issue", id: iss(n) }, note: "", status: "none", lane, live: { state: "open", kind: "native", number: n, title: ISSUES[n - 1]!.title }, attachments: [], created_at: 1, updated_at: 1 });
const board = (id: string, title: string, updated: number) => ({ id, project: P, title, goal: "", created_by: "acct_a", created_at: 1, updated_at: updated, done_note: "", closed_by: "", progress: { done: 0, total: 2, proven: 0, review: 0, doing: 0 } });
const lanes = (rows: ReturnType<typeof row>[]) => ["next", "doing", "review", "done"].map((l) => ({ id: `lane_${l}`, rev: 1, title: l, kind: "lane", rows: rows.filter((r) => r.lane === l) }));
const VIEW = { board: board(B, "Product improvements", 2), zones: lanes([row(1, "doing"), row(2, "doing")]), groups: [], docs: [] };
const QUIET = { board: board(B2, "Quiet board", 1), zones: lanes([]), groups: [], docs: [] };
const WRITER = { machine: "m_dust", machine_name: "dust", session: "docs-agent" };
const doc = (id: string, title: string, at: number, agent: unknown = null) => ({ id, project: P, title, author: "acct_a", agent, sections: 1, written: 1, rev: 1, created_at: at, updated_at: at });
const DOCS = [doc("pdc_0001", "Old plan", 1), doc("pdc_0002", "Launch plan", 9), doc("pdc_0003", "Written plan", 5, WRITER)];

async function open(page: Page, path: string) {
  await reset(page);
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => r.fulfill({ json: { project: P, boards: r.request().url().includes(P) ? [VIEW.board, QUIET.board] : [] } }));
  await page.route(`**/api/projects/${P}/boards/views`, (r) => r.fulfill({ json: [VIEW, QUIET] }));
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: VIEW }));
  await page.route(`**/api/boards/${B2}`, (r) => r.fulfill({ json: QUIET }));
  await page.route(new RegExp(`/api/projects/${P}/issues\\?`), (r) => r.fulfill({ json: { project: P, issues: ISSUES, more: false } }));
  await page.route(/\/api\/issues\/iss_[0-9]+$/, (r) => r.fulfill({ json: ISSUES.find((i) => r.request().url().endsWith(i.id)) }));
  await page.route(/\/api\/issues\/iss_[0-9]+\/events$/, (r) => r.fulfill({ json: { events: [] } }));
  await page.route(new RegExp(`/api/projects/${P}/docs$`), (r) => r.fulfill({ json: { project: P, docs: DOCS, writer: true } }));
  for (const d of DOCS) await page.route(new RegExp(`/api/projects/${P}/docs/${d.id}$`), (r) => r.fulfill({ json: { doc: d, sections: [{ id: "s1", heading: "Why", intent: "", body: "What came first.", rev: 1 }], assets: [], writer: true, deleter: true, link: null } }));
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(/\/(p|settings)\//, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(path);
}

const frame = (page: Page) => page.locator("[data-work-frame]");
const column = (page: Page) => page.locator("[data-agent-column]");
const thing = (page: Page) => page.locator("[data-work-frame] > .k-work-thing");
const box = async (page: Page, sel: string) => (await page.locator(sel).first().boundingBox())!;
/** How many lanes go across the board. */
const across = (page: Page) => page.locator(".board-lanes").evaluate((l) => getComputedStyle(l).gridTemplateColumns.split(" ").length);

async function at(page: Page, width: number) {
  await page.setViewportSize({ width, height: 800 });
  await expect(frame(page)).toHaveAttribute("data-fold", width >= 1200 ? "four" : width >= 900 ? "mid" : "one");
}

test("a board, its lead in charge: all four from 1200, the list folds at 1100 and 1000, one part at a time at 860; the lanes four across, then two, then one", async ({ page }, info) => {
  await open(page, `/p/${P}/boards/${B}`);
  await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
  await at(page, 1280);
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(column(page)).not.toHaveAttribute("data-agent-fold", /./);
  expect(Math.round((await box(page, "[data-agent-column]")).width)).toBe(360);
  expect(await across(page)).toBe(2);
  // `↵` folds the list: the board takes its width, four across.
  await page.evaluate(() => (window as unknown as { __arugulaListFold: { fold: () => void } }).__arugulaListFold.fold());
  await expect.poll(() => across(page)).toBe(4);
  await page.screenshot({ path: info.outputPath("board-1280-folded.png") });
  await page.evaluate(() => (window as unknown as { __arugulaListFold: { open: () => void } }).__arugulaListFold.open());

  for (const w of [1100, 1000]) {
    await at(page, w);
    // Its lead is in charge: the list folds, the column stays.
    await expect(frame(page)).toHaveAttribute("data-list", "folded");
    await expect(page.locator("[data-work-strip]")).toBeVisible();
    await expect(column(page)).not.toHaveAttribute("data-agent-fold", /./);
    expect(Math.round((await box(page, "[data-agent-column]")).width)).toBe(360);
    await page.screenshot({ path: info.outputPath(`board-${w}.png`) });
  }
  expect(await across(page)).toBe(1);
  await at(page, 1100);
  expect(await across(page)).toBe(2);

  await at(page, 860);
  // The thing, between the list's strip and the agent's.
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
  const [s, t, c] = [await box(page, "[data-work-strip]"), await box(page, ".board-desk-main"), await box(page, "[data-agent-strip]")];
  expect(s.x + s.width).toBeLessThanOrEqual(t.x);
  expect(t.x + t.width).toBeLessThanOrEqual(c.x);
  expect(c.width).toBeLessThanOrEqual(40);
  expect(await across(page)).toBe(2);
  await page.screenshot({ path: info.outputPath("board-860.png") });
  // Esc: the list alone.
  await away(page);
  await page.keyboard.press("Escape");
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(thing(page)).toBeHidden();
  await expect(column(page)).toBeHidden();
  await page.screenshot({ path: info.outputPath("board-860-list.png") });
  // A row: that board, in the list's place.
  await page.locator(`[data-work-row="${B2}"] .k-row-line`).click();
  await expect(page).toHaveURL(new RegExp(`/boards/${B2}`));
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await expect(page.locator(`[data-board-desk="${B2}"]`)).toBeVisible();
  // The agent's strip: its lead the one part, the frame's width, and Esc back to the board.
  await page.locator("[data-agent-strip-open]").click();
  await expect(column(page)).toHaveAttribute("data-agent-fold", "fly");
  await expect(page.locator(".board-desk-main")).toBeHidden();
  await expect(page.locator("[data-work-list]")).toBeHidden();
  expect((await box(page, "[data-agent-fly]")).width).toBeGreaterThan((await box(page, "[data-work-frame]")).width - 30);
  await page.screenshot({ path: info.outputPath("board-860-agent.png") });
  await page.keyboard.press("Escape");
  await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
  // Wider again, all four.
  await at(page, 1280);
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(column(page)).not.toHaveAttribute("data-agent-fold", /./);
});

test("a Doc nobody writes: at 1100 and 1000 ✦ folds to its strip and the list stays; the strip opens ✦ over the Doc, and Esc or a click outside folds it", async ({ page }, info) => {
  await open(page, `/p/${P}/docs/pdc_0002`);
  await expect(page.locator(".doc-title")).toContainText("Launch plan");
  await at(page, 1280);
  await expect(column(page)).toHaveAttribute("data-agent-charge", "chief");
  await expect(column(page)).not.toHaveAttribute("data-agent-fold", /./);
  for (const w of [1100, 1000]) {
    await at(page, w);
    await expect(frame(page)).toHaveAttribute("data-list", "open");
    await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
    expect((await box(page, "[data-agent-column]")).width).toBeLessThanOrEqual(40);
    await page.screenshot({ path: info.outputPath(`doc-${w}.png`) });
  }
  // ✦ over the Doc, at the column's width, its strip filling it.
  await page.locator("[data-agent-strip-chief]").click();
  await expect(column(page)).toHaveAttribute("data-agent-fold", "fly");
  await expect(page.locator("[data-agent-fly] [data-chief-strip]")).toHaveAttribute("data-chief-strip", "fill");
  const [fly, t] = [await box(page, "[data-agent-fly]"), await box(page, "[data-work-frame] > .k-work-thing")];
  expect(Math.round(fly.width)).toBe(360);
  expect(Math.abs(fly.y - t.y)).toBeLessThan(2);
  expect(Math.abs(fly.y + fly.height - (t.y + t.height))).toBeLessThan(2);
  await expect(page.locator("[data-agent-fly] [data-kit=panel]")).toBeFocused();
  await page.screenshot({ path: info.outputPath("doc-1000-chief.png") });
  await page.keyboard.press("Escape");
  await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
  await page.locator("[data-agent-strip-chief]").click();
  await expect(column(page)).toHaveAttribute("data-agent-fold", "fly");
  await page.locator(".doc-title").click({ position: { x: 8, y: 8 } });
  await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
  // `s` opens it too.
  await away(page);
  await page.keyboard.press("s");
  await expect(column(page)).toHaveAttribute("data-agent-fold", "fly");
});

test("a Doc its writer writes: at 1100 the list folds and the writer's column stays; opened, the list goes over the Doc", async ({ page }, info) => {
  await open(page, `/p/${P}/docs/pdc_0003`);
  await expect(page.locator(".doc-title")).toContainText("Written plan");
  await at(page, 1100);
  await expect(column(page)).toHaveAttribute("data-agent-charge", "agent:m_dust:docs-agent");
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await expect(column(page)).not.toHaveAttribute("data-agent-fold", /./);
  // Esc opens the list over the Doc, which keeps its width; a click on the Doc folds it again.
  const wide = (await box(page, "[data-doc-page] > [data-work]")).width;
  await away(page);
  await page.keyboard.press("Escape");
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(frame(page)).toHaveAttribute("data-list-fly", "");
  const [l, d, t] = [await box(page, "[data-work-list]"), await box(page, "[data-doc-page] > [data-work]"), await box(page, "[data-work-frame] > .k-work-thing")];
  expect(Math.abs(d.width - wide)).toBeLessThan(2);
  expect(l.x + l.width).toBeGreaterThan(d.x);
  expect(Math.abs(l.y - t.y)).toBeLessThan(2);
  expect(Math.abs(l.y + l.height - (t.y + t.height))).toBeLessThan(2);
  await page.screenshot({ path: info.outputPath("doc-writer-1100-list.png") });
  await page.locator(".doc-title").click();
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  // A row, from over the Doc: that Doc, the list folded.
  await page.locator("[data-work-strip]").click();
  await expect(frame(page)).toHaveAttribute("data-list-fly", "");
  await page.locator('[data-work-row="pdc_0002"] .k-row-line').click();
  await expect(page.locator(".doc-title")).toContainText("Launch plan");
  // Nobody writes that one: ✦ folds and the list stays, beside it.
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(frame(page)).not.toHaveAttribute("data-list-fly", /.?/);
  await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
});

test("Settings: all four at 1280, ✦ folds at 1100 and 1000 with the sections kept, one part at a time at 860", async ({ page }, info) => {
  await open(page, `/settings/project/${P}`);
  await expect(page.locator(`[data-project-settings="${P}"]`)).toBeVisible();
  await at(page, 1280);
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(column(page)).not.toHaveAttribute("data-agent-fold", /./);
  for (const w of [1100, 1000]) {
    await at(page, w);
    await expect(frame(page)).toHaveAttribute("data-list", "open");
    await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
  }
  await page.screenshot({ path: info.outputPath("settings-1000.png") });
  await at(page, 860);
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
  await expect(thing(page)).toBeVisible();
  await page.screenshot({ path: info.outputPath("settings-860.png") });
  await away(page);
  await page.keyboard.press("Escape");
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(thing(page)).toBeHidden();
  const first = page.locator("[data-work-list-of=settings] [data-work-row]").nth(1);
  const key = await first.getAttribute("data-work-row");
  await first.locator(".k-row-line").click();
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await expect(page).toHaveURL(new RegExp(`/${key}`));
  // ✦, the one part.
  await page.locator("[data-agent-strip-chief]").click();
  await expect(column(page)).toHaveAttribute("data-agent-fold", "fly");
  await expect(thing(page)).toBeHidden();
  expect((await box(page, "[data-agent-fly]")).width).toBeGreaterThan((await box(page, "[data-work-frame]")).width - 30);
  await page.screenshot({ path: info.outputPath("settings-860-chief.png") });
  await page.keyboard.press("Escape");
  await expect(thing(page)).toBeVisible();
});

test("the Inbox, nobody asking: ✦ folds at 1100 and 1000 with the asks kept, one part at a time at 860", async ({ page }, info) => {
  const now = Date.now();
  await page.addInitScript((items) => void ((window as unknown as { __inbox: unknown }).__inbox = items), [
    { id: "prp_1", kind: "approval", group: "decide", counts: true, title: "Start a worker on #12?", from: {}, subject: { type: "proposal", id: "prp_1", url: `/p/${P}/boards`, project: P }, since: now - 60_000, answer: { via: "card", options: ["Start", "Not now"] } },
    { id: "room:dm_1", kind: "dm", group: "chat", counts: true, title: "Jo", from: {}, subject: { type: "room", id: "room:dm_1", url: "/chat" }, since: now - 60_000, snippet: "lunch?" },
  ]);
  await openApp(page, `/p/${P}`);
  await page.locator("[data-rail] [data-open-inbox]").click();
  await expect(page.locator("[data-platform-inbox]")).toBeVisible();
  await at(page, 1280);
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(column(page)).not.toHaveAttribute("data-agent-fold", /./);
  for (const w of [1100, 1000]) {
    await at(page, w);
    await expect(frame(page)).toHaveAttribute("data-list", "open");
    await expect(column(page)).toHaveAttribute("data-agent-fold", "strip");
  }
  await page.screenshot({ path: info.outputPath("inbox-1000.png") });
  await at(page, 860);
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await expect(page.locator("[data-platform-inbox]")).toBeVisible();
  await page.screenshot({ path: info.outputPath("inbox-860.png") });
  await away(page);
  await page.keyboard.press("Escape");
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(page.locator("[data-platform-inbox]")).toBeHidden();
});
