// Needs you is one list everywhere (Arugula #1654): an ask on board A, an
// agent's prompt and a to-do show the same, with the same count and Open,
// on another board (B, where none of them is), on a Doc's page, in Chat's
// Activity and on Machines. On the app's frame fixture (app-frame-page.tsx),
// with the cloud's answers made up here.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { panes, reset } from "./helpers";
import { cli } from "./overview-fixture";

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
  // The Inbox outlives a page: kept in the tab's session, as the cloud keeps it.
  await page.addInitScript((items) => {
    let v: unknown = JSON.parse(sessionStorage.getItem("e2e-inbox") ?? "null") ?? items;
    Object.defineProperty(window, "__inbox", { configurable: true, get: () => v, set: (x: unknown) => ((v = x), sessionStorage.setItem("e2e-inbox", JSON.stringify(x))) });
  }, ITEMS);
  const json = (r: Route, body: unknown) => r.fulfill({ contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => json(r, { project: P, boards: r.request().url().includes(P) ? [board(A, "Launch"), board(B, "Later")] : [] }));
  await page.route(/\/api\/boards\/brd_[0-9a-f]+$/, (r) => json(r, VIEWS[r.request().url().split("/").pop()!]));
  await page.route(/\/api\/boards\/brd_[0-9a-f]+\/asks\/[^/]+\/answer$/, (r) => json(r, VIEWS[A]));
  await page.route(`**/api/projects/${P}/docs/${DOC}`, (r) =>
    json(r, { doc: { id: DOC, project: P, title: "Launch plan", author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: 1, updated_at: 1 }, sections: [{ id: "s1", heading: "Why", intent: "", body: "What the launch is for.", rev: 1 }], assets: [], writer: true, deleter: true, link: null }),
  );
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route((u) => u.pathname.startsWith("/p/"), (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
}

/** The Inbox as the stream says it changed (the app frame's fake). */
const say = (page: Page, items: unknown[]) => page.evaluate((items) => (window as unknown as { __inboxSay(i: unknown[]): void }).__inboxSay(items), items);
const inbox = (page: Page) => page.evaluate(() => (window as unknown as { __inbox: { id: string }[] }).__inbox);
type Fleet = { __app: { fleet: { panes: { id: number; host: string; info: { ask?: unknown } }[] } } };

/** Claude Code asking to run `npm test` in the suite daemon's terminal (its hooks), and the Inbox's item for it once the fleet has its ask. */
async function prompt(page: Page, term: number): Promise<{ dir: string; item: (typeof ITEMS)[number] }> {
  const fixtures = fileURLToPath(new URL("../../crates/daemon/tests/fixtures/", import.meta.url));
  const dir = mkdtempSync(join(tmpdir(), "arugula-e2e-1654-"));
  const read = (n: string) => JSON.parse(readFileSync(join(fixtures, n), "utf8"));
  writeFileSync(join(dir, "pre.json"), JSON.stringify({ ...read("s18-hook-pretooluse-bash.json"), tool_name: "Bash", tool_input: { command: "npm test" }, tool_use_id: "toolu_1654" }));
  writeFileSync(join(dir, "perm.json"), JSON.stringify({ ...read("s18-hook-permission.json"), tool_name: "Bash", tool_input: { command: "npm test" } }));
  await page.evaluate(
    ({ term, line }) => fetch(`/api/panes/${term}/send`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: line, enter: true }) }),
    { term, line: `${cli} hook < ${dir}/pre.json; ${cli} hook < ${dir}/perm.json; echo hook-done-$((6*7))` },
  );
  await expect.poll(() => page.evaluate((t) => !!(window as unknown as Fleet).__app?.fleet.panes.find((p) => p.id === t)?.info.ask, term), { timeout: 15_000 }).toBe(true);
  const host = await page.evaluate((t) => (window as unknown as Fleet).__app.fleet.panes.find((p) => p.id === t)!.host, term);
  return { dir, item: { ...ITEMS[1], id: `${host}.${term}:1`, from: { agent: "claude", machine: host }, subject: { type: "pane", id: `${host}.${term}`, url: "/", project: P, machine: host, pane: `%${term}` } } };
}

/** A Doc's list, folded to its line, opened. */
const unfold = async (page: Page) => {
  const line = page.locator("[data-needs-list] [data-needs-unfold]");
  if (await line.count()) await line.click();
};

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
    // Closed, an item with a why leads with who it's from; open, it shows its question (Arugula #2226).
    await r.locator("button[aria-expanded]").first().click();
    await expect(r).toContainText(i.title);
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

test("Done when (Arugula #1654): an ask on board A, a prompt and a to-do read the same, in full and with Open, on the Overview, board B and a Doc; answered in one, gone from all three", async ({ page }, info) => {
  await open(page);
  const [term] = await panes(page);
  await page.goto(`/p/${P}/machines`);
  const { dir, item } = await prompt(page, term);
  try {
    const three = [ITEMS[0], item, ITEMS[2]];
    await say(page, three);
    const pages = [`/p/${P}`, `/p/${P}/boards/${B}`, `/p/${P}/docs/${DOC}`];
    for (const path of pages) {
      await page.goto(path);
      const list = page.locator("[data-needs-list]");
      await expect(list.locator("[data-needs-count]")).toHaveText("3", { timeout: 20_000 });
      await unfold(page);
      // The prompt in full: its command, Allow and Deny, and Open.
      const p = list.locator(`[data-need-item="${item.id}"]`);
      await p.locator("button[aria-expanded]").first().click();
      await expect(p.locator("[data-kit=well] pre")).toContainText("npm test");
      await expect(p.getByRole("button", { name: /^Allow/ })).toBeVisible();
      await expect(p.getByRole("button", { name: /^Deny/ })).toBeVisible();
      await expect(p.getByRole("button", { name: /^Open/ })).toBeVisible();
      // The ask in full: its why, its options, and Open.
      const a = list.locator(`[data-need-item="${ask.id}"]`);
      await a.locator("button[aria-expanded]").first().click();
      await expect(a).toContainText("The crumb runs out of room at 900px.");
      await expect(a.locator("[data-answer]")).toHaveCount(2);
      await expect(a.getByRole("button", { name: /^Open/ })).toBeVisible();
      // The to-do: Done and Can't, a note, and Open.
      const t = list.locator(`[data-need-item="${ITEMS[2].id}"]`);
      await t.locator("button[aria-expanded]").first().click();
      await expect(t.getByRole("button", { name: /^Done/ })).toBeVisible();
      await expect(t.getByLabel("Note")).toBeVisible();
      await expect(t.getByRole("button", { name: /^Open/ })).toBeVisible();
      await page.screenshot({ path: info.outputPath(`done-when-${pages.indexOf(path)}.png`) });
    }
    const counted = async (path: string, n: string, gone: string) => {
      await page.goto(path);
      const list = page.locator("[data-needs-list]");
      await expect(list.locator("[data-needs-count]")).toHaveText(n, { timeout: 20_000 });
      await unfold(page);
      await expect(list.locator(`[data-need-item="${gone}"]`)).toHaveCount(0);
    };
    // The prompt, allowed on board B: its hook goes on, and once its machine says it's answered, it's gone from the Overview and the Doc.
    await page.goto(pages[1]);
    const p = page.locator(`[data-needs-list] [data-need-item="${item.id}"]`);
    await p.locator("button[aria-expanded]").first().click();
    await p.getByRole("button", { name: /^Allow/ }).click();
    await expect.poll(() => page.evaluate(async (t) => (await fetch(`/api/panes/${t}/capture?format=text`)).text(), term), { timeout: 15_000 }).toContain("hook-done-42");
    await say(page, [ITEMS[0], ITEMS[2]]);
    await counted(pages[0], "2", item.id);
    await counted(pages[2], "2", item.id);
    // The to-do, done on the Doc: gone from board B and the Overview.
    const t = page.locator(`[data-needs-list] [data-need-item="${ITEMS[2].id}"]`);
    await t.locator("button[aria-expanded]").first().click();
    await t.getByRole("button", { name: /^Done/ }).click();
    await expect.poll(() => inbox(page)).toEqual([expect.objectContaining({ id: ask.id })]);
    await counted(pages[1], "1", ITEMS[2].id);
    await counted(pages[0], "1", ITEMS[2].id);
    // The ask, answered on the Overview: gone from board B and the Doc.
    const a = page.locator(`[data-needs-list] [data-need-item="${ask.id}"]`);
    await a.locator("button[aria-expanded]").first().click();
    await a.getByRole("button", { name: /Truncate middle/ }).click();
    await expect.poll(() => inbox(page)).toEqual([]);
    await counted(pages[1], "", ask.id);
    await counted(pages[2], "", ask.id);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
