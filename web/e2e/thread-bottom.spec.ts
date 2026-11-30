// A long thread, on every surface it opens on, at 1440×900 (Arugula #1616):
// Chat (#agents' in place, a channel's beside the room), a room as a pane
// on a board, the board sidebar's channel tab and the Overview's sidebar
// (the chief of staff's room). Each opens at its newest reply with the reply
// box in view, the list is what scrolls (by the wheel), and it stays at the
// bottom as a reply arrives and as the reply box grows. Each in the built
// app's cascade (fixturePage's `appLast`): the panel's thread grew to its
// full height there, and nothing scrolled, while the fixtures' order hid it.
// The Chat and pane cases on Chat's fixture page (chat-page.tsx, a fake
// control); the sidebars on the app's frame over the suite's daemon.
import { expect, test, type Locator, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";
import { overview, P as OP } from "./overview-fixture";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const LATE = "A late reply, from Jake, while the thread is open.";

/** The thread holds its bottom: opened there, through a reply arriving and
 * the reply box growing; the wheel over the list leaves it, and comes back. */
async function holdsBottom(thread: Locator, arrive: () => Promise<void>) {
  const page = thread.page();
  const list = thread.locator(".thread-list");
  const box = thread.getByRole("textbox", { name: /^Reply/ });
  const gap = () => list.evaluate((e) => e.scrollHeight - e.scrollTop - e.clientHeight);
  const atBottom = async () => {
    // Still there once what came in settles.
    await page.waitForTimeout(300);
    await expect.poll(gap).toBeLessThanOrEqual(1);
    await expect(list.locator("[data-msg]").last()).toBeInViewport();
    await expect(box).toBeInViewport({ ratio: 1 });
  };
  // The list scrolls, in a thread no taller than its place.
  await expect.poll(() => list.evaluate((e) => e.scrollHeight - e.clientHeight)).toBeGreaterThan(400);
  const over = await thread.evaluate((e) => {
    // Its place: the first box around it (Chat's column is `display: contents`).
    let p = e.parentElement!;
    while (getComputedStyle(p).display === "contents") p = p.parentElement!;
    return e.getBoundingClientRect().height - p.getBoundingClientRect().height;
  });
  expect(over).toBeLessThanOrEqual(1);
  await atBottom();
  await arrive();
  await expect(thread.getByText(LATE)).toBeVisible();
  await atBottom();
  // Each line typed grows the box (and shrinks the list for a moment the
  // other way, as it measures): not the person scrolling.
  await box.click();
  for (let i = 1; i <= 6; i++) {
    await page.keyboard.press("Shift+Enter");
    await page.keyboard.type(`line ${i}`);
  }
  await atBottom();
  const b = (await list.boundingBox())!;
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await page.mouse.wheel(0, -400);
  await expect.poll(gap).toBeGreaterThan(200);
  await page.mouse.wheel(0, 5000);
  await expect.poll(gap).toBeLessThanOrEqual(1);
}

test.describe("on Chat's page", () => {
  const P = "prj_aaaa0002";
  const AGENTS = "ob_00000001";
  const GENERAL = "ch_00000001";
  const PI = "brd_00000000000000000000000000000003";

  async function open(page: Page, path: string) {
    const body = await fixturePage("./chat-page.tsx", { appLast: true });
    await page.route(/\/p\/prj_aaaa0002/, (r) => r.fulfill({ contentType: "text/html", body }));
    await page.goto(path);
  }

  /** Forty replies to `key`'s thread, the last with a picture that loads late,
   * so it grows the last reply once the thread is open. */
  async function longThread(page: Page, key: string) {
    await page.route("**/fx-1616.svg", async (r) => {
      await new Promise((ok) => setTimeout(ok, 400));
      await r.fulfill({ contentType: "image/svg+xml", body: '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="240"><rect width="320" height="240" fill="#8a8"/></svg>' });
    });
    await page.evaluate((key) => {
      const r = window.__fx.replies[key]!;
      for (let i = 1; i <= 40; i++) r.push({ ...r[0]!, seq: 100 + i, text: `Reply ${i}: long enough to wrap once or twice in the column, so forty of them run well past it.` });
      r.at(-1)!.files = [{ id: "fl_1616", name: "shot.svg", mime: "image/svg+xml", kind: "image", size: 120, url: "/fx-1616.svg" }];
    }, key);
  }

  /** Jake's reply comes in, as control's live stream tells it. */
  const arrive = (page: Page, room: string, parent: number) => () =>
    page.evaluate(
      ({ room, parent, text }) => {
        const r = window.__fx.replies[`${room}/${parent}`]!;
        const seq = r.at(-1)!.seq + 1;
        r.push({ ...r.at(-1)!, seq, author: "acct_b", name: "Jake", text, files: [] });
        (window.__fx.chat as unknown as { heard(ev: unknown): void }).heard({ type: "reply", room, parent, seq });
      },
      { room, parent, text: LATE },
    );

  async function opened(thread: Locator) {
    await expect(thread.locator('[data-msg="140"] [data-msg-image] img')).toHaveJSProperty("complete", true);
  }

  for (const [room, seq] of [[AGENTS, 2], [GENERAL, 1]] as const)
    test(`in Chat, ${room === AGENTS ? "#agents' thread in place" : "a channel's thread beside it"}`, async ({ page }) => {
      await open(page, `/p/${P}/chat/${room}`);
      await longThread(page, `${room}/${seq}`);
      await page.locator(`[data-room-view="${room}"] [data-thread-footer="${seq}"]`).click();
      const thread = page.locator(`[data-thread-panel="${seq}"]`);
      if (room === AGENTS) await expect(thread).toHaveAttribute("data-thread-in-place", "");
      await opened(thread);
      await holdsBottom(thread, arrive(page, room, seq));
    });

  test("in #agents' pane beside a board (g a)", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
    await longThread(page, `${AGENTS}/2`);
    await page.keyboard.press("g");
    await page.keyboard.press("a");
    const pane = page.locator('[data-pane-kind="room"]');
    await pane.locator(`[data-room-view="${AGENTS}"] [data-thread-footer="2"]`).click();
    const thread = pane.locator('[data-thread-panel="2"]');
    await opened(thread);
    await holdsBottom(thread, arrive(page, AGENTS, 2));
  });

  test("in a channel opened as a pane on a board", async ({ page }) => {
    await open(page, `/p/${P}/boards/${PI}`);
    await expect(page.locator(`[data-board-desk="${PI}"]`)).toBeVisible();
    await longThread(page, `${GENERAL}/1`);
    await page.locator("[data-place-add]").click();
    await page.locator("[data-add-pane-sheet] [data-open-anything] input").fill("#general");
    await page.locator(`[data-add-pane-sheet] [data-open-anything-row="${GENERAL}"] .k-row-line`).click();
    const pane = page.locator('[data-pane-kind="room"]');
    await pane.locator(`[data-room-view="${GENERAL}"] [data-thread-footer="1"]`).click();
    const thread = pane.locator('[data-thread-panel="1"]');
    await opened(thread);
    await holdsBottom(thread, arrive(page, GENERAL, 1));
  });
});

test.describe("in a sidebar's agent panel", () => {
  /** `room` in chat's list: 40 messages, the 30th with 40 replies in its thread. */
  async function longRoom(page: Page, room: Record<string, unknown>) {
    await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
    await page.evaluate((room) => {
      const now = Date.now();
      const msg = (seq: number, text: string, more = {}) => ({ seq, at: now - (200 - seq) * 60_000, author: "acct_a", name: "Sam's agent on geek", text, quote: null, pane: null, mentions: [], edited: null, deleted: null, imported: null, agent: { machine: "m_geek", machine_name: "geek" }, reactions: [], files: [], pinned: false, also: false, ...more });
      const thread = { replies: 40, last: now - 60_000, repliers: [{ account: "acct_a", name: "Sam" }], following: false, read: 0, unread: 0, mentions: 0 };
      const list = Array.from({ length: 40 }, (_, i) => msg(i + 1, `Line ${i + 1} of the morning's news.`, i + 1 === 30 ? { thread } : {}));
      const replies = Array.from({ length: 40 }, (_, i) => msg(101 + i, `Reply ${i + 1}: long enough to wrap once or twice in the column, so forty of them run well past it.`, { parent: 30 }));
      const w = window as unknown as { __late(text: string): void; __chat: { on: boolean | null; rooms: unknown[]; emit(): void; heard(ev: unknown): void } };
      // Jake's reply comes in, as control's live stream tells it.
      w.__late = (text) => {
        const seq = replies.at(-1)!.seq + 1;
        replies.push(msg(seq, text, { parent: 30, author: "acct_b", name: "Jake", agent: null }));
        w.__chat.heard({ type: "reply", room: room.id, parent: 30, seq });
      };
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === "/api/chat/targets") return json(room);
        if (url.pathname === `/api/chat/rooms/${room.id}/messages` && url.searchParams.get("thread") === "30")
          return json({ room, parent: list[29], messages: replies.filter((m) => m.seq > Number(url.searchParams.get("after") ?? 0)), more: false });
        if (url.pathname === `/api/chat/rooms/${room.id}/messages`) return json({ room, messages: list, more: false });
        return before(input, init);
      };
      w.__chat.on = true;
      w.__chat.rooms = [...w.__chat.rooms, room];
      w.__chat.emit();
    }, room);
  }
  const roomOf = (id: string, more: Record<string, unknown>) => ({ id, kind: "dm", team: "t", name: "", machine: null, machine_name: null, target: null, project: OP, with: null, others: [], private: false, last: 40, read: 40, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, ...more });
  const arrive = (page: Page) => () => page.evaluate((text) => (window as unknown as { __late(text: string): void }).__late(text), LATE);

  async function openThread(page: Page, side: Locator) {
    const footer = side.locator('[data-thread-footer="30"]');
    await footer.scrollIntoViewIfNeeded();
    await footer.click();
    const thread = side.locator('[data-thread-panel="30"]');
    await expect(thread.locator('[data-msg="140"]')).toBeAttached();
    return thread;
  }

  test("the board's channel tab", async ({ page }) => {
    const B = "brd_0d01";
    const board = { id: B, project: OP, title: "Product improvements", goal: "", created_by: "acct_a", created_at: 1, updated_at: 1, done_note: "", closed_by: "", progress: { done: 0, total: 0, proven: 0, review: 0, doing: 0 }, lead: { machine: "mch_dust", machine_name: "dust", session: "claude@dust", at: 1 } };
    await reset(page);
    await page.route(/\/api\/projects\/prj_[0-9a-f]+\/boards$/, (r) => r.fulfill({ json: { project: OP, boards: r.request().url().includes(OP) ? [board] : [] } }));
    await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: { board, zones: ["next", "doing", "review", "done"].map((lane) => ({ id: `lane_${lane}`, rev: 1, title: lane, kind: "lane", rows: [] })), groups: [], docs: [] } }));
    await page.route(`**/api/projects/${OP}/sessions/by-card`, (r) => r.fulfill({ json: { project: OP, groups: [] } }));
    const body = await fixturePage("./app-frame-page.tsx", { appLast: true });
    await page.route((u) => u.pathname.startsWith("/p/"), (r) => r.fulfill({ contentType: "text/html", body }));
    await page.goto(`/p/${OP}/boards/${B}`);
    await expect(page.locator(`[data-board-desk="${B}"]`)).toBeVisible();
    await longRoom(page, roomOf("ob_board", { kind: "object", name: "Product improvements", target: B }));
    const side = page.locator(".board-desk-side");
    await holdsBottom(await openThread(page, side), arrive(page));
  });

  test("the Overview's, on the chief of staff's room", async ({ page }) => {
    await overview(page);
    // Again, in the built app's cascade.
    const body = await fixturePage("./app-frame-page.tsx", { appLast: true });
    await page.route(new RegExp(`/p/${OP}`), (r) => r.fulfill({ contentType: "text/html", body }));
    await page.reload();
    await expect(page.locator("[data-overview]")).toBeVisible({ timeout: 20_000 });
    await longRoom(page, roomOf("dm_cos", { name: "Chief of staff · Arugula", staff: true, lead: { machine: "m_geek", machine_name: "geek", session: "cos" } }));
    await holdsBottom(await openThread(page, page.locator("[data-kit=panel]")), arrive(page));
  });
});
