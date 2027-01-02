// The work sections' list (One layout, P1, P2, P9, Arugula #2467): beside a
// board the project's open boards, beside a card its board's cards, beside
// a Doc the project's Docs and beside a plain issue the project's open
// issues, the open one selected and the ones that want you first. The list
// folds to a strip (#2468's `↵` and #2469's widths fold it, width-folds.spec;
// here the spec's hook does), and a click on the strip or Esc opens it again. On the app's
// frame fixture (app-frame-page.tsx), with the cloud's answers made up here.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";

const P = "prj_aaaa0002";
const B = "brd_0c01";
const B2 = "brd_0c02";
const iss = (n: number) => `iss_${String(n).padStart(32, "0")}`;

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const issue = (n: number, title: string) => ({ id: iss(n), project: P, number: n, title, body: "", state: "open", close_reason: null, author: "acct_a", agent: null, labels: [], assignees: [], github: null, created_at: n, updated_at: n, closed_at: null });
const ISSUES = [issue(1, "Sidebar caret"), issue(2, "Crumb at 900px"), issue(3, "On no board")];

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
const board = (id: string, title: string, updated: number) => ({ id, project: P, title, goal: "", created_by: "acct_a", created_at: 1, updated_at: updated, done_note: "", closed_by: "", progress: { done: 0, total: 2, proven: 0, review: 0, doing: 0 } });
const VIEW = {
  board: board(B, "Product improvements", 1),
  // #1 first on the board; #2 asks you, so it's first in the list.
  zones: [{ id: "lane_doing", rev: 1, title: "Doing", kind: "lane", rows: [row(1, "doing"), row(2, "doing", { ask })] }],
  groups: [],
  docs: [],
};
const QUIET = { board: board(B2, "Quiet board", 9), zones: [], groups: [], docs: [] };
const doc = (id: string, title: string, at: number, layout?: string) => ({ id, project: P, title, author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: at, updated_at: at, ...(layout ? { layout } : {}) });
const DOCS = [doc("pdc_0001", "Old plan", 1), doc("pdc_0002", "Launch plan", 9), doc("pdc_0003", "Layout prototype", 5, "prototype")];
const PROTO_ORIGIN = "http://proto.work-list.test";
/** A prototype Doc's one section: its line, then the frame that fills the page. */
const PROTO = "A timer that counts down.\n\n```prototype Timer\n<p>3:00</p>\n```";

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

const list = (page: Page) => page.locator("[data-work-list]");
const rows = (page: Page) => list(page).locator("[data-work-row]");

test("beside a card, its board's cards: the one that asks you first, the open one selected, and a click walks to the next", async ({ page }, info) => {
  await open(page, `/p/${P}/issues/${iss(1)}`);
  await expect(page.locator("[data-work-frame][data-card-place]")).toBeVisible();
  await expect(list(page)).toHaveAttribute("aria-label", "Product improvements");
  await expect(rows(page)).toHaveCount(2);
  await expect(rows(page).nth(0)).toHaveAttribute("data-work-row", iss(2));
  await expect(rows(page).nth(0)).toHaveAttribute("data-work-need", "true");
  await expect(rows(page).nth(0)).toHaveClass(/is-need/);
  await expect(rows(page).nth(1)).toHaveClass(/is-selected/);
  // The list sits left of the card.
  const l = (await list(page).boundingBox())!;
  const c = (await page.locator("[data-card-place] > [data-work]").boundingBox())!;
  expect(l.x + l.width).toBeLessThanOrEqual(c.x);
  await page.screenshot({ path: info.outputPath("card-list-1440.png") });
  await rows(page).nth(0).locator(".k-row-line").click();
  await expect(page.locator("[data-issue-title]")).toContainText("Crumb at 900px");
  await expect(list(page).locator(`[data-work-row="${iss(2)}"]`)).toHaveClass(/is-selected/);
});

test("beside a plain issue, the project's open issues", async ({ page }) => {
  await open(page, `/p/${P}/issues/${iss(3)}`);
  await expect(page.locator("[data-work-frame].issue-place:not([data-card-place])")).toBeVisible();
  await expect(list(page)).toHaveAttribute("aria-label", "Open issues");
  await expect(rows(page)).toHaveCount(3);
  await expect(list(page).locator(`[data-work-row="${iss(3)}"]`)).toHaveClass(/is-selected/);
  await list(page).locator("[data-work-list-all]").click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/issues$`));
});

test("beside a board, the project's open boards, the one with a row that wants you first", async ({ page }) => {
  await open(page, `/p/${P}/boards/${B2}`);
  await expect(page.locator("[data-work-frame] [data-board-page]")).toBeVisible();
  await expect(list(page)).toHaveAttribute("aria-label", "Boards");
  await expect(rows(page).nth(0)).toHaveAttribute("data-work-row", B);
  await expect(rows(page).nth(0)).toContainText("1 needs you");
  await expect(list(page).locator(`[data-work-row="${B2}"]`)).toHaveClass(/is-selected/);
});

/** A Doc's page, on the Docs' fixture (move-to-project-page.tsx, as docs-place.spec's): the app-frame fixture draws no Docs. */
async function openDoc(page: Page, path: string) {
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  // Where a prototype runs: a stand-in origin, an empty page (the frame's box is what's measured).
  await page.route(/\/api\/projects$/, (r) =>
    r.fulfill({ contentType: "application/json", headers: { "x-arugula-proto": PROTO_ORIGIN }, body: JSON.stringify({ me: { account: "acct_a", login: "sam", name: "Sam" }, projects: [{ id: P, name: "Site", owner: { kind: "personal" }, team: null }], hosted: false }) }),
  );
  await page.route(`${PROTO_ORIGIN}/**`, (r) => r.fulfill({ contentType: "text/html", body: "<!doctype html><title>runner</title>" }));
  await page.route(/\/api\/projects\/[^/]+\/docs$/, (r) => json(r, { project: P, docs: DOCS, writer: true }));
  await page.route(/\/api\/projects\/[^/]+\/docs\/(pdc_[0-9a-f]+)$/, (r) => {
    const d = DOCS.find((x) => r.request().url().endsWith(x.id));
    return d ? json(r, { doc: d, sections: [{ id: "s1", heading: "Why", intent: "", body: d.layout === "prototype" ? PROTO : `What ${d.title} is for.`, rev: 1 }], assets: [], writer: true, deleter: true, link: null }) : json(r, { error: "not here" }, 404);
  });
  const body = await fixturePage("./move-to-project-page.tsx");
  await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(path);
}

test("beside a Doc, the project's Docs, the newest first", async ({ page }) => {
  await openDoc(page, `/p/${P}/docs/pdc_0001`);
  await expect(page.locator('[data-work-frame][data-doc-page="pdc_0001"]')).toBeVisible();
  await expect(list(page)).toHaveAttribute("aria-label", "Docs");
  await expect(rows(page).nth(0)).toHaveAttribute("data-work-row", "pdc_0002");
  await expect(list(page).locator('[data-work-row="pdc_0001"]')).toHaveClass(/is-selected/);
  await rows(page).nth(0).locator(".k-row-line").click();
  await expect(page.locator('[data-doc-page="pdc_0002"]')).toBeVisible();
});

/** A prototype Doc's page on the app's frame (app-frame-page.tsx), as cloud's page draws it: Needs you over the Doc and the agent column beside it. */
async function openProto(page: Page) {
  await page.addInitScript((o) => ((window as unknown as { __protoOrigin: string }).__protoOrigin = o), PROTO_ORIGIN);
  await page.route(`${PROTO_ORIGIN}/**`, (r) => r.fulfill({ contentType: "text/html", body: "<!doctype html><title>runner</title>" }));
  // Cloud's setup (its docs-platform :559): seven Docs in the project.
  const seven = [...DOCS, ...[4, 5, 6, 7].map((n) => doc(`pdc_000${n}`, `Plan ${n}`, n))];
  await page.route(new RegExp(`/api/projects/${P}/docs$`), (r) => r.fulfill({ json: { project: P, docs: seven, writer: true } }));
  const proto = DOCS.find((d) => d.layout === "prototype")!;
  await page.route(new RegExp(`/api/projects/${P}/docs/${proto.id}$`), (r) => r.fulfill({ json: { doc: proto, sections: [{ id: "s1", heading: "Why", intent: "", body: PROTO, rev: 1 }], assets: [], writer: true, deleter: true, link: null } }));
  await open(page, `/p/${P}/docs/${proto.id}`);
}

test("a prototype Doc fills the page to the window's foot at 1000×640, its Docs' list beside it and ✦ folded to its strip", async ({ page }, info) => {
  await page.setViewportSize({ width: 1000, height: 640 });
  await openProto(page);
  // Nobody writes it: at mid widths ✦ folds and the list stays (P11, Arugula #2469), all three in one row.
  const list = page.locator("[data-work-list]");
  await expect(list).toHaveAttribute("data-work-list", "open");
  await expect(list).toHaveAttribute("aria-label", "Docs");
  await expect(page.locator("[data-agent-column]")).toHaveAttribute("data-agent-fold", "strip");
  const frame = page.locator("[data-prototype-frame]");
  await expect(frame).toBeVisible();
  const [l, doc, col] = [(await list.boundingBox())!, (await page.locator("[data-doc-page] > [data-work]").boundingBox())!, (await page.locator("[data-agent-column]").boundingBox())!];
  expect(l.x + l.width).toBeLessThanOrEqual(doc.x);
  expect(doc.x + doc.width).toBeLessThanOrEqual(col.x);
  expect(Math.abs(l.y - doc.y)).toBeLessThan(2);
  // Cloud's docs-platform checks (its :559).
  const room = await page.evaluate(() => innerHeight);
  const box = await frame.evaluate((f) => f.getBoundingClientRect().toJSON() as DOMRect);
  await page.screenshot({ path: info.outputPath("prototype-1000x640.png") });
  expect(box.height).toBeGreaterThan(Math.min(360, room / 2));
  expect(box.bottom).toBeLessThanOrEqual(room);
  expect(room - box.bottom, "the frame reaches the foot of the window").toBeLessThan(40);
});

test("the list folds to a strip, and a click on the strip or Esc opens it again", async ({ page }, info) => {
  await open(page, `/p/${P}/issues/${iss(1)}`);
  await expect(rows(page)).toHaveCount(2);
  const fold = () => page.evaluate(() => (window as unknown as { __arugulaListFold: { fold: () => void } }).__arugulaListFold.fold());
  const card = page.locator("[data-card-place] > [data-work]");
  const wide = (await card.boundingBox())!.width;
  await fold();
  await expect(page.locator("[data-work-frame]")).toHaveAttribute("data-list", "folded");
  const strip = page.locator("[data-work-strip]");
  await expect(strip).toBeVisible();
  await expect(rows(page)).toHaveCount(0);
  // The thing takes the width, and the strip says what wants you.
  expect((await card.boundingBox())!.width).toBeGreaterThan(wide + 150);
  await expect(strip.locator("[data-work-strip-needs]")).toHaveText("1");
  await page.screenshot({ path: info.outputPath("card-list-folded-1440.png") });
  await strip.click();
  await expect(page.locator("[data-work-frame]")).toHaveAttribute("data-list", "open");
  await expect(rows(page)).toHaveCount(2);
  // Esc, from the thing, opens it too; and, open, Esc is the back stack's again.
  await fold();
  await page.locator("[data-issue-title]").click();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-work-frame]")).toHaveAttribute("data-list", "open");
  // It's never kept: a reload starts with the list open.
  await fold();
  await page.goto(`/p/${P}/issues/${iss(2)}`);
  await expect(page.locator("[data-issue-title]")).toContainText("Crumb at 900px");
  await expect(page.locator("[data-work-frame]")).toHaveAttribute("data-list", "open");
});

test("a phone has no list beside the thing", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await open(page, `/p/${P}/issues/${iss(1)}`);
  await expect(page.locator("[data-issue-title]")).toBeVisible();
  await expect(page.locator("[data-work-list]")).toHaveCount(0);
});
