// The work sections' agent column (One layout, Arugula #2465): the same
// column beside a Doc and Settings as beside a board and a card
// (board-desk.spec.ts, card-ask.spec.ts), 360 px below a 1440 px window and
// 420 px from 1440 up, never dragged, folded only by the window's width
// (width-folds.spec, #2469) and on a phone (#2480), with whoever is in charge in front (a
// Doc's writer) and the chief of staff when nobody is. On the Doc page's
// fixture (doc-phone-page.tsx): the app's pages with its agent panel, and
// the platform's answers this spec's.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const ID = "pdc_aaaa0009";
const at = Date.now() - 3_600_000;

const projects = [{ id: P, name: "Arugula", owner: { kind: "team", id: "tm_1", name: "Acme" }, team: { id: "tm_1", name: "Acme", role: "owner", members: [{ account: "acct_a", name: "Sam", role: "owner" }] } }];
const viewOf = (agent: unknown) => ({
  doc: { id: ID, project: P, title: "How agents want to work", author: "acct_a", agent, sections: 1, written: 1, rev: 1, created_at: at, updated_at: at },
  sections: [{ id: "s1", heading: "Before", intent: "", body: "What came first.", rev: 1 }],
  assets: [],
  writer: true,
  deleter: true,
  link: null,
});

/** `more`: the spec's own answers, over the rest (the routes last added go first). */
async function open(page: Page, path: string, agent: unknown = null, more?: (page: Page) => Promise<void>) {
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  await page.route(/\/api\/projects$/, (r) => json(r, { me: { account: "acct_a", login: "sam", name: "Sam" }, projects, hosted: false }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}/boards$`), (r) => json(r, { boards: [] }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}$`), (r) => json(r, viewOf(agent)));
  const body = await fixturePage("./doc-phone-page.tsx");
  await page.route(/\/(p|settings)\//, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await more?.(page);
  await page.goto(path);
}

const column = (page: Page) => page.locator("[data-work-frame] > [data-agent-column]");
const width = async (page: Page) => Math.round((await column(page).boundingBox())!.width);

test("a Doc's writer is in front of its column; a Doc nobody wrote has the chief of staff; 420 from 1440, 360 below", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page, `/p/${P}/docs/${ID}`, { machine: "m_dust", machine_name: "dust", session: "docs-agent" });
  await expect(page.locator(".doc-title")).toContainText("How agents want to work");
  await expect(column(page)).toHaveAttribute("data-agent-charge", "agent:m_dust:docs-agent");
  expect(await width(page)).toBe(420);
  // Never a strip (`\` folded it), and no edge to drag.
  await expect(page.locator("[data-panel-open], [data-panel-edge], [data-panel-collapse]")).toHaveCount(0);
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect.poll(() => width(page)).toBe(360);
  // Beside the thing, at the window's right.
  const [thing, col] = [(await page.locator("[data-work-frame] > [data-work]").boundingBox())!, (await column(page).boundingBox())!];
  expect(col.x).toBeGreaterThanOrEqual(thing.x + thing.width);

  await open(page, `/p/${P}/docs/${ID}`);
  await expect(page.locator(".doc-title")).toContainText("How agents want to work");
  await expect(column(page)).toHaveAttribute("data-agent-charge", "chief");
  expect(await width(page)).toBe(360);
});

test("Settings has the column too, with the chief of staff: nobody is in charge of a setting", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await open(page, `/settings/project/${P}`);
  await expect(page.locator(`[data-project-settings="${P}"]`)).toBeVisible();
  await expect(column(page)).toHaveAttribute("data-agent-charge", "chief");
  expect(await width(page)).toBe(420);
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect.poll(() => width(page)).toBe(360);
});

// The chief of staff's strip (Arugula #2466): its staff room and its ask, as the platform gives them.
const STAFF = { id: "dm_cos", kind: "dm", team: "tm_1", name: "Chief of staff · Arugula", machine: null, machine_name: null, target: null, project: P, with: null, others: [], private: false, last: 2, read: 1, unread: 1, mentions: 0, wants: 1, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true };
const said = (seq: number, text: string, agent: unknown) => ({ seq, at: at + seq, author: "acct_a", name: "Sam", text, quote: null, pane: null, mentions: [], edited: null, deleted: null, imported: null, agent, reactions: [], files: [] });
const MESSAGES = [said(1, "What are you working on?", { machine: "m_dust", machine_name: "dust", session: `Chief of staff · ${P}` }), said(2, "## **Two** boards need you\nLaunch and One Inbox.", { machine: "m_dust", machine_name: "dust", session: `Chief of staff · ${P}` })];
const ASK = { id: "prp_cos", kind: "approval", group: "decide", counts: true, title: "Start a worker on #12?", from: { name: "Chief of staff · Arugula" }, subject: { type: "proposal", id: "prp_cos", url: `/p/${P}/chat`, project: P }, since: at, created_at: at, updated_at: at, seen_at: null, done_at: null };

async function withStaff(page: Page) {
  const json = (r: Route, body: unknown) => r.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\/chat\?home=1$/, (r) => json(r, { rooms: [STAFF], threads_unread: 0, threads_mentions: 0, threads_by_room: [] }));
  await page.route(/\/api\/chat\/rooms\/dm_cos\/messages/, (r) => json(r, { room: STAFF, messages: MESSAGES, more: false }));
  await page.route(/\/api\/inbox\?project=/, (r) => json(r, { entries: [], count: 1, items: [ASK], handled: 0, by_project: { [P]: 1 } }));
}

const strip = (page: Page) => column(page).locator("> [data-chief-strip]");

test("the chief of staff is a strip over the writer, with its newest line and a badge for its ask, and no tab; a click opens it in place and another goes back", async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page, `/p/${P}/docs/${ID}`, { machine: "m_dust", machine_name: "dust", session: "docs-agent" }, withStaff);
  await expect(column(page)).toHaveAttribute("data-agent-charge", "agent:m_dust:docs-agent");
  await expect(strip(page)).toHaveAttribute("data-chief-strip", "shut");
  // Its newest post, as one line of plain words, brighter while unread; its ask, counted.
  await expect(strip(page).locator("[data-chief-line]")).toHaveText("Two boards need you");
  await expect(strip(page).locator("[data-chief-line]")).toHaveAttribute("data-chief-new");
  await expect(strip(page).locator("[data-chief-asks]")).toHaveText("1");
  // At the column's top, slim, as wide as it.
  const [s, c] = [(await strip(page).boundingBox())!, (await column(page).boundingBox())!];
  expect(Math.round(s.y)).toBe(Math.round(c.y));
  expect(Math.round(s.width)).toBe(Math.round(c.width));
  expect(s.height).toBeLessThanOrEqual(44);
  await page.screenshot({ path: info.outputPath("chief-strip-shut.png") });
  // Opened: its conversation is the column's, and it says who a click goes back to.
  await strip(page).locator("button").click();
  await expect(strip(page)).toHaveAttribute("data-chief-strip", "open");
  await expect(strip(page).locator("[data-chief-back]")).toContainText("Back to");
  await expect(strip(page).locator("button")).toHaveAttribute("aria-expanded", "true");
  await page.screenshot({ path: info.outputPath("chief-strip-open.png") });
  await strip(page).locator("button").click();
  await expect(strip(page)).toHaveAttribute("data-chief-strip", "shut");
  await expect(strip(page).locator("button")).toHaveAttribute("aria-expanded", "false");
  // `s` opens it from the page and goes back; in its composer an `s` is typed, nothing flips.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("s");
  await expect(strip(page)).toHaveAttribute("data-chief-strip", "open");
  const box = column(page).locator("[data-kit=panel] textarea");
  await box.click();
  await page.keyboard.type("so");
  await expect(box).toHaveValue("so");
  await expect(strip(page)).toHaveAttribute("data-chief-strip", "open");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("s");
  await expect(strip(page)).toHaveAttribute("data-chief-strip", "shut");
});

test("with nobody in charge (Settings, a Doc nobody is writing) the strip fills the column: nothing to open or go back to", async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page, `/settings/project/${P}`, null, withStaff);
  await expect(column(page)).toHaveAttribute("data-agent-charge", "chief");
  await expect(strip(page)).toHaveAttribute("data-chief-strip", "fill");
  await expect(strip(page).locator("button")).toHaveCount(0);
  await expect(strip(page).locator("[data-chief-asks]")).toHaveText("1");
  await page.screenshot({ path: info.outputPath("chief-strip-fill.png") });
  await open(page, `/p/${P}/docs/${ID}`, null, withStaff);
  await expect(strip(page)).toHaveAttribute("data-chief-strip", "fill");
});

test("on a phone the strip is the screen's first row, over the thing, and stays at the top as it scrolls", async ({ page }, info) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page, `/p/${P}/docs/${ID}`, { machine: "m_dust", machine_name: "dust", session: "docs-agent" }, withStaff);
  await expect(page.locator(".doc-title")).toContainText("How agents want to work");
  const thing = page.locator("[data-work-frame] > [data-work]");
  await expect(strip(page)).toBeVisible();
  expect((await strip(page).boundingBox())!.y).toBeLessThan((await thing.boundingBox())!.y);
  await page.screenshot({ path: info.outputPath("chief-strip-phone.png") });
  const top = (await strip(page).boundingBox())!.y;
  await page.mouse.wheel(0, 600);
  await expect.poll(async () => Math.round((await strip(page).boundingBox())!.y)).toBeLessThanOrEqual(Math.max(0, Math.round(top)));
  await expect(strip(page)).toBeInViewport();
});

test("the column folds on a phone only: from 700 px wide it has no collapse button (Arugula #2480)", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 900 });
  await open(page, `/settings/project/${P}`);
  await expect(page.locator(`[data-project-settings="${P}"]`)).toBeVisible();
  await expect(page.locator("[data-panel-open], [data-panel-edge], [data-panel-collapse]")).toHaveCount(0);
  // A phone's width: it folds to a bar at the foot and opens again; Settings starts open.
  await page.setViewportSize({ width: 390, height: 844 });
  const collapse = page.locator("[data-agent-column] [data-panel-collapse]");
  await expect(collapse).toHaveCount(1);
  await collapse.click();
  await expect(page.locator("[data-agent-column]")).toHaveAttribute("data-agent-folded", "");
  await expect(page.locator("[data-agent-column] [data-kit=panel]")).toHaveCount(0);
  // Back to a desktop width, it's open again, as it always is there (from 1200: at mid widths ✦'s folds to its strip, width-folds.spec).
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect(page.locator("[data-agent-column] [data-kit=panel]")).toBeVisible();
  await expect(page.locator("[data-panel-open], [data-panel-collapse]")).toHaveCount(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.locator("[data-agent-column] [data-panel-open]").click();
  await expect(page.locator("[data-agent-column] [data-kit=panel]")).toBeVisible();
});
