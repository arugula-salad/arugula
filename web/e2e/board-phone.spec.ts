// A board's page and a card on a phone, under a finger (Arugula #1619, the
// #1550 audit's batch 3): portrait 390×844 and landscape 844×390. The board's
// side (Needs you, then the agent panel with the board's tab, Chat its
// channel and Agent its lead) sits under the lanes and has a height of its own; the desk's chrome
// before the board is the tab strip and the panes, no more; the card's
// labels are sentence case, its Relations are the kit's, and its state is a
// mark and a word; the top bar's ⌕ goes to the board by Go to… (#1611). On
// the app's frame fixture (app-frame-page.tsx), with the cloud's answers
// made up here.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";

const P = "prj_aaaa0002";
const B = "brd_0d01";

test.use({ permissions: ["local-network-access"], viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true });

const SIZES = [
  { name: "portrait", width: 390, height: 844 },
  { name: "landscape", width: 844, height: 390 },
] as const;

const row = (id: string, lane: string, number: number, title: string, more: Record<string, unknown> = {}) => ({ id, rev: 1, pointer: { kind: "issue", id: `iss_${number}` }, note: "", status: "none", lane, attachments: [], live: { state: "open", kind: "native", number, title }, created_at: 1, updated_at: 1, ...more });
const pr = { id: "att_pr", role: "work", pointer: { kind: "forge_item", id: "fi_2868" }, live: { state: "open", kind: "pr", repo: null, number: 2868, title: "Sidebar caret sits beside the crumb, a title long enough to be cut" } };
const ROWS = {
  next: [row("row_1622", "next", 1622, "Chat: polls, as cards")],
  // A GitHub issue: the desk opens its card (the drawer); a native issue goes to its page.
  doing: [row("row_1448", "doing", 1448, "Row hover shows actions", { pointer: { kind: "forge_item", id: "fi_1448" }, live: { state: "open", kind: "issue", repo: "acme/web", number: 1448, title: "Row hover shows actions" }, relations: [{ id: "rel_1", kind: "blocks", direction: "out", source: "person", removable: true, item: "iss_1622", other: { state: "open", kind: "native", number: 1622, title: "Chat: polls, as cards" } }] })],
  review: [row("row_1443", "review", 1443, "Sidebar caret beside the crumb", { attachments: [pr] })],
  done: [1444, 1445].map((n) => row(`row_${n}`, "done", n, `Done ${n}`, { live: { state: "merged", kind: "pr", number: n, title: `Done ${n}` } })),
};
const VIEW = {
  board: { id: B, project: P, title: "Product improvements", goal: "Make Arugula better to use.", created_by: "acct_a", created_at: 1, updated_at: 1, done_note: "", closed_by: "", progress: { done: 2, total: 5, proven: 0, review: 1, doing: 1 }, lead: { machine: "mch_dust", machine_name: "dust", session: "claude@dust", at: 1 } },
  zones: (["next", "doing", "review", "done"] as const).map((lane) => ({ id: `lane_${lane}`, rev: 1, title: lane[0].toUpperCase() + lane.slice(1), kind: "lane", rows: ROWS[lane] })),
  groups: [],
  docs: [],
};

/** The board's page, or `at` with the board's answers ready. */
async function openDesk(page: Page, at?: string) {
  await reset(page);
  await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => r.fulfill({ json: { project: P, boards: r.request().url().includes(P) ? [VIEW.board] : [] } }));
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: VIEW }));
  await page.route(`**/api/projects/${P}/sessions/by-card`, (r) => r.fulfill({ json: { project: P, groups: [] } }));
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route((u) => u.pathname.startsWith("/p/"), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(at ?? `/p/${P}/boards/${B}`);
  if (!at) await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
}

/** Chat on, with the board's channel (`ob_board`) among its rooms, empty. */
async function boardRoom(page: Page) {
  await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
  await page.evaluate(
    ({ P, B }) => {
      const id = "ob_board";
      const room = { id, kind: "object", team: "t", name: "Product improvements", machine: null, machine_name: null, target: B, project: P, with: null, others: [], private: false, last: 0, read: 0, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true };
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === "/api/chat/targets") return json(room);
        if (url.pathname === `/api/chat/rooms/${id}/messages`) return json({ room, messages: [], more: false });
        return before(input, init);
      };
      const c = (window as unknown as { __chat: { on: boolean | null; rooms: unknown[]; emit(): void } }).__chat;
      c.on = true;
      c.rooms = [...c.rooms, room];
      c.emit();
    },
    { P, B },
  );
}

// Arugula #1611: Go to… had no way in on a phone. A ⌕ before the bell opens
// it over the whole screen, its field taking the keys, and a row goes there.
test("the top bar's ⌕ opens Go to… over the whole screen, and a row goes to its board, portrait and landscape", async ({ page }, info) => {
  for (const size of SIZES) {
    await page.setViewportSize(size);
    await openDesk(page, `/p/${P}/docs`);
    const find = page.locator("[data-platform-bar] [data-phone-goto]");
    await expect(find).toHaveAccessibleName("Go to…");
    // Before the bell, and a finger's size (cloud's a11y check wants 24px). Both
    // read in one frame: the bar is still settling as the page loads.
    const [at, bell] = await page.evaluate(() => ["[data-phone-goto]", "[data-phone-inbox]"].map((s) => document.querySelector(`[data-platform-bar] ${s}`)!.getBoundingClientRect().toJSON() as DOMRect));
    expect(at.x + at.width).toBeLessThanOrEqual(bell.x);
    expect(Math.min(at.width, at.height)).toBeGreaterThanOrEqual(24);
    await page.screenshot({ path: info.outputPath(`goto-phone-bar-${size.name}.png`) });
    await find.tap();
    const goTo = page.getByRole("dialog", { name: "Go to…" });
    const field = goTo.getByRole("combobox", { name: "Go to" });
    await expect(field).toBeFocused();
    const sheet = (await page.locator(".k-sheet:has(> [data-goto=all])").boundingBox())!;
    expect(sheet, size.name).toEqual({ x: 0, y: 0, width: size.width, height: size.height });
    // Typed before the boards are read, the board still comes (goto.tsx redraws its rows on what its sources hear).
    await field.fill("product");
    const row = goTo.locator(`[data-command="board/${B}"]`);
    await expect(row).toBeVisible();
    // The list has room on its side too: most of the screen, under the field.
    expect((await goTo.locator("#goto-results").boundingBox())!.height, size.name).toBeGreaterThan(size.height / 2);
    await page.screenshot({ path: info.outputPath(`goto-phone-${size.name}.png`) });
    await row.tap();
    await expect(goTo).toHaveCount(0);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/[^/]*${B}`));
    await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
  }
});

// Arugula #1610 (navigation option A): a board's views are a row of their
// own under the top bar, which scrolls sideways; each is a finger's size,
// and a tap on Steps shows it, and on Channel the board's channel alone (#1813).
test("a board's Lanes | Steps | Channel sit in a row under the top bar, each reachable, portrait and landscape", async ({ page }, info) => {
  for (const size of SIZES) {
    await page.setViewportSize(size);
    await openDesk(page);
    const bar = (await page.locator("[data-platform-bar]").boundingBox())!;
    const row = page.locator("[data-phone-views]");
    const box = (await row.boundingBox())!;
    expect(Math.round(box.y), size.name).toBe(Math.round(bar.y + bar.height));
    expect(await row.evaluate((e) => getComputedStyle(e).overflowX)).toBe("auto");
    // The top bar keeps the project, ⌕, the bell and you, and no views.
    await expect(page.locator("[data-platform-bar] [data-project-switcher]")).toBeVisible();
    await expect(page.locator("[data-platform-bar] [data-phone-inbox]")).toBeVisible();
    await expect(page.locator("[data-platform-bar] [role=tablist]")).toHaveCount(0);
    const tabs = row.getByRole("tablist", { name: "View" });
    const channel = row.locator("[data-board-channel-view]");
    for (const v of [tabs.getByRole("tab", { name: "Lanes" }), tabs.getByRole("tab", { name: "Steps" }), channel]) {
      await expect(v).toBeInViewport();
      const b = (await v.boundingBox())!;
      expect(Math.min(b.width, b.height), size.name).toBeGreaterThanOrEqual(24);
    }
    await expect(tabs.getByRole("tab", { name: "Lanes" })).toHaveAttribute("aria-selected", "true");
    await page.screenshot({ path: info.outputPath(`board-views-${size.name}.png`) });
    await tabs.getByRole("tab", { name: "Steps" }).tap();
    await expect(tabs.getByRole("tab", { name: "Steps" })).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("[data-board-steps]")).toBeVisible();
    // Only the row's: the board doesn't draw them a second time.
    await expect(page.getByRole("tablist", { name: "View" })).toHaveCount(1);
    await tabs.getByRole("tab", { name: "Lanes" }).tap();
    // Channel is a view of its own (Arugula #1813): the board's side alone, its panel the screen's, the lanes hidden.
    await channel.tap();
    await expect(channel).toHaveAttribute("aria-selected", "true");
    await expect(page.locator(".board-desk-side [data-kit=panel]")).toBeInViewport();
    await expect(page.locator(".board-desk-main")).toBeHidden();
    await page.screenshot({ path: info.outputPath(`board-channel-${size.name}.png`) });
    await tabs.getByRole("tab", { name: "Lanes" }).tap();
    await expect(page.locator(".board-desk-main")).toBeVisible();
  }
});

test("the board's panel has a height under the lanes, portrait and landscape, and a tap flips Chat and Agent", async ({ page }, info) => {
  for (const size of SIZES) {
    await page.setViewportSize(size);
    await openDesk(page);
    const side = page.locator(".board-desk-side");
    const panel = side.locator("[data-kit=panel]");
    await panel.scrollIntoViewIfNeeded();
    // It was a few pixels tall: now most of the screen, the board's Needs you over it (in the board, Arugula #2465).
    const box = (await panel.boundingBox())!;
    expect(box.height, size.name).toBeGreaterThan(Math.min(size.height * 0.6, 280));
    const needs = (await page.locator(".board-desk-main [data-needs-list]").boundingBox())!;
    expect(needs.y + needs.height).toBeLessThanOrEqual(box.y + 1);
    // The board's tab is in front on its channel (#1617); a tap on Agent shows its lead, and Chat its channel again (Arugula #2387).
    // Its only tab: the chief of staff is the strip at the top of the screen (Arugula #2466).
    const tabs = panel.locator("[role=tab]");
    await expect(tabs.first()).toHaveText("# Product improvements");
    await page.screenshot({ path: info.outputPath(`board-side-${size.name}.png`) });
    await panel.locator('[data-panel-view="agent"]').tap();
    await expect(panel.locator('[data-panel-view="agent"]')).toHaveAttribute("aria-pressed", "true");
    await expect(tabs.first()).toHaveText("# Product improvements");
    expect((await panel.boundingBox())!.height).toBeGreaterThan(Math.min(size.height * 0.6, 280));
    await panel.locator('[data-panel-view="chat"]').tap();
    await expect(panel.locator('[data-panel-view="chat"]')).toHaveAttribute("aria-pressed", "true");
    // Collapsed, it's a bar across the column; a tap opens it again (Arugula #2480, until the phone layout, #2477).
    await panel.locator("[data-panel-collapse]").tap();
    const bar = side.locator("[data-panel-open]");
    const strip = (await bar.boundingBox())!;
    expect(strip.width).toBeGreaterThan(size.width / 2);
    expect(strip.height).toBeLessThan(60);
    await bar.tap();
    await expect(panel).toBeVisible();
  }
});

test("a card on a phone: sentence-case labels, its state as a mark and a word, Relations in one menu", async ({ page }, info) => {
  for (const size of SIZES) {
    await page.setViewportSize(size);
    await openDesk(page);
    // The tile's empty space opens its card (its title is a link out).
    const tile = page.locator('[data-board-row="row_1448"]').first();
    await tile.scrollIntoViewIfNeeded();
    const t = (await tile.boundingBox())!;
    await tile.tap({ position: { x: t.width - 24, y: t.height - 12 } });
    const drawer = page.locator('[data-board-drawer="row_1448"]');
    await expect(drawer).toBeVisible();
    // Nothing in the card is wider than the screen.
    expect(await drawer.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
    // Landscape is a phone once usePhone() says so there (Arugula #1608); until then it draws the desktop's card.
    if (!(await page.locator(".platform-main[data-phone]").count())) {
      await page.screenshot({ path: info.outputPath(`card-${size.name}.png`) });
      continue;
    }
    // The state: the tile's mark and its word beside the lane, the item's state as words, no chip.
    const state = drawer.locator("[data-board-drawer-state] [data-kit=state]");
    await expect(state).toHaveAttribute("data-state", "working");
    await expect(state).toContainText("Doing");
    await expect(drawer.locator("[data-board-drawer-item-state]")).toHaveText("open");
    await expect(drawer.locator("[data-board-drawer-state] .chip")).toHaveCount(0);
    // Labels as the lifted places write them.
    const label = drawer.locator("[data-board-drawer-relations] h3");
    await expect(label).toHaveText("Relations");
    await expect(label).toHaveCSS("text-transform", "none");
    // Relations: one menu that says it both ways, the row, and the kit's Add.
    const add = drawer.locator("[data-board-relation-add]");
    await expect(add.getByRole("combobox")).toHaveCount(2);
    const kinds = await add.getByLabel("Relation").locator("option").allTextContents();
    expect(kinds).toEqual(expect.arrayContaining(["Blocks", "Blocked by", "Relates to"]));
    expect(new Set(kinds).size).toBe(kinds.length);
    await expect(add.locator("[data-board-relation-submit]")).toHaveAttribute("data-kit", "button");
    await drawer.locator("[data-board-drawer-relations]").scrollIntoViewIfNeeded();
    for (const sel of ["[data-board-relation-add]", "[data-board-drawer-state]"]) {
      const b = (await drawer.locator(sel).boundingBox())!;
      expect(b.x + b.width, `${size.name} ${sel}`).toBeLessThanOrEqual(size.width + 1);
    }
    await page.screenshot({ path: info.outputPath(`card-${size.name}.png`) });
  }
});

// Arugula #1813: opened from Home's board row, a board opens on its Channel
// view; from New's Tell a board too, with its box to write in focused (#1819).
test("from Home a board opens on its channel; from ＋ New's Tell a board too", async ({ page }, info) => {
  for (const size of SIZES) {
    await page.setViewportSize(size);
    await page.route(`**/api/projects/${P}/boards/views`, (r) => r.fulfill({ json: [VIEW] }));
    await openDesk(page, `/p/${P}`);
    await expect(page.locator("[data-home]")).toBeVisible();
    await page.locator(`[data-home] [data-ov-board="${B}"] [data-ov-board-title]`).tap();
    await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
    await expect(page.locator("[data-board-channel-view]")).toHaveAttribute("aria-selected", "true");
    await expect(page.locator(".board-desk-main")).toBeHidden();
    await expect(page.locator(".board-desk-side [data-kit=panel]")).toBeVisible();
    await page.screenshot({ path: info.outputPath(`home-board-channel-${size.name}.png`) });
    // Lanes, one tap over.
    await page.locator("[data-phone-views]").getByRole("tab", { name: "Lanes" }).tap();
    await expect(page.locator(".board-desk-main")).toBeVisible();

    await openDesk(page, `/p/${P}/docs`);
    await boardRoom(page);
    await page.locator("[data-tab-new], [data-phone-rail] [data-open-new]").first().tap();
    await page.locator("[data-new-board]").tap();
    await page.locator(`[data-new-tell="${B}"]`).tap();
    // On its channel, its box taking the keys as it opens (#1819).
    await expect(page.locator("[data-board-channel-view]")).toHaveAttribute("aria-selected", "true");
    await expect(page.locator(".board-desk-main")).toBeHidden();
    await expect(page.locator(`.board-desk-side [data-kit=panel] [data-panel-room="ob_board"] textarea`)).toBeFocused();
    await page.screenshot({ path: info.outputPath(`tell-a-board-${size.name}.png`) });
  }
});
