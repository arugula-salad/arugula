// A phone's Boards tab, initiatives first (Arugula #2117, B1), at 390×844
// and 844×390: it opens on the boards with a goal (a Plane epic's too), what
// needs you first, then the latest activity, each saying how many rows need
// you and the first, its ▸ at the row's end (Arugula #2292) folding its
// urgent rows open under it without leaving the list, its title opening it;
// the boards with no goal are one folded line with how many need you, Done
// another; a search lists every board as before. On a computer the list is
// as it was. On the app's frame fixture (app-frame-page.tsx), with the
// cloud's answers made up here. Run in Chrome (boards-phone.spec.ts) and WebKit (boards-phone.webkit.spec.ts).

import { expect, type Page, type TestInfo } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";

export const SIZES = [
  { name: "portrait", width: 390, height: 844 },
  { name: "landscape", width: 844, height: 390 },
] as const;
export type Size = (typeof SIZES)[number];

const P = "prj_aaaa0002";
const progress = (done: number, total: number) => ({ done, total, proven: 0, review: 0, doing: 0 });
const board = (id: string, title: string, goal: string, more: Record<string, unknown> = {}) => ({ id, project: P, title, goal, created_by: "acct_a", created_at: 1, updated_at: 1, done_note: "", closed_by: "", progress: progress(1, 4), ...more });

// Launch needs you, so it leads though Voice calls moved last; Billing follows a Plane epic, so it's an initiative with no goal.
const LAUNCH = board("brd_0b01", "Launch: engineering", "Ship 1.0 to the App Store and Play by Jan 15.", { updated_at: 30 });
const VOICE = board("brd_0b02", "Voice calls", "Talk to your chief of staff, hands free.", { updated_at: 50 });
const BILLING = board("brd_0b03", "Billing", "", { updated_at: 20, source: { provider: "plane", key: "ARUGU-88", url: "", connection: "ARUGU", left_out: 0, started: true } });
const PRODUCT = board("brd_0b04", "Product improvements", "", { updated_at: 10 });
const DOCS = board("brd_0b05", "Docs follow-ups", "", { updated_at: 5 });
const CHARACTERS = board("brd_0b06", "Characters", "Agents with a face.", { closed_at: 2, done_note: "Shipped." });
const BOARDS = [VOICE, PRODUCT, LAUNCH, DOCS, BILLING, CHARACTERS];

const row = (n: number, lane: string, more: Record<string, unknown> = {}) => ({ id: `row_${n}`, rev: 1, pointer: { kind: "issue", id: `iss_${n}` }, note: "", status: "none", lane, attachments: [], live: { state: "open", kind: "native", number: n, title: `Issue ${n}` }, created_at: 1, updated_at: 1, ...more });
const ask = { id: "ask_1", who: "acct_a", who_name: "Aaron", question: "Ship it?", raised: false, mine: true };
const ROWS: Record<string, unknown[]> = {
  [LAUNCH.id]: [row(943, "next", { marks: [{ kind: "blocked_by", number: 9 }] }), row(2042, "doing", { ask }), row(2051, "doing"), row(2060, "done")],
  [VOICE.id]: [row(2200, "next")],
  [PRODUCT.id]: [row(2113, "doing", { ask })],
};
const view = (b: (typeof BOARDS)[number]) => ({ board: b, zones: [{ id: "z_all", rev: 1, title: "All", kind: "lane", rows: ROWS[b.id] ?? [] }], groups: [], docs: [] });

/** The cloud's answers, then the app on the project's Boards. */
async function openBoards(page: Page) {
  await reset(page);
  await page.route(`**/api/projects/${P}/boards`, (r) => r.fulfill({ json: { project: P, boards: BOARDS } }));
  await page.route(`**/api/projects/${P}/boards/views`, (r) => r.fulfill({ json: BOARDS.filter((b) => !b.closed_at).map(view) }));
  await page.route(/\/api\/boards\/brd_[0-9a-f]+$/, (r) => {
    const b = BOARDS.find((x) => r.request().url().endsWith(x.id));
    return b ? r.fulfill({ json: view(b) }) : r.fulfill({ status: 404, json: { error: "no such board" } });
  });
  await page.route(new RegExp(`/api/projects/${P}/work\\?`), (r) => r.fulfill({ json: { project: P, items: [], next: null, total: 0, labels: [] } }));
  await page.route(`**/api/projects/${P}/sessions/by-card`, (r) => r.fulfill({ json: { project: P, groups: [] } }));
  await page.route(`**/api/projects/${P}/issue-home`, (r) => r.fulfill({ json: { project: P, name: "Arugula", home: "native", chosen: true, repos: [], native_issues: 3, both: false, labels: [], team: true } }));
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(new RegExp(`/p/${P}`), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${P}/boards`);
}

const sideways = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
const hooks = (page: Page, sel: string, attr: string) => page.locator(sel).evaluateAll((els, a) => els.map((e) => e.getAttribute(a)), attr);

export async function initiatives(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  await openBoards(page);
  const first = page.locator("[data-boards-initiatives]");
  await expect(first.locator(".list-group-title")).toHaveText("Initiatives");
  await expect(first.locator(".list-group-n")).toHaveText("3");
  // What needs you first, then the latest activity: Launch asks you; Voice calls moved after Billing.
  await expect.poll(() => hooks(page, "[data-boards-initiatives] [data-initiative]", "data-initiative")).toEqual([LAUNCH.id, VOICE.id, BILLING.id]);
  const launch = page.locator(`[data-initiative="${LAUNCH.id}"]`);
  await expect(launch.locator("[data-initiative-line]").first()).toHaveText(LAUNCH.goal);
  await expect(launch.locator("[data-initiative-says]")).toHaveText("1 needs you · 1 blocked · #2042 · Issue 2042");
  await expect(page.locator(`[data-initiative="${VOICE.id}"] [data-initiative-says]`)).toHaveText("quiet");
  // A board with nothing urgent has nothing to fold open.
  await expect(page.locator(`[data-initiative="${VOICE.id}"] [data-initiative-fold]`)).toHaveCount(0);
  // The boards with no goal and the closed ones: a folded line each, under the initiatives, before Done.
  const others = page.locator("[data-boards-others]");
  await expect(others.locator("[data-list-group-fold]")).toHaveText(/Other boards\s*1 needs you/);
  await expect(others.locator(".list-group-n")).toHaveText("2");
  await expect(others.locator("[data-board-item]")).toHaveCount(0);
  await expect(page.locator("[data-boards-done] .list-group-n")).toHaveText("1");
  await expect(page.locator("[data-boards-done] [data-board-item]")).toHaveCount(0);
  // Not on a board, All issues and Done stay, under the boards.
  await expect.poll(() => hooks(page, "[data-list-rows] > *", "data-boards-initiatives").then((h) => h[0])).toBe("");
  await expect(page.locator("[data-list-rows] [data-boards-all]")).toBeVisible();
  // No sort: initiatives keep their own order.
  await expect(page.locator("[data-list-sort], [data-list-sort-menu]")).toHaveCount(0);
  expect(await sideways(page)).toBeLessThanOrEqual(0);
  await page.screenshot({ path: info.outputPath(`boards-${size.name}.png`) });

  // Other boards unfolds in place, what needs you first.
  await others.locator("[data-list-group-fold]").click();
  await expect.poll(() => hooks(page, "[data-boards-others] [data-board-item]", "data-board-item")).toEqual([PRODUCT.id, DOCS.id]);
  await expect(page.locator(`[data-initiative="${PRODUCT.id}"] [data-initiative-says]`)).toHaveText("1 needs you · #2113 · Issue 2113");
}

export async function foldOpen(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  await openBoards(page);
  const launch = page.locator(`[data-initiative="${LAUNCH.id}"]`);
  const fold = launch.locator("[data-initiative-fold]");
  await expect(fold).toHaveAttribute("data-initiative-fold", "shut");
  // ▸ ends the row, a thumb's 44px, out of the title (Arugula #2292).
  const [row, at] = [await launch.boundingBox(), await fold.boundingBox()];
  expect(at!.width).toBeGreaterThanOrEqual(44);
  expect(at!.height).toBeGreaterThanOrEqual(44);
  expect(row!.x + row!.width - (at!.x + at!.width)).toBeLessThanOrEqual(24);
  await expect(launch.locator("[data-board-title] [data-initiative-fold]")).toHaveCount(0);
  // The row's centre, where a click on it lands, is the board's, in its title's column left of ▸, not ▸.
  const centre = await launch.evaluate((el) => {
    const r = el.getBoundingClientRect();
    const [x, y] = [r.x + r.width / 2, r.y + r.height / 2];
    const hit = document.elementFromPoint(x, y);
    return { fold: !!hit?.closest("[data-initiative-fold]"), row: el.contains(hit), leftOfFold: x < el.querySelector("[data-initiative-fold]")!.getBoundingClientRect().x };
  });
  expect(centre).toEqual({ fold: false, row: true, leftOfFold: true });
  // ▸ folds its urgent rows open under it, and stays on the list.
  await fold.click();
  await expect(fold).toHaveAttribute("data-initiative-fold", "open");
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards$`));
  await expect.poll(() => hooks(page, "[data-boards-initiatives] [data-initiative-row]", "data-initiative-need")).toEqual(["needs", "blocked", "doing"]);
  const rows = page.locator("[data-boards-initiatives] [data-initiative-row]");
  await expect(rows.nth(0)).toContainText("#2042 · Issue 2042");
  await expect(rows.nth(0)).toContainText("needs you");
  await expect(rows.nth(1)).toContainText("blocked");
  // They sit right under their board, before the next initiative.
  await expect.poll(() => hooks(page, "[data-boards-initiatives] [role=option]", "data-board-item").then((h) => h.map((x) => x ?? "row"))).toEqual([LAUNCH.id, "row", "row", "row", VOICE.id, BILLING.id]);
  // The initiatives' count is still the boards'.
  await expect(page.locator("[data-boards-initiatives] .list-group-n")).toHaveText("3");
  expect(await sideways(page)).toBeLessThanOrEqual(0);
  await page.screenshot({ path: info.outputPath(`boards-open-${size.name}.png`) });
  // ▾ folds them away again.
  await fold.click();
  await expect(page.locator("[data-initiative-row]")).toHaveCount(0);
  // An urgent row opens its issue.
  await fold.click();
  await rows.nth(0).click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/issues/iss_2042`));
  await page.goBack();
  // A tap on the board's title, its first letters too, opens it (Arugula #2292).
  const title = page.locator(`[data-initiative="${LAUNCH.id}"] [data-board-title]`);
  await expect(title).toBeVisible();
  await title.click({ position: { x: 4, y: 8 } });
  await expect(page.locator(`[data-board-page="${LAUNCH.id}"]`)).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/${LAUNCH.id}`));
}

export async function searching(page: Page, size: Size) {
  await page.setViewportSize(size);
  await openBoards(page);
  await expect(page.locator("[data-initiative]")).toHaveCount(3);
  // A search lists every board that matches, as the list always has.
  await page.getByLabel("Filter boards by title, epic key or goal").fill("o");
  await expect(page.locator("[data-boards-initiatives], [data-boards-others], [data-initiative]")).toHaveCount(0);
  await expect(page.locator(`[data-board-item="${DOCS.id}"]`)).toBeVisible();
  await expect(page.locator(`[data-board-item="${VOICE.id}"]`)).toBeVisible();
  await page.getByLabel("Filter boards by title, epic key or goal").fill("");
  await expect(page.locator("[data-initiative]")).toHaveCount(3);
}

/** A computer's Boards: no initiatives, the groups and sort as they were. */
export async function computer(page: Page) {
  await openBoards(page);
  await expect(page.locator(`[data-board-item="${LAUNCH.id}"]`)).toBeVisible();
  await expect(page.locator("[data-initiative], [data-boards-initiatives], [data-boards-others]")).toHaveCount(0);
  await expect(page.locator("[data-boards-plane]")).toBeVisible();
  await expect(page.locator("[data-list-sort]")).toBeVisible();
}
