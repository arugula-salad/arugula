// Needs you is one list everywhere (Arugula #1654): an ask on board A, an
// agent's prompt and a to-do show the same, with the same count and Open,
// on another board (B, where none of them is), on a Doc's page, in Chat's
// Activity and on Machines. On the app's frame fixture (app-frame-page.tsx),
// with the cloud's answers made up here.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const P = "prj_aaaa0002";
const A = "brd_0a0a";
const B = "brd_0b0b";
const DOC = "pdc_0d0c";
const QUESTION = "Truncate the middle, or hide the project?";

const board = (id: string, title: string) => ({ id, project: P, title, goal: "", created_by: "acct_a", created_at: 1, updated_at: 1, done_note: "", closed_by: "", progress: { done: 0, total: 1, proven: 0, review: 0, doing: 1 } });
const row = (id: string, number: number, more: Record<string, unknown> = {}) => ({ id, rev: 1, pointer: { kind: "issue", id: `iss_${number}` }, note: "", status: "none", lane: "doing", attachments: [], live: { state: "open", kind: "native", number, title: `Thing ${number}` }, created_at: 1, updated_at: 1, ...more });
const ask = { id: "ask_a", who: "acct_a", who_name: "Sam", question: QUESTION, why: "The crumb runs out of room at 900px.", options: ["Truncate middle", "Hide project"], recommend: "Truncate middle", asked_by: "claude@geek", raised: false, mine: true, can_answer: true, created_at: Date.now() - 7 * 60_000 };
const view = (id: string, title: string, rows: unknown[]) => ({ board: board(id, title), zones: [{ id: "lane_doing", rev: 1, title: "Doing", kind: "lane", rows }], groups: [], docs: [] });
const VIEWS: Record<string, unknown> = { [A]: view(A, "Launch", [row("row_a", 12, { ask })]), [B]: view(B, "Later", [row("row_b", 13)]) };

/** The three, as the project's Inbox lists them. */
const ITEMS = [
  { id: ask.id, kind: "board_ask", group: "decide", counts: true, for: "acct_a", title: QUESTION, from: { account: "acct_l" }, subject: { type: "board_row", id: "row_a", url: `/p/${P}/boards/${A}#row=row_a`, project: P, board: A }, answer: { via: "board_answer", options: ask.options }, since: Date.now() - 7 * 60_000 },
  { id: "geek.4:1", kind: "permission", group: "decide", counts: true, title: "Allow Bash: npm test", from: { agent: "claude@geek", machine: "geek" }, subject: { type: "pane", id: "geek.4", url: "/", project: P, machine: "geek", pane: "%4" }, since: Date.now() - 3 * 60_000 },
  { id: "prp_todo", kind: "todo", group: "decide", counts: true, title: "Rotate the CI deploy key", lines: ["Why: the key expired."], from: { agent: "claude@geek", machine: "geek" }, subject: { type: "proposal", id: "prp_todo", url: `/p/${P}/chat`, project: P, room: "room_staff", seq: 7 }, answer: { via: "todo", options: ["Done", "Can't"] }, since: Date.now() - 60_000 },
];

/** The app's frame with the cloud's answers: two boards, a Doc, and the Inbox's three. */
async function open(page: Page) {
  await reset(page);
  await page.addInitScript((items) => void ((window as unknown as { __inbox?: unknown[] }).__inbox ??= items), ITEMS);
  const json = (r: Route, body: unknown) => r.fulfill({ contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => json(r, { project: P, boards: r.request().url().includes(P) ? [board(A, "Launch"), board(B, "Later")] : [] }));
  await page.route(/\/api\/boards\/brd_[0-9a-f]+$/, (r) => json(r, VIEWS[r.request().url().split("/").pop()!]));
  await page.route(`**/api/projects/${P}/docs/${DOC}`, (r) =>
    json(r, { doc: { id: DOC, project: P, title: "Launch plan", author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: 1, updated_at: 1 }, sections: [{ id: "s1", heading: "Why", intent: "", body: "What the launch is for.", rev: 1 }], assets: [], writer: true, deleter: true, link: null }),
  );
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route((u) => u.pathname.startsWith("/p/"), (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
}

/** The list where `path` draws it: the same three, counted, each with Open. */
async function same(page: Page, path: string) {
  await page.goto(path);
  const list = page.locator("[data-needs-list]");
  await expect(list).toBeVisible({ timeout: 20_000 });
  await expect(list.locator("[data-needs-count]")).toHaveText("3");
  // A Doc's is one line, its count and what's first, until it's opened: the Doc is for reading.
  if (path.includes("/docs/")) {
    await expect(list).toHaveAttribute("data-needs-folded", "");
    await expect(list).toContainText(QUESTION);
    await expect(list.locator("[data-need-item]")).toHaveCount(0);
    await list.locator("[data-needs-unfold]").click();
  }
  for (const i of ITEMS) {
    const r = list.locator(`[data-need-item="${i.id}"]`);
    await expect(r).toContainText(i.title);
    await r.locator("button[aria-expanded]").first().click();
    await expect(r.getByRole("button", { name: /^Open/ })).toBeVisible();
  }
  // The ask in full: its why and its options, the board's own words.
  const a = list.locator(`[data-need-item="${ask.id}"]`);
  await a.locator("button[aria-expanded]").first().click();
  await expect(a).toContainText("The crumb runs out of room at 900px.");
  await expect(a.locator("[data-answer]")).toHaveCount(2);
  return list;
}

test("the same three, counted and each with Open, on board B, a Doc's page and Machines", async ({ page }, info) => {
  await open(page);
  // Board B has none of them: the list is the project's, none of it on this board.
  const onB = await same(page, `/p/${P}/boards/${B}`);
  await expect(onB.locator("[data-needs-here]")).toHaveCount(0);
  await page.screenshot({ path: info.outputPath("needs-board-b.png") });
  // Board A has its ask first, under On this board.
  const onA = await same(page, `/p/${P}/boards/${A}`);
  await expect(onA.locator("[data-needs-here]")).toHaveText("On this board");
  await same(page, `/p/${P}/docs/${DOC}`);
  await page.screenshot({ path: info.outputPath("needs-doc.png") });
  const machines = await same(page, `/p/${P}/machines`);
  await expect(machines.locator("[data-needs-here]")).toHaveText("On your machines");
  await page.screenshot({ path: info.outputPath("needs-machines.png") });
});
