// The zoom ladder (One layout, P7, Arugula #2468): in a work section the
// list, the thing, its agent and the agent's pane are one ladder. `↵` on a
// row of the list opens it in the thing and folds the list; `↵` on a card's
// or a Doc's thing goes to its agent; Esc steps back out one at a time, the
// list's last to the place before. `j` `k` walk the list, `[` `]` step to
// the siblings and `n` to the next that wants you, the fold kept. A keybar
// at the frame's foot shows the keys for where focus is. On the app's frame
// fixture (app-frame-page.tsx), with the cloud's answers made up here, as
// work-list.spec's.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";

const P = "prj_aaaa0002";
const B = "brd_0c01";
const B2 = "brd_0c02";
const iss = (n: number) => `iss_${String(n).padStart(32, "0")}`;

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const issue = (n: number, title: string) => ({ id: iss(n), project: P, number: n, title, body: "", state: "open", close_reason: null, author: "acct_a", agent: null, labels: [], assignees: [], github: null, created_at: n, updated_at: n, closed_at: null });
const ISSUES = [issue(1, "Sidebar caret"), issue(2, "Crumb at 900px"), issue(3, "Rail icons")];

const row = (n: number, lane: string, more: Record<string, unknown> = {}) => ({
  id: `row_${n}`,
  rev: 1,
  pointer: { kind: "issue", id: iss(n) },
  note: "",
  status: "none",
  lane,
  live: { state: "open", kind: "native", number: n, title: ISSUES[n - 1]!.title },
  attachments: [],
  created_at: 1,
  updated_at: 1,
  ...more,
});
const ask = { id: "ask_2", who: "acct_a", who_name: "you", question: "Truncate or hide?", options: ["Truncate", "Hide"], asked_by: "claude@geek", raised: false, mine: true, can_answer: true, created_at: Date.now() - 60_000 };
const board = (id: string, title: string, updated: number) => ({ id, project: P, title, goal: "", created_by: "acct_a", created_at: 1, updated_at: updated, done_note: "", closed_by: "", progress: { done: 0, total: 3, proven: 0, review: 0, doing: 0 } });
// The list beside a card: #2 asks you, so it's first; then #1 and #3.
const VIEW = {
  board: board(B, "Product improvements", 1),
  zones: [{ id: "lane_doing", rev: 1, title: "Doing", kind: "lane", rows: [row(1, "doing"), row(2, "doing", { ask }), row(3, "doing")] }],
  groups: [],
  docs: [],
};
const QUIET = { board: board(B2, "Quiet board", 9), zones: [], groups: [], docs: [] };

async function open(page: Page, path: string) {
  await reset(page);
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => r.fulfill({ json: { project: P, boards: r.request().url().includes(P) ? [VIEW.board, QUIET.board] : [] } }));
  await page.route(`**/api/projects/${P}/boards/views`, (r) => r.fulfill({ json: [VIEW, QUIET] }));
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: VIEW }));
  await page.route(`**/api/boards/${B2}`, (r) => r.fulfill({ json: QUIET }));
  await page.route(new RegExp(`/api/projects/${P}/issues\\?`), (r) => r.fulfill({ json: { project: P, issues: ISSUES, more: false } }));
  await page.route(/\/api\/issues\/iss_[0-9]+$/, (r) => r.fulfill({ json: ISSUES.find((i) => r.request().url().endsWith(i.id)) }));
  await page.route(/\/api\/issues\/iss_[0-9]+\/events$/, (r) => r.fulfill({ json: { events: [] } }));
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(new RegExp(`/p/${P}`), (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(path);
}

const frame = (page: Page) => page.locator("[data-work-frame]").first();
const list = (page: Page) => page.locator("[data-work-list]");
const line = (page: Page, key: string) => list(page).locator(`[data-work-row="${key}"] > .k-row-line`);
const thing = (page: Page) => frame(page).locator(":scope > .k-work-thing");
const keybar = (page: Page) => frame(page).locator(":scope > [data-keybar]");
const chips = (page: Page) => keybar(page).locator("[data-chip]");

test("a card: Esc to the list, j k along it, ↵ opens and folds, ↵ to the agent, then Esc a step at a time and back a place", async ({ page }, info) => {
  await open(page, `/p/${P}/issues/${iss(1)}`);
  await expect(line(page, iss(1))).toHaveAttribute("aria-current", "page");
  // In the thing, Esc goes up to the list: the open card's row.
  await page.locator("[data-issue-title]").click();
  await expect(chips(page)).toContainText(["agent", "siblings", "next need", "back"]);
  await page.keyboard.press("Escape");
  await expect(line(page, iss(1))).toBeFocused();
  await expect(chips(page)).toContainText(["open", "move", "back"]);
  await page.screenshot({ path: info.outputPath("list-keybar-1440.png") });
  // j k walk the list (the board's own j doesn't take them).
  await page.keyboard.press("j");
  await expect(line(page, iss(3))).toBeFocused();
  await page.keyboard.press("k");
  await page.keyboard.press("k");
  await expect(line(page, iss(2))).toBeFocused();
  // ↵: that card in the thing, the list folded to its strip, focus on the card.
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-issue-title]")).toContainText("Crumb at 900px");
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await expect(thing(page)).toBeFocused();
  await page.screenshot({ path: info.outputPath("card-zoomed-1440.png") });
  // ↵ on the card: its agent.
  await page.keyboard.press("Enter");
  await expect(frame(page).locator("[data-agent-column] [data-kit=panel]")).toBeFocused();
  // At the agent: f full screen, and back; not the thing's keys.
  await expect(keybar(page).locator(`[data-chip="panel-floor"]`)).toContainText("full screen");
  await expect(keybar(page).locator(`[data-chip="work.out"]`)).toBeVisible();
  await expect(keybar(page).locator(`[data-chip="work.next"]`)).toHaveCount(0);
  // f: the agent over the whole page, the pane layer; Esc: back to the agent in its column.
  await page.keyboard.press("f");
  await expect(frame(page).locator("[data-panel-floor]")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(frame(page).locator("[data-panel-floor]")).toHaveCount(0);
  await expect(frame(page).locator("[data-agent-column] [data-kit=panel]")).toBeFocused();
  // Esc: the card again; Esc: the list open again, on the open card's row.
  await page.keyboard.press("Escape");
  await expect(thing(page)).toBeFocused();
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await page.keyboard.press("Escape");
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(line(page, iss(2))).toBeFocused();
  // From the list, Esc is the back stack's: the card before.
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-issue-title]")).toContainText("Sidebar caret");
});

test("a click on a row keeps the list; ↵ on the open one only folds it", async ({ page }) => {
  await open(page, `/p/${P}/issues/${iss(1)}`);
  await line(page, iss(3)).click();
  await expect(page.locator("[data-issue-title]")).toContainText("Rail icons");
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await line(page, iss(3)).focus();
  await page.keyboard.press("Enter");
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await expect(thing(page)).toBeFocused();
  await expect(page).toHaveURL(new RegExp(`/issues/${iss(3)}`));
});

test("[ ] step to the siblings and n to the next that wants you, the list kept folded; typed in a field they're letters", async ({ page }) => {
  await open(page, `/p/${P}/issues/${iss(1)}`);
  await line(page, iss(1)).focus();
  await page.keyboard.press("Enter");
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  // The list's order: #2 (asks you), #1, #3.
  await page.keyboard.press("]");
  await expect(page.locator("[data-issue-title]")).toContainText("Rail icons");
  await page.keyboard.press("]");
  await expect(page.locator("[data-issue-title]")).toContainText("Rail icons");
  await page.keyboard.press("[");
  await expect(page.locator("[data-issue-title]")).toContainText("Sidebar caret");
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await page.keyboard.press("n");
  await expect(page.locator("[data-issue-title]")).toContainText("Crumb at 900px");
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  // On the one that asks, there's no other: n does nothing, and the keybar doesn't offer it.
  await thing(page).focus();
  await expect(chips(page)).not.toContainText(["next need"]);
  await page.keyboard.press("n");
  await expect(page.locator("[data-issue-title]")).toContainText("Crumb at 900px");
  // In the agent's composer, ] and n are typed.
  const box = frame(page).locator("[data-agent-column] textarea").first();
  if (await box.count()) {
    await box.click();
    await page.keyboard.type("n]");
    await expect(box).toHaveValue(/n\]$/);
    await expect(page.locator("[data-issue-title]")).toContainText("Crumb at 900px");
  }
});

test("a board: j to a tile, Esc to the boards list, ↵ opens the board with the list folded, ] the next board", async ({ page }, info) => {
  await open(page, `/p/${P}/boards/${B}`);
  await expect(page.locator("[data-board-page]")).toBeVisible();
  await expect(page.locator("[data-board-row]").first()).toBeVisible();
  await page.locator("body").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("j");
  await expect(page.locator("[data-board-row]").first()).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(line(page, B)).toBeFocused();
  await page.keyboard.press("j");
  await expect(line(page, B2)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.locator(`[data-board-page="${B2}"]`)).toBeVisible();
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await page.keyboard.press("[");
  await expect(page.locator(`[data-board-page="${B}"]`)).toBeVisible();
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await page.screenshot({ path: info.outputPath("board-zoomed-1440.png") });
  // Esc from the board opens its list again.
  await page.keyboard.press("Escape");
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(line(page, B)).toBeFocused();
  // The list's j is its own only while focus is in it: on the board, j is the board's again.
  await page.locator("[data-board-row]").first().focus();
  await page.keyboard.press("j");
  await expect(page.locator("[data-board-row]").nth(1)).toBeFocused();
  await expect(line(page, B)).not.toBeFocused();
});

test("the keybar sits at the frame's foot, under the list, the thing and the agent; a phone has none", async ({ page }) => {
  await open(page, `/p/${P}/issues/${iss(1)}`);
  const bar = (await keybar(page).boundingBox())!;
  for (const part of [list(page), thing(page), frame(page).locator(":scope > [data-agent-column]")]) {
    const b = (await part.boundingBox())!;
    expect(b.y + b.height).toBeLessThanOrEqual(bar.y + 1);
  }
  expect(bar.y + bar.height).toBeLessThanOrEqual(900);
  await expect(keybar(page).locator("[data-chip]").first()).toBeVisible();
  await page.setViewportSize({ width: 390, height: 800 });
  await expect(keybar(page)).toHaveCount(0);
});

const doc = (id: string, title: string, at: number) => ({ id, project: P, title, author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: at, updated_at: at });
const DOCS = [doc("pdc_0001", "Old plan", 1), doc("pdc_0002", "Launch plan", 9), doc("pdc_0003", "Layout notes", 5)];

/** A Doc's page, on the Docs' fixture (move-to-project-page.tsx, as work-list.spec's). */
async function openDoc(page: Page, path: string) {
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  await page.route(/\/api\/projects$/, (r) => json(r, { me: { account: "acct_a", login: "sam", name: "Sam" }, projects: [{ id: P, name: "Site", owner: { kind: "personal" }, team: null }], hosted: false }));
  await page.route(/\/api\/projects\/[^/]+\/docs$/, (r) => json(r, { project: P, docs: DOCS, writer: true }));
  await page.route(/\/api\/projects\/[^/]+\/docs\/(pdc_[0-9a-f]+)$/, (r) => {
    const d = DOCS.find((x) => r.request().url().endsWith(x.id));
    return d ? json(r, { doc: d, sections: [{ id: "s1", heading: "Why", intent: "", body: `What ${d.title} is for.`, rev: 1 }], assets: [], writer: true, deleter: true, link: null }) : json(r, { error: "not here" }, 404);
  });
  const body = await fixturePage("./move-to-project-page.tsx");
  await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(path);
}

test("a Doc: Esc to the Docs, ↵ opens one with the list folded, [ ] along the Docs, Esc back to the list", async ({ page }, info) => {
  await openDoc(page, `/p/${P}/docs/pdc_0003`);
  await expect(page.locator('[data-doc-page="pdc_0003"]')).toBeVisible();
  // The Docs, newest first: Launch plan, Layout notes, Old plan.
  await page.locator('[data-doc-page="pdc_0003"]').getByText("What Layout notes is for.").click();
  await page.keyboard.press("Escape");
  await expect(line(page, "pdc_0003")).toBeFocused();
  await page.keyboard.press("k");
  await page.keyboard.press("Enter");
  await expect(page.locator('[data-doc-page="pdc_0002"]')).toBeVisible();
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await page.keyboard.press("]");
  await expect(page.locator('[data-doc-page="pdc_0003"]')).toBeVisible();
  await page.keyboard.press("]");
  await expect(page.locator('[data-doc-page="pdc_0001"]')).toBeVisible();
  await expect(frame(page)).toHaveAttribute("data-list", "folded");
  await page.screenshot({ path: info.outputPath("doc-zoomed-1440.png") });
  await page.keyboard.press("Escape");
  await expect(frame(page)).toHaveAttribute("data-list", "open");
  await expect(line(page, "pdc_0001")).toBeFocused();
});

/** A Doc's page on the app's frame (app-frame-page.tsx), as cloud's page draws it: the agent column beside it. */
async function openAppDoc(page: Page, id: string) {
  await page.route(new RegExp(`/api/projects/${P}/docs$`), (r) => r.fulfill({ json: { project: P, docs: DOCS, writer: true } }));
  await page.route(new RegExp(`/api/projects/${P}/docs/(pdc_[0-9a-f]+)$`), (r) => {
    const d = DOCS.find((x) => r.request().url().endsWith(x.id))!;
    return r.fulfill({ json: { doc: d, sections: [{ id: "s1", heading: "Why", intent: "", body: `What ${d.title} is for.`, rev: 1 }], assets: [], writer: true, deleter: true, link: null } });
  });
  await open(page, `/p/${P}/docs/${id}`);
}

test("a Doc: ↵ on the Doc goes to its agent and Esc comes back; ↵ typed in its title is the field's", async ({ page }) => {
  await openAppDoc(page, "pdc_0002");
  await expect(page.locator('[data-doc-page="pdc_0002"]')).toBeVisible();
  await page.getByText("What Launch plan is for.").click();
  await expect(thing(page)).toBeFocused();
  await page.keyboard.press("Enter");
  const panel = frame(page).locator("[data-agent-column] [data-kit=panel]");
  await expect(panel).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(thing(page)).toBeFocused();
  // Renaming: ↵ saves the title, and focus never goes to the agent.
  const edit = page.locator("[data-doc-title-edit]");
  if (await edit.count()) {
    await edit.click();
    await expect(page.locator("[data-doc-title-input]")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(panel).not.toBeFocused();
  }
});
