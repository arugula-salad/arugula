// A phone's Home and its places (navigation option B, Arugula #1813), at
// 390×844 and 844×390: Home is the Overview's first phone pane, in
// iPhone's order (what needs you as one card, the chief of staff, New
// ideas, Boards, the tabs placed here), each row one tap to its pane or
// page, its long lists cut short with Show all (Arugula #2115) and people
// in Chat, not here (Arugula #2116); the card says "N need you", a chip a
// kind that opens Needs you at it, and Next answered in place (Arugula
// #2113, H1); the places are
// Home · Boards · ＋ · Chat · More along the bottom (a slim rail on its
// side), More a sheet of Docs, Machines, Running, Look and Settings that
// Back closes, ＋ New's sheet (tell a board, or a new idea). The #1550
// audit's gaps this answers: Look, Running and Settings each have a way in,
// the chief of staff and the placed tabs stay one tap away, Chat's rooms
// are its own page, with no ×, a board's channel (and its lead) is a view
// of its own, #agents can be added as a pane, and a pane has a way out. On the Overview's
// fixture (./overview-fixture.ts). Run in Chrome (home-phone.spec.ts) and
// WebKit (home-phone.webkit.spec.ts).

import { expect, type Locator, type Page, type TestInfo } from "@playwright/test";
import { B, board, chatOn, LATER, overview, OV_FIRST, ovView, P, say, view } from "./overview-fixture";
import { fakeLayouts } from "./place-layout-fake";

export const SIZES = [
  { name: "portrait", width: 390, height: 844 },
  { name: "landscape", width: 844, height: 390 },
] as const;
export type Size = (typeof SIZES)[number];

const landscape = (size: Size) => size.width > size.height;
/** A place of the phone's: the bar's tab upright, the slim rail's on its side. */
const place = (page: Page, size: Size, key: string) => page.locator(landscape(size) ? `[data-phone-rail] [data-open-${key}]` : `[data-phone-tabs] [data-tab-${key}]`);
const sideways = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

/** The team's rooms, as chat's stream says them: a channel read, one with news, a DM, and the chief of staff's (never a person's). */
async function people(page: Page) {
  await chatOn(page);
  await page.evaluate((project) => {
    const c = (window as unknown as { __chat: { rooms: unknown[]; emit(): void } }).__chat;
    const room = (id: string, kind: string, name: string, last: number, unread: number, staff = false) => ({ id, kind, team: "tm_1", name, machine: null, machine_name: null, target: null, project, with: null, others: [], private: false, last, read: last - unread, unread, mentions: 0, wants: unread, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff });
    const agents = { ...room("ob_agents", "object", "agents", 3, 0), team: null, target: project };
    c.rooms = [room("room_general", "channel", "general", 9, 0), room("room_news", "channel", "launch", 5, 2), room("dm_jo", "dm", "Jo", 7, 0), room("dm_cos", "dm", "Chief of staff · Arugula", 9, 1, true), agents];
    c.emit();
  }, P);
}

/** The Overview on a phone, with a tab placed by the chief of staff, one ask, and the team's rooms; then Home. */
async function openHome(page: Page) {
  await page.route(`**/api/projects/${P}/docs/*`, (r) => {
    const id = new URL(r.request().url()).pathname.split("/").pop()!;
    const d = { id, project: P, title: id, author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: 1, updated_at: 1 };
    return r.fulfill({ json: { doc: d, sections: [{ id: "s1", heading: `The ${id}`, intent: "", body: "What the chief of staff put here.", rev: 1 }], assets: [], writer: true, deleter: true, link: null } });
  });
  const l = await fakeLayouts(page, `overview:${P}`);
  await overview(page);
  const { tab } = await l.lead({ kind: "doc", ref: "pdc_0", title: "Stand-up" }, "for_you");
  await say(page, [{ id: "fy_standup", kind: "for_you", group: "decide", counts: true, title: "Read the stand-up", lines: [], from: { agent: "claude@dust", machine: "mch_dust" }, subject: { type: "tab", id: tab, url: `/p/${P}`, project: P, place: `overview:${P}`, tab }, since: Date.now() }]);
  await people(page);
  await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", OV_FIRST);
  await ovView(page, "Home");
  return tab;
}

export async function homeRows(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  const tab = await openHome(page);
  const home = page.locator("[data-home]");
  await expect(home).toBeVisible();
  await expect(page.locator("[data-ov-pager-name]")).toContainText("Home");
  // What needs you first (Arugula #2113), then the chief of staff, Boards, what's placed here (New ideas, when there are some: collapsed below). No people: they're Chat's.
  expect(await sections(home)).toEqual(["needs", "chief", "boards", "placed"]);
  await expect(home.locator("[data-home-room], [data-home-people]")).toHaveCount(0);
  // Needs you's card: its one ask is Next, answered in its row.
  await expect(home.locator("[data-home-need-count]")).toHaveText("1 needs you");
  await expect(home.locator('[data-home-needs] [data-need-item="fy_standup"]')).toBeVisible();
  // Each board its tile, with who leads it.
  const launch = home.locator(`[data-home-boards] [data-ov-board="${B}"]`);
  await expect(launch).toBeVisible();
  await expect(launch.locator("[data-ov-board-lead]")).toHaveText("No lead");
  expect(await sideways(page)).toBeLessThanOrEqual(0);
  await page.screenshot({ path: info.outputPath(`home-${size.name}.png`), fullPage: true });

  // The chief of staff: one tap, its pane whole.
  await home.locator("[data-home-chief-open]").click();
  await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", "ov:chief");
  await expect(page.locator("[data-kit=panel]")).toBeVisible();
  await ovView(page, "Home");
  // A placed tab: one tap, its pane whole.
  await home.locator(`[data-home-placed="${tab}"]`).click();
  await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", tab);
  await expect(page.locator(".k-pane-body", { hasText: "The pdc_0" })).toBeVisible();
  await ovView(page, "Home");
  // A board: its page (on its Channel view: board-phone.spec.ts, whose fixture draws a board).
  await launch.locator("[data-ov-board-title]").click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/`));
  await page.goBack();
  await ovView(page, "Home");
  // People are Chat's: its rooms list their DMs, one tap from Home's places.
  await place(page, size, "chat").click();
  await expect(page).toHaveURL(/\/chat/);
  await expect(page.getByText("Direct messages")).toBeVisible();
  await expect(page.locator(".chat-room-list, [data-chat]").getByText("Jo", { exact: true }).first()).toBeVisible();
  await page.screenshot({ path: info.outputPath(`chat-dms-${size.name}.png`) });
}

/** Home's sections, by their hooks, in order. */
const sections = (home: Locator) => home.locator(":scope > *").evaluateAll((els) => els.map((e) => (e.hasAttribute("data-needs-list") ? "needs" : ([...e.attributes].find((a) => a.name.startsWith("data-home-"))?.name.slice(10) ?? ""))));

/** Home's long lists cut short (Arugula #2115): three New ideas and four boards show 2 and 3 rows, each heading its count, and each Show all opens the whole: its New ideas, the Boards place. Five to-dos are Needs you's card (Arugula #2113): its count, a chip, and one row, Next; the chip opens the pager's Needs you at to-dos. */
export async function collapsed(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  const idea = (n: number, title: string) => ({ id: `iss_${n}`, number: n, project: P, title, body: "A new idea from me", state: "open", labels: [], assignees: [], author: "acct_a", created_at: n, updated_at: n });
  await page.route(`**/api/projects/${P}/issues?*`, (r) =>
    r.request().method() === "GET" ? r.fulfill({ json: { issues: [idea(31, "Idea: A weekly digest"), idea(33, "Idea: Dark mode for Docs"), idea(32, "The idea of a fix, not an idea"), idea(30, "Idea: Ship on Fridays")], more: false } }) : r.fallback(),
  );
  const extra = [board("brd_e2e2docs", "Docs"), board("brd_e2e3site", "Site")];
  await overview(page, null, false, undefined, undefined, extra, [view("brd_e2e2docs", "Docs", [["row_x", "doing", 41, "Write it"]]), view("brd_e2e3site", "Site", [["row_y", "next", 42, "Draw it"]])]);
  const todo = (n: number) => ({ id: `prp_${n}`, kind: "todo", group: "decide", counts: true, title: `To do ${n}`, lines: [], from: { agent: "claude@dust", machine: "mch_dust" }, subject: { type: "proposal", id: `prp_${n}`, url: "/inbox", project: P }, answer: { via: "todo", options: ["Done", "Can't"] }, since: Date.now() - n * 60_000 });
  await say(page, [1, 2, 3, 4, 5].map(todo));
  await ovView(page, "Home");
  const home = page.locator("[data-home]");
  // Needs you's card, the chief of staff (a team's; none on this project), New ideas, Boards, what's placed.
  expect(await sections(home)).toEqual(["needs", "ideas", "boards"]);

  // Needs you: its count, one chip, and only Next of its 5.
  const needs = home.locator("[data-needs-list]");
  await expect(needs.locator("[data-home-need-count]")).toHaveAttribute("data-home-need-count", "5");
  await expect(needs.locator("[data-home-kind]")).toHaveText(["5 to-dos"]);
  await expect(needs.locator("[data-need-item]")).toHaveCount(1);
  // Next is the list's first: its oldest.
  await expect(needs.locator("[data-need-item]")).toHaveAttribute("data-need-item", "prp_5");
  // New ideas: the "Idea: …" issues only, newest first, 2 of 3.
  const ideas = home.locator("[data-home-ideas]");
  await expect(ideas.locator("[data-home-count]")).toHaveText("3");
  expect(await ideas.locator("[data-home-idea]").evaluateAll((els) => els.map((e) => e.getAttribute("data-home-idea")))).toEqual(["33", "31"]);
  await expect(ideas.locator("[data-home-idea]").first()).toContainText("Dark mode for Docs");
  // Boards: 3 of its 4 tiles.
  const boards = home.locator("[data-home-boards]");
  await expect(boards.locator("[data-home-count]")).toHaveText("4");
  await expect(boards.locator("[data-ov-board]")).toHaveCount(3);
  for (const k of ["ideas", "boards"]) await expect(home.locator(`[data-home-all="${k}"]`)).toHaveText(/Show all/);
  await expect(home.locator('[data-home-all="needs"]')).toHaveCount(0);
  expect(await sideways(page)).toBeLessThanOrEqual(0);
  await page.screenshot({ path: info.outputPath(`home-collapsed-${size.name}.png`), fullPage: true });

  // Its chip: the pager's Needs you, every to-do.
  await home.locator('[data-home-kind="todos"]').click();
  await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", "ov:needs");
  await expect(page.locator("[data-needs-only]")).toHaveAttribute("data-needs-only", "todos");
  await expect(page.locator("[data-ov-pager] [data-need-item]")).toHaveCount(5);
  await expect(page.locator("[data-home-all]")).toHaveCount(0);
  await ovView(page, "Home");
  // New ideas' Show all: its pane, named in the pager, every idea; a row opens its issue.
  await home.locator('[data-home-all="ideas"]').click();
  await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", "ov:ideas");
  await expect(page.locator("[data-ov-pager-name]")).toContainText("New ideas");
  await expect(page.locator("[data-ideas-page] [data-home-idea]")).toHaveCount(3);
  await expect(page.locator("[data-home-all]")).toHaveCount(0);
  await page.screenshot({ path: info.outputPath(`ideas-all-${size.name}.png`) });
  await page.locator('[data-ideas-page] [data-home-idea="30"]').click();
  await expect(page).toHaveURL(/\/issues\/|iss_30/);
  await page.goBack();
  await ovView(page, "Home");
  // Boards' Show all: the Boards place.
  await home.locator('[data-home-all="boards"]').click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards$`));
}

/** Needs you's card (Arugula #2113, H1): "4 need you", a chip a kind (none at zero) and one for the boards with a row blocked; Next is the list's first, answered in place; a chip opens Needs you at its kind, and Show all there clears it; answered, the next moves up, and with none left it's All clear. */
export async function needsCard(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  const blocked = view("brd_e2e2docs", "Docs", [["row_x", "doing", 41, "Write it"]]);
  (blocked.zones.find((z) => z.id === "lane_doing")!.rows[0] as { marks?: unknown[] }).marks = [{ kind: "blocked_by", number: 7, title: "The API" }];
  await overview(page, null, false, undefined, undefined, [board("brd_e2e2docs", "Docs")], [blocked]);
  const from = { agent: "claude@dust", machine: "mch_dust" };
  const item = (id: string, kind: string, title: string, extra: object = {}) => ({ id, kind, group: "decide", counts: true, title, lines: [], from, subject: { type: "proposal", id, url: "/inbox", project: P }, since: Date.now(), ...extra });
  const todo = item("prp_t1", "todo", "Rotate the key", { answer: { via: "todo", options: ["Done", "Can't"] } });
  const ask = item("ask_1", "agent_ask", "Which way in?");
  const approval = item("apr_1", "approval", "Deploy server-162");
  const review = item("rv_1", "review_request", "Review #3540", { group: "review" });
  await say(page, [todo, ask, approval, review]);
  await ovView(page, "Home");
  const home = page.locator("[data-home]");
  const card = home.locator("[data-home-needs]");
  await expect(card.locator("[data-home-need-count]")).toHaveText("4 need you");
  // Asks, approvals, reviews, to-dos (no failed: Needs you leaves alerts to Running), then the blocked boards.
  await expect(card.locator("[data-home-kind]")).toHaveText(["1 ask", "1 approval", "1 review", "1 to-do", "1 board blocked"]);
  // Next: the list's first, its asks before its to-dos.
  await expect(card.locator("[data-need-item]")).toHaveCount(1);
  const next = await card.locator("[data-need-item]").getAttribute("data-need-item");
  expect(["ask_1", "apr_1"]).toContain(next);
  expect(await sideways(page)).toBeLessThanOrEqual(0);
  await page.screenshot({ path: info.outputPath(`home-card-${size.name}.png`) });

  // A chip: Needs you at its kind, and Show all there clears it.
  await card.locator('[data-home-kind="reviews"]').click();
  await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", "ov:needs");
  await expect(page.locator("[data-ov-pager] [data-need-item]")).toHaveText([/Review #3540/]);
  await page.screenshot({ path: info.outputPath(`needs-reviews-${size.name}.png`) });
  await page.locator("[data-needs-only-clear]").click();
  await expect(page.locator("[data-needs-only]")).toHaveCount(0);
  await expect(page.locator("[data-ov-pager] [data-need-item]")).toHaveCount(4);
  // Away and back: Needs you whole again.
  await ovView(page, "Home");
  // Only the to-do left: it's Next, answered in place.
  await say(page, [todo]);
  await expect(card.locator("[data-home-need-count]")).toHaveText("1 needs you");
  await expect(card.locator("[data-home-kind]")).toHaveText(["1 to-do", "1 board blocked"]);
  const row = card.locator('[data-need-item="prp_t1"]');
  await row.locator(".k-row-line").first().click();
  await row.getByRole("button", { name: "Done" }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __inboxPosted?: { id: string }[] }).__inboxPosted?.map((x) => x.id))).toEqual(["prp_t1"]);
  // None left: All clear, and the blocked board's chip stays.
  await say(page, []);
  await expect(card.locator("[data-home-clear]")).toHaveText("All clear");
  await expect(card.locator("[data-home-kind]")).toHaveText(["1 board blocked"]);
  await page.screenshot({ path: info.outputPath(`home-clear-${size.name}.png`) });
  // The blocked boards' chip opens Boards.
  await card.locator('[data-home-kind="blocked"]').click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards$`));
}

export async function places(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  await openHome(page);
  const keys = ["overview", "boards", "new", "chat", "more"];
  const sel = landscape(size) ? "[data-phone-rail] > *" : "[data-phone-tabs] > *";
  const prefix = landscape(size) ? "data-open-" : "data-tab-";
  await expect.poll(() => page.locator(sel).evaluateAll((els, pre) => els.map((e) => [...e.attributes].find((a) => a.name.startsWith(pre))?.name.slice(pre.length) ?? "").filter(Boolean), prefix)).toEqual(keys);
  await expect(page.locator(landscape(size) ? "[data-phone-tabs]" : "[data-phone-rail]")).toHaveCount(0);
  // Home is the Overview's tab, called Home, with what's for you in the project.
  await expect(place(page, size, "overview")).toHaveAttribute("aria-current", "page");
  await expect(place(page, size, "overview")).toContainText("Home");
  // Each place on the screen, nothing cut off.
  for (const k of keys) {
    const box = (await place(page, size, k).boundingBox())!;
    expect(box.x + box.width, k).toBeLessThanOrEqual(size.width + 1);
    expect(box.y + box.height, k).toBeLessThanOrEqual(size.height + 1);
  }
  await page.screenshot({ path: info.outputPath(`places-${size.name}.png`) });

  // More: a sheet of Docs, Machines, Running, Look and Settings; Back closes it and stays.
  const at = page.url();
  await place(page, size, "more").click();
  const sheet = page.locator(".menu.sheet");
  await expect(sheet).toBeVisible();
  expect(await sheet.locator("[data-more-docs], [data-more-machines], [data-more-running], [data-more-look], [data-more-settings]").evaluateAll((els) => els.map((e) => [...e.attributes].find((a) => a.name.startsWith("data-more-"))!.name.slice(10)))).toEqual(["docs", "machines", "running", "look", "settings"]);
  await page.screenshot({ path: info.outputPath(`more-${size.name}.png`) });
  await page.goBack();
  await expect(sheet).toHaveCount(0);
  expect(page.url()).toBe(at);

  const more = async (item: string) => {
    await place(page, size, "more").click();
    await page.locator(`.menu.sheet [data-more-${item}]`).click();
  };
  // Docs, and More is lit there.
  await more("docs");
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/docs$`));
  await expect(place(page, size, "more")).toHaveAttribute("aria-current", "page");
  // Running (the audit's M4/N5): the drawer, over Machines.
  await more("running");
  await expect(page).toHaveURL(/\/machines\?running/);
  await expect(page.getByRole("dialog", { name: "Running" }).locator("[data-kit=sheet]")).toBeVisible();
  // Look (N4): the appearance sheet.
  await page.goBack();
  await more("look");
  await expect(page.locator("[data-appearance], .appearance").first()).toBeVisible();
  await page.keyboard.press("Escape");
  // Settings (N6): the project's.
  await more("settings");
  await expect(page).toHaveURL(/\/settings/);
  await expect(place(page, size, "more")).toHaveAttribute("aria-current", "page");
  // Machines.
  await more("machines");
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
  // Boards and Chat; Chat's rooms are its own page, with no × (C5, N8).
  await place(page, size, "boards").click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards$`));
  await expect(place(page, size, "boards")).toHaveAttribute("aria-current", "page");
  await place(page, size, "chat").click();
  await expect(page).toHaveURL(/\/chat/);
  await expect(place(page, size, "chat")).toHaveAttribute("aria-current", "page");
  await expect(page.locator(".chat-head .thread-close")).toHaveCount(0);
  // Home, back where it opens.
  await place(page, size, "overview").click();
  await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", OV_FIRST);
}

/** ＋ New (iPhone's New): Tell a board opens its channel, its box to write in; New idea files the idea and its agent's thread opens. Back closes the sheet. */
export async function newSheet(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  await openHome(page);
  const plus = place(page, size, "new");
  await plus.click();
  const sheet = page.getByRole("dialog", { name: "New" });
  await expect(sheet.locator("[data-new-board]")).toContainText("Tell a board");
  await expect(sheet.locator("[data-new-idea]")).toContainText("New idea");
  await page.screenshot({ path: info.outputPath(`new-${size.name}.png`) });
  // Back shuts it, and the page stays.
  const at = page.url();
  await page.goBack();
  await expect(sheet).toHaveCount(0);
  expect(page.url()).toBe(at);

  // Tell a board: the open boards, then the board (on its channel, its box focused: board-phone.spec.ts).
  await plus.click();
  await page.locator("[data-new-board]").click();
  const tell = page.getByRole("dialog", { name: "Tell a board" });
  await expect(tell.locator(`[data-new-tell="${B}"]`)).toBeVisible();
  await expect(tell.locator(`[data-new-tell="${LATER}"]`)).toBeVisible();
  await page.screenshot({ path: info.outputPath(`tell-a-board-${size.name}.png`) });
  await tell.locator(`[data-new-tell="${B}"]`).click();
  await expect(tell).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/`));

  // New idea: filed with what its agent is asked to do, then the agent's thread.
  let filed: { title: string; body: string } | null = null;
  await page.route(`**/api/projects/${P}/issues`, (r) => {
    if (r.request().method() !== "POST") return r.fallback();
    filed = r.request().postDataJSON();
    return r.fulfill({ json: { id: "iss_idea", number: 99, project: P, title: filed!.title, body: filed!.body, state: "open", labels: [], assignees: [], author: "acct_a", created_at: 1, updated_at: 1 } });
  });
  await page.route("**/api/issues/iss_idea/agent", (r) => r.fulfill({ json: { room: "ob_idea", seq: 1, session: "ses_idea" } }));
  await place(page, size, "new").click();
  await page.locator("[data-new-idea]").click();
  const idea = page.getByRole("dialog", { name: "New idea" });
  await idea.locator("[data-new-idea-words]").fill("A weekly digest of what merged");
  await idea.locator("[data-new-idea-start]").click();
  await expect.poll(() => filed?.title).toBe("Idea: A weekly digest of what merged");
  expect(filed!.body).toContain("A new idea from");
  expect(filed!.body).toContain("A weekly digest of what merged");
  await expect(idea).toHaveCount(0);
  await expect(page).toHaveURL(/ob_idea/);
}

/** Add a pane… from the pager's menu, #agents among its rooms (N9); a pane's ‹ leaves it (N1). */
export async function addPaneAndBack(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  const { term } = await overview(page);
  await people(page);
  await page.locator("[data-ov-pager-name]").click();
  await page.locator("[data-ov-pane-add]").click();
  const add = page.locator("[data-add-pane-sheet]");
  await expect(add).toBeVisible();
  await expect(add.getByText("#agents")).toBeVisible();
  await page.screenshot({ path: info.outputPath(`add-pane-${size.name}.png`) });
  await page.keyboard.press("Escape");
  // A pane, opened from the app: its header's ‹ goes back where it came from.
  await page.goto(`/p/${P}/machines?pane=${term}`);
  await expect(page.locator(`[data-pane="${term}"]`)).toBeVisible();
  const back = page.locator("[data-phone-back]");
  await expect(back).toBeVisible();
  await page.screenshot({ path: info.outputPath(`pane-back-${size.name}.png`) });
  await back.click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*$`));
  await expect(page.locator("[data-overview]")).toBeVisible();
}

/** New idea where Arugula cloud can't take it (iPhone's `onMachine`, Arugula #1818): "Run it on one of your machines?" lists your online ones (`machines`, as app-frame-page's `__machines`); picking one starts a Claude Code agent block there on the idea's issue and opens its thread. With none online it says so. `refuse`: cloud's answer, no session (the thread says why) or an error. */
export async function newIdeaOnMachine(page: Page, info: TestInfo, machines: { machine: string; name: string }[], refuse: "no-session" | "error") {
  await page.addInitScript((m) => void ((window as unknown as { __machines: unknown }).__machines = m), machines);
  await openHome(page);
  await page.route(`**/api/projects/${P}/issues`, (r) => {
    if (r.request().method() !== "POST") return r.fallback();
    const f = r.request().postDataJSON();
    return r.fulfill({ json: { id: "iss_idea", number: 99, project: P, title: f.title, body: f.body, state: "open", labels: [], assignees: [], author: "acct_a", created_at: 1, updated_at: 1 } });
  });
  await page.route("**/api/issues/iss_idea/agent", (r) => (refuse === "error" ? r.fulfill({ status: 409, json: { error: "no hosted box" } }) : r.fulfill({ json: { room: "ob_idea", seq: 1, session: null } })));
  let block: { type: string; config: { agent: string; prompt: string; title: string; work: unknown } } | null = null;
  await page.route("**/api/blocks", (r) => {
    if (r.request().method() !== "POST") return r.fallback();
    block = r.request().postDataJSON();
    return r.fulfill({ json: { block: 42 } });
  });
  // The fixture page answers chat in the page: the idea's thread, as control makes it.
  await page.evaluate(() => {
    const c = (window as unknown as { __chat: { openObject(t: string): Promise<unknown> } }).__chat;
    c.openObject = async (target) => ({ id: "ob_idea", kind: "object", target });
  });

  await place(page, SIZES[0], "new").click();
  await page.locator("[data-new-idea]").click();
  const idea = page.getByRole("dialog", { name: "New idea" });
  await idea.locator("[data-new-idea-words]").fill("A weekly digest");
  await idea.locator("[data-new-idea-start]").click();
  await expect(idea.getByText(refuse === "error" ? /^Arugula cloud can't run it for you: .+\. Run it on one of your machines\?$/ : "Arugula cloud can't run it for you. Run it on one of your machines?", { exact: refuse !== "error" })).toBeVisible();
  if (machines.length === 0) {
    await expect(idea.locator("[data-new-idea-none]")).toHaveText("No machine is online");
    await expect(idea.locator("[data-new-idea-on]")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("idea-no-machine.png") });
    return;
  }
  const m = machines[0]!;
  const row = idea.locator(`[data-new-idea-on="${m.machine}"]`);
  await expect(row).toContainText(m.name);
  await expect(row.locator(".k-row-meta")).toHaveText(["Agent block", "#99"]);
  // Whole at 390px, not cut short with an ellipsis.
  expect(await row.evaluate((r) => [...r.querySelectorAll("*")].every((e) => e.scrollWidth <= e.clientWidth || e.clientWidth === 0))).toBe(true);
  await page.screenshot({ path: info.outputPath(`idea-on-machine-${refuse}.png`) });
  await row.click();
  await expect.poll(() => block?.type).toBe("agent");
  expect(block!.config.agent).toBe("claude");
  expect(block!.config.title).toBe("Idea: A weekly digest");
  expect(block!.config.work).toEqual({ issue: "#99", project: P });
  expect(block!.config.prompt).toContain("A weekly digest");
  expect(block!.config.prompt).toContain(`This is Arugula issue #99 (iss_idea) in project ${P}.`);
  expect(block!.config.prompt).toContain(`You're an agent block on ${m.name}`);
  await expect(idea).toHaveCount(0);
  await expect(page).toHaveURL(/ob_idea/);
}

/** A personal project's Home has the chief of staff too, with chat off (Arugula #2423): a new account has only that project. */
export async function personalChief(page: Page, size: Size, info: TestInfo) {
  await page.setViewportSize(size);
  await page.addInitScript((p) => Object.assign(window, { __projectList: [{ id: p, name: "Default", owner: { kind: "personal" }, team: null }] }), P);
  await overview(page);
  await ovView(page, "Home");
  const home = page.locator("[data-home]");
  await expect(home.locator("[data-home-chief-open]")).toBeVisible();
  await page.screenshot({ path: info.outputPath(`home-personal-${size.name}.png`), fullPage: true });
  await home.locator("[data-home-chief-open]").click();
  await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", "ov:chief");
  await expect(page.locator("[data-kit=panel]")).toBeVisible();
}
