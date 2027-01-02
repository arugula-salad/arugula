// The project's Overview (Lift 4, #1480), in the app's frame over the
// suite's daemon (./overview-fixture.ts): two thirds and one third. The
// left: the title line, Boards as cards (a quiet board folded until it's
// opened, a card's click to its board), Running on to Machines; the old zoom
// addresses (#1287) landing where their things live; the boards' views read
// in one request (#1296), read board by board from a hub without the route,
// and read again only after a long absence (#1297); a card's address
// opening its board's drawer over the page, its session live and its
// question answered there. The right: Needs you (./overview-needs.spec.ts)
// over the agent panel (./panel.spec.ts), whose first tab is the chief of
// staff's room (#1275), its head saying where it runs (#1342), Start with no
// room (#1341), and asleep or led by no one, run elsewhere (#1453, #1472,
// #1500).
// And on a phone, one column with Needs you on top.
import { devices, expect, test, type Page } from "@playwright/test";
import { TEAM_PROJECT_GRANTS } from "../src/platform/settings/grants";
import { B, board, chatOn, cli, hookInput, LATER, overview, OV_FIRST, ovView, P, proposing, RUN, spyOpened, opened, staffRoomOn, startsOnLaptop, START, suiteHost } from "./overview-fixture";

// A page a route fulfils has no address of its own, so Chrome counts it as
// public and won't let it reach the daemon on loopback without this.
test.use({ permissions: ["local-network-access"] });

test.describe("on a computer", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("the canvas and its column: the title line, Needs you, Boards as a ledger with the still ones in view, Running; the chief of staff alone on the right", async ({ page }, info) => {
    const { term } = await overview(page);
    const main = page.locator("[data-ov-main]");
    await expect(main.locator("h1")).toHaveText("Arugula");
    await expect(main.locator("[data-ov-stats]")).toHaveText(/^\d+ working · 0 failing · 0 done today$/);
    // Launch moves: its mark, its bar and count, its words; a click is its board.
    const launch = page.locator(`[data-ov-board="${B}"]`);
    await expect(launch.locator("[data-ov-board-count]")).toHaveText("1/5");
    await expect(launch.locator("[data-ov-board-says]")).not.toBeEmpty();
    await expect(launch.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "1");
    // Later has nothing in flight: it keeps its row, under Not moving (Arugula #1607), never folded.
    await expect(page.locator(`[data-ov-section="moving"] [data-ov-board="${B}"]`)).toBeVisible();
    await expect(page.locator(`[data-ov-section="still"] [data-ov-board="${LATER}"]`)).toBeVisible();
    await expect(page.locator(`[data-ov-board="${LATER}"] [data-ov-board-says]`)).toHaveText("1 in Next · nothing moving");
    await expect(page.locator("[data-ov-quiet]")).toHaveCount(0);
    // Running: what runs here, one line.
    await expect(page.locator("[data-ov-running]")).toContainText(/Running\s*\d+ (agent|shell)/);
    // The title's working is Running's agents: one count (Arugula #1718).
    const agents = Number(/(\d+) agents?/.exec((await page.locator("[data-ov-running]").textContent()) ?? "")?.[1] ?? 0);
    await expect(main.locator("[data-ov-stats]")).toHaveText(new RegExp(`^${agents} working ·`));
    // The top bar's "N running" is Running's panes and those elsewhere: one count (Arugula #1735).
    const said = (await page.locator("[data-ov-running]").textContent()) ?? "";
    const here = [...said.matchAll(/(\d+) (?:agent|server|shell|app)s?/g)].reduce((n, m) => n + Number(m[1]), 0);
    const elsewhere = Number(/(\d+) elsewhere/.exec(said)?.[1] ?? 0);
    await expect(page.locator("[data-open-running]")).toHaveAttribute("data-open-running", String(here + elsewhere));
    // A pane that starts after the page has its fleet counts there too: the top bar hears the fleet that boot hands it late (Arugula #2017).
    await page.evaluate((pane) => (window as unknown as { __app: { client: { intent(i: unknown): void } } }).__app.client.intent({ op: "split", pane, edge: "right" }), term);
    await expect(page.locator("[data-open-running]")).toHaveAttribute("data-open-running", String(here + elsewhere + 1));
    // The ledger's last column holds a day with its year (the fixture's boards are from 1970), unclipped (Arugula #1735).
    const last = launch.locator("[data-ov-board-last]");
    await expect(last).toHaveText(/^[A-Z][a-z]{2} \d{1,2}, \d{4}$/);
    expect(await last.evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
    // The right: the chief of staff's panel alone, 420 px (Arugula #2475); Needs you is on the canvas, under the title.
    const [m, side] = await Promise.all([main.boundingBox(), page.locator("[data-ov-side]").boundingBox()]);
    expect(side!.x).toBeGreaterThan(m!.x + m!.width);
    expect(Math.round(side!.width)).toBe(420);
    await expect(page.locator("[data-ov-side] [data-needs-list]")).toHaveCount(0);
    await expect(page.locator("[data-ov-side] [data-kit=panel]")).toHaveCount(1);
    await expect(main.locator("[data-ov-title] + [data-needs-list]")).toHaveCount(1);
    // Nothing of the old Overview: no zoom pill, no divider, no briefing, no Not on a card.
    await expect(page.locator("[data-ov-levels], [data-ov-split], [data-ov-briefing], [data-ov-loose]")).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("overview.png") });
    await launch.locator("[data-ov-board-title]").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/${B}`));
    await page.goBack();
    // Running's footer opens the Running drawer over the page, not Machines (#1626).
    const at = page.url();
    await page.locator("[data-ov-running]").click();
    await expect(page.getByRole("dialog", { name: "Running" }).locator("[data-kit=sheet]")).toBeVisible();
    expect(page.url()).toBe(at);
  });

  test("the old zoom addresses land where their things live: a board on its board, a card in its drawer here (Arugula #1287)", async ({ page }) => {
    await overview(page);
    await page.goto(`/p/${P}/board/${B}`);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/${B}`));
    await page.goto(`/p/${P}/board/${B}/card/row_c`);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/?]*\\?board=${B}&card=row_c$`));
    const drawer = page.locator('[data-board-drawer="row_c"]');
    await expect(drawer).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(drawer).toHaveCount(0);
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/?]*$`));
  });

  test("the boards' views are one read, painted together behind a skeleton, and the page opens no thread (Arugula #1296)", async ({ page }) => {
    const asked: string[] = [];
    page.on("request", (r) => {
      const u = new URL(r.url());
      if (u.pathname.startsWith("/api/") && r.method() !== "OPTIONS") asked.push(`${r.method()} ${u.pathname}`);
    });
    await spyOpened(page);
    let release!: () => void;
    const hold = new Promise<void>((done) => (release = done));
    await overview(page, null, false, undefined, hold);
    // The hub hasn't answered: the list is busy, with no card and no "No open boards".
    await expect(page.locator("[data-ov-boards]")).toHaveAttribute("aria-busy", "true");
    await expect(page.locator("[data-ov-board], [data-ov-empty], [data-ov-quiet]")).toHaveCount(0);
    release();
    // Launch moves; Later is quiet, folded until it's opened.
    await expect(page.locator("[data-ov-board]")).toHaveCount(2);
    await expect(page.locator("[data-ov-boards]")).not.toHaveAttribute("aria-busy");
    await expect(page.locator(`[data-ov-board="${B}"] [data-ov-board-count]`)).toHaveText("1/5");
    await expect(page.locator(`[data-ov-board="${LATER}"] [data-ov-board-count]`)).toHaveText("0/1");
    const mine = (path: RegExp) => asked.filter((a) => path.test(a));
    expect(mine(/^GET \/api\/projects\/[^/]+\/boards\/views$/)).toHaveLength(1);
    expect(mine(/^GET \/api\/boards\//)).toHaveLength(0);
    expect(await opened(page)).toEqual([]);
  });

  test("a board closed this week waits for the open ones' views, so the list draws in one step (Arugula #2043)", async ({ page }) => {
    let release!: () => void;
    const hold = new Promise<void>((done) => (release = done));
    const closed = { ...board("brd_e2e2shipped", "Shipped"), closed_at: Date.now() - 86_400_000 };
    await overview(page, null, false, undefined, hold, [closed]);
    // The list has answered, the views haven't: no row at all, not the closed one alone.
    await expect(page.locator("[data-ov-boards]")).toHaveAttribute("aria-busy", "true");
    await expect.poll(() => page.evaluate(() => performance.getEntriesByType("resource").some((e) => /\/boards$/.test(e.name)))).toBe(true);
    await expect(page.locator("[data-ov-board]")).toHaveCount(0);
    release();
    await expect(page.locator("[data-ov-board]")).toHaveCount(3);
    await expect(page.locator("[data-ov-board][data-closed]")).toHaveCount(1);
  });

  test("until the boards' views land the title line says it's reading them, never 0 working (Arugula #1380)", async ({ page }) => {
    let release!: () => void;
    const hold = new Promise<void>((done) => (release = done));
    await overview(page, null, false, undefined, hold);
    const stats = page.locator("[data-ov-stats]");
    await expect(stats).toHaveText("Reading the boards…");
    await expect(stats).toHaveAttribute("aria-busy", "true");
    release();
    await expect(stats).toHaveText(/^\d+ working · 0 failing · 0 done today$/);
    await expect(stats).not.toHaveAttribute("aria-busy");
  });

  test("a hub without the views route (404) is read board by board, each thread opened, the rows still painted together (Arugula #1296)", async ({ page }) => {
    const asked: string[] = [];
    page.on("request", (r) => {
      const u = new URL(r.url());
      if (u.pathname.startsWith("/api/")) asked.push(`${r.method()} ${u.pathname}`);
    });
    await spyOpened(page);
    await overview(page, null, false, undefined, null);
    await expect(page.locator(`[data-ov-board="${B}"] [data-ov-board-count]`)).toHaveText("1/5");
    await expect(page.locator(`[data-ov-section="still"] [data-ov-board="${LATER}"]`)).toBeVisible();
    expect(asked.filter((a) => a === `GET /api/boards/${B}` || a === `GET /api/boards/${LATER}`).sort()).toEqual([`GET /api/boards/${B}`, `GET /api/boards/${LATER}`].sort());
    expect(await opened(page)).toEqual([B, LATER].sort());
  });


  test("coming back after a short absence reads nothing; after a long one, one read of the boards (Arugula #1297)", async ({ page }) => {
    const asked: string[] = [];
    page.on("request", (r) => {
      const u = new URL(r.url());
      if (u.pathname.startsWith("/api/") && r.method() === "GET") asked.push(u.pathname);
    });
    await overview(page);
    await expect(page.locator("[data-ov-board]")).toHaveCount(2);
    const reads = () => ({
      views: asked.filter((a) => /^\/api\/projects\/[^/]+\/boards\/views$/.test(a)).length,
      boards: asked.filter((a) => a.startsWith("/api/boards/")).length,
    });
    await expect.poll(() => reads().views).toBe(1);
    expect(reads()).toEqual({ views: 1, boards: 0 });
    // The page's clock runs ahead by what the test says: no wait.
    await page.evaluate(() => {
      const w = window as unknown as { __skew: number };
      w.__skew = 0;
      const now = Date.now.bind(Date);
      Date.now = () => now() + w.__skew;
    });
    const show = (state: "hidden" | "visible") =>
      page.evaluate((state) => {
        Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
        document.dispatchEvent(new Event("visibilitychange"));
      }, state);
    const away = async (ms: number) => {
      await show("hidden");
      await page.evaluate((ms) => ((window as unknown as { __skew: number }).__skew += ms), ms);
      await show("visible");
    };
    // Out for 29 s: the live pushes kept running, so nothing is read.
    await away(29_000);
    // A read after it would have been asked by now: the page answers a round trip first.
    await page.evaluate(() => fetch("/api/projects").catch(() => {}));
    expect(reads()).toEqual({ views: 1, boards: 0 });
    // Out for 30 s: one read of every board.
    await away(30_000);
    await expect.poll(() => reads()).toEqual({ views: 2, boards: 0 });
    await page.evaluate(() => fetch("/api/projects").catch(() => {}));
    expect(reads()).toEqual({ views: 2, boards: 0 });
  });

  test("a card's address opens the board's drawer over the Overview, drawing its session live and its question at the top, as on the board", async ({ page }, info) => {
    const { term } = await overview(page, null, true);
    await page.goto(`/p/${P}?board=${B}&card=row_b`);
    const drawer = page.locator('[data-board-drawer="row_b"]');
    const live = drawer.locator("[data-board-drawer-live]");
    await expect(live.locator(`[data-live-slot="${term}"] .xterm`)).toBeVisible({ timeout: 20_000 });
    // The session's question, answered at the drawer's top.
    await page.evaluate(
      ({ term, line }) => fetch(`/api/panes/${term}/send`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: line, enter: true }) }),
      { term, line: `out=$(${cli} ask < ${hookInput}); echo "$out" | grep -o '"Which [a-z ]*?":"[^"]*"'` },
    );
    const ask = drawer.locator("[data-board-drawer-ask]");
    await expect(ask).toBeVisible({ timeout: 20_000 });
    await expect(ask.locator("h3")).toHaveText("Claude Code asks");
    await page.screenshot({ path: info.outputPath("overview-drawer-live.png") });
    await ask.locator('[data-question="0"]').getByRole("radio", { name: /^Blue/ }).click();
    await ask.locator('[data-question="1"]').getByRole("checkbox", { name: /Pear/ }).check();
    await ask.locator('[data-question="2"]').getByRole("radio", { name: /^Cat/ }).click();
    await ask.getByRole("button", { name: "Submit" }).click();
    await expect(ask).toHaveCount(0);
    await expect.poll(() => page.evaluate(async (p) => (await fetch(`/api/panes/${p}/capture?format=text`)).text(), term)).toContain('"Which colour do you prefer?":"Blue"');
  });


  test("the chief of staff is the panel's first tab, pinned: its staff room, its head saying where it runs and whether it's awake (Arugula #1275, #1342)", async ({ page }) => {
    await overview(page);
    const panel = page.locator("[data-kit=panel]");
    await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
    // Chat off: the tab is there, and says rooms come with chat.
    const tab = panel.locator('[data-tab="chief"]');
    // Its ✦, by its name (#1617).
    await expect(tab).toHaveText("✦Chief of staff");
    await expect(panel.locator("[data-panel-chat-off]")).toBeVisible();
    await page.evaluate((P) => {
      const room = { id: "dm_cos", kind: "dm", team: "t", name: "Chief of staff · Arugula", machine: null, machine_name: null, target: null, project: P, with: null, others: [], private: false, last: 1, read: 0, unread: 1, mentions: 0, wants: 1, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: { machine: "m_geek", machine_name: "geek", session: "cos" } };
      const said = [{ seq: 1, at: Date.now() - 60_000, author: "acct_me", name: "Me's agent on geek", text: "3 boards moved since this morning.", quote: null, pane: null, mentions: [], edited: null, deleted: null, imported: null, agent: { machine: "m_geek", machine_name: "geek" }, reactions: [], files: [], pinned: false, also: false }];
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === "/api/chat/rooms/dm_cos/messages") return json({ room, messages: said, more: false });
        return before(input, init);
      };
      const c = (window as unknown as { __chat: { on: boolean | null; rooms: unknown[]; emit(): void } }).__chat;
      c.on = true;
      c.rooms = [...c.rooms, room];
      c.emit();
    }, P);
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(panel.locator('[data-tab-x="chief"]')).toHaveCount(0);
    await expect(panel.locator("[data-tab]").first()).toHaveAttribute("data-tab", "chief");
    await expect(panel.locator('[data-ov-staff="dm_cos"]')).toContainText("3 boards moved since this morning.");
    // Its head (#1342): a machine this page doesn't reach tells only where it runs.
    const head = panel.locator("[data-panel-head]");
    await expect(head).toHaveAttribute("data-panel-head", "Chief of staff");
    await expect(head).toHaveAttribute("data-panel-state", "unknown");
    await expect(head).toContainText("chief of staff");
    await expect(head).toContainText("geek");
    // Led by the project's scratch session on the suite's daemon, which this page reads: idle there, its shell quiet.
    const host = await suiteHost(page);
    await page.evaluate((host) => {
      const c = (window as unknown as { __chat: { rooms: { id: string; lead?: unknown }[]; emit(): void } }).__chat;
      c.rooms = c.rooms.map((r) => (r.id === "dm_cos" ? { ...r, lead: { machine: "m_suite", machine_name: host, session: "scratch" } } : r));
      c.emit();
    }, host);
    await expect(head).toHaveAttribute("data-panel-state", "idle");
    await expect(head).toContainText(host);
    await expect(head.locator('.k-panel-meta[title$="wakes on its own"]')).toHaveCount(1);
    // No session leads it: none.
    await page.evaluate(() => {
      const c = (window as unknown as { __chat: { rooms: { id: string; lead?: unknown }[]; emit(): void } }).__chat;
      c.rooms = c.rooms.map((r) => (r.id === "dm_cos" ? { ...r, lead: undefined } : r));
      c.emit();
    });
    await expect(head).toHaveAttribute("data-panel-state", "none");
    await expect(head).toContainText("no one leads it");
  });

  test("with no staff room in a personal project, the chief of staff's tab is Start, for all of the person's personal projects; a team's project keeps its own (Arugula #1909)", async ({ page }) => {
    await overview(page);
    const panel = page.locator("[data-kit=panel]");
    const mine = { id: P, name: "Arugula", owner: { kind: "personal", account: "a1" } };
    await page.evaluate((mine) => (window as unknown as { __projects(p: unknown[]): void }).__projects([mine]), mine);
    await chatOn(page);
    const start = panel.locator("[data-ov-staff-start]");
    await expect(start.locator("[data-ov-staff-about]")).toContainText("It's your way into Arugula: the agent you talk to the whole time, about anything in your personal projects");
    await expect(start.locator("[data-ov-staff-go]")).toBeVisible();
    // Its home is the one of all the reader's personal projects: its room
    // is in place of Start.
    await page.evaluate(() => {
      const room = { id: "dm_home", kind: "dm", team: null, name: "Chief of staff · Personal", machine: null, machine_name: null, target: null, project: "personal", with: null, others: [], private: false, last: 1, read: 0, unread: 1, mentions: 0, wants: 1, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true };
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === "/api/chat/rooms/dm_home/messages") return json({ room, messages: [], more: false });
        return before(input, init);
      };
      const c = (window as unknown as { __chat: { rooms: unknown[]; emit(): void } }).__chat;
      c.rooms = [...c.rooms, room];
      c.emit();
    });
    await expect(panel.locator('[data-ov-staff="dm_home"]')).toBeVisible();
    await expect(start).toHaveCount(0);
    await page.evaluate(() => {
      const c = (window as unknown as { __chat: { rooms: { id: string }[]; emit(): void } }).__chat;
      c.rooms = c.rooms.filter((r) => r.id !== "dm_home");
      c.emit();
    });
    // Moved into a team: still Start, for that project.
    const team = { ...mine, owner: { kind: "team", id: "t", name: "Crew" } };
    await page.evaluate((team) => {
      const w = window as unknown as { __projects(p: unknown[]): void; __chat: { emit(): void } };
      w.__projects([team]);
      w.__chat.emit();
    }, team);
    await expect(start.locator("[data-ov-staff-about]")).toContainText("It's your way into Arugula: the agent you talk to the whole time, about anything in this project");
    await expect(start.locator("[data-ov-staff-go]")).toBeVisible();
  });

  test("Start in a personal project its machine has no grants over asks once for all it needs there, gives just those, and starts it (Arugula #1944, #2189)", async ({ page }) => {
    await startsWithProjectGrants(page, { kind: "personal", account: "a1" });
  });

  test("Start in a team project its machine has no grants over asks the same, for that project only (Arugula #1944, #1978)", async ({ page }) => {
    test.skip(!TEAM_PROJECT_GRANTS, "a team project's Start asks for the DM grants alone until that's decided");
    await startsWithProjectGrants(page, { kind: "team", id: "t", name: "Crew" });
  });

  test("with chat off, a personal project's chief of staff's tab is still Start, then the home's room control lists; a team's project says chat is off (Arugula #1935)", async ({ page }) => {
    await overview(page);
    const panel = page.locator("[data-kit=panel]");
    const mine = { id: P, name: "Arugula", owner: { kind: "personal", account: "a1" } };
    await page.evaluate((mine) => (window as unknown as { __projects(p: unknown[]): void }).__projects([mine]), mine);
    await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
    const start = panel.locator("[data-ov-staff-start]");
    await expect(start.locator("[data-ov-staff-go]")).toBeVisible();
    await expect(panel.locator("[data-panel-chat-off]")).toHaveCount(0);
    // Control says chat is off, and lists the reader's home all the same.
    await page.evaluate(async () => {
      const room = { id: "dm_home", kind: "dm", team: null, name: "Chief of staff · Personal", machine: null, machine_name: null, target: null, project: "personal", with: null, others: [], private: false, last: 1, read: 0, unread: 1, mentions: 0, wants: 1, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true };
      const said = [{ seq: 1, at: Date.now() - 60_000, author: "acct_me", name: "Me's agent on geek", text: "Your personal projects are quiet.", quote: null, pane: null, mentions: [], edited: null, deleted: null, imported: null, agent: { machine: "m_geek", machine_name: "geek" }, reactions: [], files: [], pinned: false, also: false }];
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        // Only a page that asks for it (`?home=1`): the rest still hear 403 `chat_off`.
        if (url.pathname === "/api/chat" && url.searchParams.get("home") === "1") return json({ rooms: [room], threads_unread: 0, threads_mentions: 0, threads_by_room: [], chat_off: true });
        if (url.pathname === "/api/chat/rooms/dm_home/messages") return json({ room, messages: said, more: false });
        return before(input, init);
      };
      await (window as unknown as { __chat: { check(): Promise<void> } }).__chat.check();
    });
    await expect(panel.locator('[data-ov-staff="dm_home"]')).toContainText("Your personal projects are quiet.");
    await expect(start).toHaveCount(0);
    // Chat stays off for the rest.
    expect(await page.evaluate(() => (window as unknown as { __chat: { on: boolean | null } }).__chat.on)).toBe(false);
    // A team's project: the home isn't its room, and its chat is off.
    await page.evaluate((team) => {
      const w = window as unknown as { __projects(p: unknown[]): void; __chat: { emit(): void } };
      w.__projects([team]);
      w.__chat.emit();
    }, { ...mine, owner: { kind: "team", id: "t", name: "Crew" } });
    await expect(panel.locator("[data-panel-chat-off]")).toBeVisible();
    await expect(start).toHaveCount(0);
  });

  test("with no staff room, the chief of staff's tab is Start: what it does and this computer to run it on; Start calls start_agent there, and the tab becomes its room with its head (Arugula #1341)", async ({ page }) => {
    await overview(page);
    const panel = page.locator("[data-kit=panel]");
    // Chat off: no staff room to have, so no Start.
    await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
    await expect(panel.locator("[data-ov-staff-start]")).toHaveCount(0);
    await chatOn(page);
    const tab = panel.locator('[data-tab="chief"]');
    await expect(tab).toHaveText("✦Chief of staff");
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(panel.locator('[data-tab-x="chief"]')).toHaveCount(0);
    await expect(panel.locator("[data-panel-head]")).toHaveAttribute("data-panel-state", "none");
    const start = panel.locator("[data-ov-staff-start]");
    await expect(start.getByRole("heading")).toHaveText("Meet your chief of staff");
    // The suite's daemon is the only machine, this page's own, and new enough.
    const host = await suiteHost(page);
    await expect(start.locator("[data-ov-staff-machine-one]")).toHaveText(`On ${host} (this computer)`);

    // Start asks the machine, over this page's connection to it, as its owner: start_agent, character cos, in the project.
    const calls: unknown[] = [];
    page.on("request", (r) => void (new URL(r.url()).pathname === "/api/mcp/call" && calls.push(r.postDataJSON())));
    // This daemon has joined no Arugula cloud, so it can't choose the project: it says so, and nothing starts.
    const paneCount = () => page.evaluate(async () => ((await (await fetch("/api/panes")).json()) as unknown[]).length);
    const before = await paneCount();
    await start.locator("[data-ov-staff-go]").click();
    await expect(start.locator("[data-ov-staff-failed]")).toBeVisible();
    await expect(start.locator("[data-ov-staff-failed]")).not.toBeEmpty();
    expect(calls).toEqual([{ tool: "start_agent", arguments: { agent: "claude", character: "cos", recipe: "chief-of-staff", project: P, prompt: "" }, client: "Overview" }]);
    expect(await paneCount()).toBe(before);
    await expect(start.locator("[data-ov-staff-go]")).toBeEnabled();

    // On a joined machine it starts the block and makes it the staff room's lead (#1338): the hub's staff room then has it.
    await page.route("**/api/mcp/call", (r) =>
      r.fulfill({ json: { content: [{ type: "text", text: "Started an agent in %9" }], structuredContent: { block: 9, chief_of_staff: { project: P, session: "scratch", lead: true, said: "It leads your person's staff room in Arugula" } } } }),
    );
    await page.evaluate(
      ({ P, host }) => {
        const room = { id: "dm_cos", kind: "dm", team: "t", name: "Chief of staff · Arugula", machine: null, machine_name: null, target: null, project: P, with: null, others: [], private: false, last: 0, read: 0, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: { machine: "m_suite", machine_name: host, session: "scratch" } };
        const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
        const before = window.fetch;
        window.fetch = async (input, init) => {
          const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
          if (url.pathname === `/api/chat/projects/${P}/staff` && init?.method === "POST") return json(room);
          if (url.pathname === "/api/chat/rooms/dm_cos/messages") return json({ room, messages: [], more: false });
          return before(input, init);
        };
      },
      { P, host },
    );
    await start.locator("[data-ov-staff-go]").click();
    // The tab is the room's now, still first and open, its head saying where the chief of staff runs.
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(panel.locator("[data-tab]").first()).toHaveAttribute("data-tab", "chief");
    await expect(panel.locator("[data-ov-staff-start]")).toHaveCount(0);
    await expect(panel.locator('[data-ov-staff="dm_cos"]')).toBeVisible();
    await expect(panel.locator("[data-panel-head]")).toHaveAttribute("data-panel-state", "idle");
    await expect(panel.locator("[data-panel-head]")).toContainText(host);
    expect(calls).toHaveLength(2);
  });

  test("a chief of staff asleep on an offline machine: its tab offers Run it on another machine, which asks for the grant, starts it on the machine picked and leaves the room led there (Arugula #1453)", async ({ page }) => {
    const { host, head } = await staffRoomOn(page, { machine: "m_pi", machine_name: "pi", session: "Chief of staff · Arugula" });
    const panel = page.locator("[data-kit=panel]");
    await expect(head).toHaveAttribute("data-panel-state", "asleep");
    await expect(head).toContainText("pi is offline");
    // The offer, over the room: the reader's machines online to run it on, this computer first and picked; pi (asleep) not among them.
    await expect(panel.locator('[data-ov-staff="dm_cos"]')).toBeVisible();
    const move = panel.locator('[data-ov-staff-move="pi"]');
    await expect(move).toBeVisible();
    await expect(move).toContainText("the one on pi stands down");
    const machine = move.locator("[data-ov-staff-machine]");
    await expect(machine.locator("option")).toHaveText([`${host} (this computer)`, "laptop"]);
    await expect(machine).toHaveValue(host);
    await expect(move.locator("[data-ov-staff-cannot]")).toHaveCount(0);
    await expect(move.locator("[data-ov-staff-go]")).toHaveText("Run it on another machine");
    // Restart is for one that runs: not while it's asleep. Its ⋯ is there
    // only with Voice, when control lists its character (Arugula #2008).
    const more = panel.locator("[data-panel-head-more]");
    if (await more.count()) {
      await more.click();
      await expect(page.getByRole("menuitem", { name: "Voice" })).toBeVisible();
      await expect(page.getByRole("menuitem", { name: /^Restart/ })).toHaveCount(0);
      await page.keyboard.press("Escape");
    }
    await machine.selectOption("laptop");
    await startsOnLaptop(page, move, head, "It leads your person's staff room in Arugula. Session Chief of staff · Arugula on pi led it before: it's told to stand down");
    await expect(panel.locator('[data-tab="chief"]')).toHaveAttribute("aria-selected", "true");
  });

  test("a staff room no session leads offers the same pick with Start, which starts it on the machine picked and leaves the room led there (Arugula #1472)", async ({ page }) => {
    const { host, head } = await staffRoomOn(page, null);
    const panel = page.locator("[data-kit=panel]");
    await expect(head).toHaveAttribute("data-panel-state", "none");
    // The offer, over the room: the reader's machines online, this computer first and picked; pi (offline) left out, and said so.
    await expect(panel.locator('[data-ov-staff="dm_cos"]')).toBeVisible();
    const move = panel.locator('[data-ov-staff-lead="none"]');
    await expect(move).toBeVisible();
    await expect(move).toContainText("No chief of staff leads this room");
    const machine = move.locator("[data-ov-staff-machine]");
    await expect(machine.locator("option")).toHaveText([`${host} (this computer)`, "laptop"]);
    await expect(machine).toHaveValue(host);
    await expect(move.locator("[data-ov-staff-cannot]")).toHaveText("Not listed: pi (offline).");
    await expect(move.locator("[data-ov-staff-go]")).toHaveText("Start");
    await machine.selectOption("laptop");
    await startsOnLaptop(page, move, head, "It leads your person's staff room in Arugula");
    await expect(panel.locator('[data-tab="chief"]')).toHaveAttribute("aria-selected", "true");
  });

  test("a personal home's staff room no session leads starts it in the tab's project, never in \"personal\", which no grant can be over (Arugula #2419)", async ({ page }) => {
    const { head } = await staffRoomOn(page, null, undefined, true);
    const panel = page.locator("[data-kit=panel]");
    await expect(head).toHaveAttribute("data-panel-state", "none");
    const move = panel.locator('[data-ov-staff-lead="none"]');
    await expect(move).toBeVisible();
    await move.locator("[data-ov-staff-machine]").selectOption("laptop");
    // The grant card names the project, and Allow gives over it and the DMs alone.
    await startsOnLaptop(page, move, head, "It leads your person's staff room in your personal projects");
  });

  test("a first start whose room is listed before start_agent fails says why over the room, with Start again (Arugula #2419)", async ({ page }) => {
    await overview(page);
    const panel = page.locator("[data-kit=panel]");
    await page.evaluate((P) => (window as unknown as { __projects(p: unknown[]): void }).__projects([{ id: P, name: "Arugula", owner: { kind: "personal", account: "a1" } }]), P);
    await chatOn(page);
    await page.evaluate(() => {
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === "/api/chat/rooms/dm_home/messages") return json({ messages: [], more: false });
        return before(input, init);
      };
    });
    // The room is listed before the machine answers (a grant's notice in it does that on control).
    const listRoom = () =>
      page.evaluate(() => {
        const room = { id: "dm_home", kind: "dm", team: null, name: "Chief of staff · Personal", machine: null, machine_name: null, target: null, project: "personal", with: null, others: [], private: false, last: 1, read: 0, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: null };
        const c = (window as unknown as { __chat: { rooms: { id: string }[]; emit(): void } }).__chat;
        if (!c.rooms.some((x) => x.id === room.id)) c.rooms = [...c.rooms, room];
        c.emit();
      });
    const why = "Your chief of staff couldn't start: Claude Code needs Node 20+ on this machine. Install Node (nodejs.org, or `mise use -g node@22`), then start it again. Its block (%3) is closed.";
    await page.route("**/api/mcp/call", async (r) => {
      await listRoom();
      await r.fulfill({ json: { isError: true, content: [{ type: "text", text: why }] } });
    });
    const start = panel.locator("[data-ov-staff-start]");
    await start.locator("[data-ov-staff-go]").click();
    // The tab is the room's now; over it, why it didn't start, and Start to try again.
    const move = panel.locator('[data-ov-staff-lead="none"]');
    await expect(move.locator("[data-ov-staff-failed]")).toHaveText(why);
    await expect(move.locator("[data-ov-staff-go]")).toHaveText("Start");
    await expect(panel.locator('[data-ov-staff="dm_home"]')).toBeVisible();
  });

  test("just started, a staff room whose lead control hasn't named yet offers no second Start, and is read again until it has one (Arugula #2419)", async ({ page }) => {
    const { head } = await staffRoomOn(page, null, undefined, true);
    const panel = page.locator("[data-kit=panel]");
    const move = panel.locator('[data-ov-staff-lead="none"]');
    await expect(move).toBeVisible();
    // Control answers the staff room with no lead the first two times.
    await page.evaluate((P) => {
      const w = window as unknown as { __staffReads: number };
      w.__staffReads = 0;
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === `/api/chat/projects/${P}/staff` && init?.method === "POST" && ++w.__staffReads <= 2) {
          const room = { id: "dm_cos", kind: "dm", team: null, name: "Chief of staff · Arugula", machine: null, machine_name: null, target: null, project: "personal", with: null, others: [], private: false, last: 0, read: 0, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: null };
          return new Response(JSON.stringify(room), { headers: { "Content-Type": "application/json" } });
        }
        return before(input, init);
      };
    }, P);
    await page.route("**/api/grants", (r) => (r.request().method() === "POST" ? r.fulfill({ json: {} }) : r.fulfill({ json: { grants: [] } })));
    await page.route("**/api/mcp/call", (r) => r.fulfill({ json: { content: [{ type: "text", text: "Started an agent in %9" }], structuredContent: { block: 9 } } }));
    await move.locator("[data-ov-staff-go]").click();
    await move.locator("[data-ov-staff-allow]").click();
    // Started, no lead named yet: the room, and no Start over it.
    await expect.poll(() => page.evaluate(() => (window as unknown as { __staffReads: number }).__staffReads)).toBeGreaterThanOrEqual(1);
    await expect(head).toHaveAttribute("data-panel-state", "none");
    await expect(panel.locator("[data-ov-staff-move]")).toHaveCount(0);
    await expect(panel.locator('[data-ov-staff="dm_cos"]')).toBeVisible();
    // Read again, the room has its lead.
    await expect(head).toHaveAttribute("data-panel-state", "idle", { timeout: 15_000 });
    expect(await page.evaluate(() => (window as unknown as { __staffReads: number }).__staffReads)).toBeGreaterThanOrEqual(3);
    await expect(panel.locator("[data-ov-staff-move]")).toHaveCount(0);
  });

  test("a chief of staff that started but never takes the room's lead says why once its grace is over, with Start again (Arugula #2426)", async ({ page }) => {
    const { head } = await staffRoomOn(page, null, undefined, true);
    const panel = page.locator("[data-kit=panel]");
    const move = panel.locator('[data-ov-staff-lead="none"]');
    await expect(move).toBeVisible();
    // Control never names a lead; the page's clock runs ahead by what the test says.
    await page.evaluate((P) => {
      const w = window as unknown as { __skew: number };
      w.__skew = 0;
      const now = Date.now.bind(Date);
      Date.now = () => now() + w.__skew;
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === `/api/chat/projects/${P}/staff` && init?.method === "POST") {
          const room = { id: "dm_cos", kind: "dm", team: null, name: "Chief of staff · Arugula", machine: null, machine_name: null, target: null, project: "personal", with: null, others: [], private: false, last: 0, read: 0, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: null };
          return new Response(JSON.stringify(room), { headers: { "Content-Type": "application/json" } });
        }
        return before(input, init);
      };
    }, P);
    await page.route("**/api/grants", (r) => (r.request().method() === "POST" ? r.fulfill({ json: {} }) : r.fulfill({ json: { grants: [] } })));
    const chief = { project: P, session: "Chief of staff · Arugula", lead: false, said: "It doesn't lead your person's staff room in Arugula (control is away): it tries again on its first turn", lead_why: "control is away" };
    await page.route("**/api/mcp/call", (r) => r.fulfill({ json: { content: [{ type: "text", text: "Started an agent in %9" }], structuredContent: { block: 9, chief_of_staff: chief } } }));
    await move.locator("[data-ov-staff-go]").click();
    await move.locator("[data-ov-staff-allow]").click();
    // Within the grace: no Start over the room, and nothing said.
    await expect(panel.locator("[data-ov-staff-move]")).toHaveCount(0);
    await expect(head).toHaveAttribute("data-panel-state", "none");
    // Past it, nothing leads: why, and Start.
    await page.evaluate(() => ((window as unknown as { __skew: number }).__skew += 31_000));
    await expect(move.locator("[data-ov-staff-failed]")).toHaveText(/^Your chief of staff started on .+, but couldn't lead this room \(control is away\)\. It tries again on its first turn; if nothing leads by then, press Start again\.$/, { timeout: 10_000 });
    await expect(move.locator("[data-ov-staff-go]")).toHaveText("Start");
  });

  test("a post from the chief of staff's composer shows no receipt for the chief of staff while on its way, as control sends it (machine mentioned, session renamed), and one once it has read it; one that names an agent does (Arugula #1751, #1877)", async ({ page }) => {
    await staffRoomOn(page, { machine: "m_laptop", machine_name: "laptop", session: "Chief of staff" });
    // Control, for each post: the lead's `machine:<id>` in its mentions though the text has none,
    // and a status with no session named, its session the daemon's routed one (renamed since).
    await page.evaluate(() => {
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const said: unknown[] = [];
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname !== "/api/chat/rooms/dm_cos/messages") return before(input, init);
        if (init?.method !== "POST") {
          const { room } = (await (await before(input, init)).json()) as { room: { last: number } };
          return json({ room: { ...room, last: said.length }, messages: said, more: false });
        }
        const { text } = JSON.parse(String(init.body)) as { text: string };
        const seq = said.length + 1;
        const named = text.includes("@laptop/lab");
        said.push({
          seq, at: Date.now(), author: "acct_a", name: "Sam", text, quote: null, pane: null, mentions: ["machine:m_laptop"], edited: null, deleted: null, imported: null, agent: null, reactions: [], files: [], pinned: false, also: false,
          mention_status: [named ? { machine: "m_laptop", machine_name: "laptop", for_session: "lab", session: "lab", state: "delivered" } : { machine: "m_laptop", machine_name: "laptop", session: "chief-of-staff-2", state: seq === 1 ? "working" : "read" }],
        });
        return json({ seq, mentions: ["machine:m_laptop"], unreached: [] });
      };
    });
    const panel = page.locator("[data-kit=panel]");
    const room = panel.locator('[data-ov-staff="dm_cos"]');
    await expect(panel.locator(".k-composer-to")).toHaveText("staff room · laptop");
    const composer = panel.locator("textarea");
    for (const text of ["What merged today?", "Thanks.", "@laptop/lab rerun the lab too."]) {
      await composer.fill(text);
      await composer.press("Enter");
      await expect(composer).toHaveValue("");
    }
    await expect(room.locator('[data-msg="3"]')).toBeVisible();
    await expect(room.locator('[data-msg="1"] .receipt-icon')).toHaveCount(0);
    await expect(room.locator('[data-msg="2"] .receipt-icon')).toHaveAttribute("data-tone", "quiet");
    await expect(room.locator('[data-msg="3"] .receipt-icon')).toHaveAttribute("data-receipt", "1");
  });

  test("a running chief of staff has Restart in its ⋯: after one confirm it starts a new one on the same machine through Start's path, closes nothing itself, and the room ends led by the new block (Arugula #1500, #1793)", async ({ page }, info) => {
    const { head } = await staffRoomOn(page, { machine: "m_laptop", machine_name: "laptop", session: "old chief" });
    const panel = page.locator("[data-kit=panel]");
    await expect(head).toHaveAttribute("data-panel-state", "idle");
    await expect(head).toContainText("laptop");
    // Chat is its room, Agent its lead (Arugula #2387); it opens on Chat.
    await expect(panel.locator("[data-panel-view]")).toHaveText(["Chat", "Agent"]);
    await expect(panel.locator('[data-panel-view="chat"]')).toHaveAttribute("aria-pressed", "true");
    // Restart isn't a line of its own over the room: it's in the head's ⋯.
    const restart = panel.locator('[data-ov-staff-restart="laptop"]');
    await expect(restart).toHaveCount(0);
    await page.screenshot({ path: info.outputPath("panel-chief.png") });
    await expect(panel.locator("[data-ov-staff-move]")).toHaveCount(0);
    const calls: { tool: string; arguments: unknown }[] = [];
    await page.route("**/api/mcp/call", (r) => {
      calls.push(r.request().postDataJSON());
      return r.fulfill({ json: { content: [{ type: "text", text: "Started an agent in %9" }], structuredContent: { block: 9, chief_of_staff: { project: P, session: "Chief of staff · Arugula", lead: true, said: "It leads your person's staff room in Arugula", closed: [4] } } } });
    });
    await page.route("**/api/grants", (r) => r.fulfill({ json: r.request().method() === "POST" ? {} : { grants: [] } }));
    const lead = () => page.evaluate(() => (window as unknown as { __chat: { rooms: { staff?: boolean; lead: { session: string; machine_name: string } }[] } }).__chat.rooms.find((x) => x.staff)!.lead);
    // One confirm first: Cancel starts nothing.
    await panel.locator("[data-panel-head-more]").click();
    await page.getByRole("menuitem", { name: /^Restart/ }).click();
    await expect(restart.locator("[data-ov-staff-confirm]")).toContainText("Restart your chief of staff?");
    await page.screenshot({ path: info.outputPath("panel-chief-restart.png") });
    await restart.locator("[data-ov-staff-restart-cancel]").click();
    await expect(restart.locator("[data-ov-staff-confirm]")).toHaveCount(0);
    expect(calls).toHaveLength(0);
    await panel.locator("[data-panel-head-more]").click();
    await page.getByRole("menuitem", { name: /^Restart/ }).click();
    await restart.locator("[data-ov-staff-restart-go]").click();
    await restart.locator("[data-ov-staff-allow]").click();
    await expect.poll(() => calls.map((c) => c.tool)).toEqual(["start_agent"]);
    expect(calls[0].arguments).toEqual({ agent: "claude", character: "cos", recipe: "chief-of-staff", project: P, prompt: "" });
    expect(await page.evaluate(() => (window as unknown as { __asked: string[] }).__asked)).toEqual(["laptop"]);
    await expect.poll(lead).toEqual({ machine: "m_laptop", machine_name: "laptop", session: "Chief of staff · Arugula" });
    await expect(head).toHaveAttribute("data-panel-state", "idle");
    await expect(restart).toHaveCount(0);
    await panel.locator("[data-panel-head-more]").click();
    await expect(page.getByRole("menuitem", { name: /^Restart/ })).toBeEnabled();
  });

  test("a chief of staff running without the grants it needs asks for all of them on one card; Permissions in its ⋯ switches one off, which stays off, and on again (Arugula #2189, #2168)", async ({ page }, info) => {
    // Control's grants for the reader, as Allow and the switches change them.
    const grants: { id: string; subject: unknown; power: string; scope: { kind: string; id?: string }; live: boolean; revoked_at?: number }[] = [];
    const given: unknown[] = [];
    const revoked: string[] = [];
    await page.route("**/api/grants", (r) => {
      if (r.request().method() !== "POST") return r.fulfill({ json: { grants } });
      const g = r.request().postDataJSON() as { daemon: string; power: string; scope: { kind: string; id?: string } };
      given.push(g);
      grants.push({ id: `g${grants.length}`, subject: { kind: "daemon", id: g.daemon, name: "laptop" }, power: g.power, scope: g.scope.kind === "account" ? { kind: "account", id: "acct_a" } : g.scope, live: true });
      return r.fulfill({ json: {} });
    });
    await page.route("**/api/grants/*/revoke", (r) => {
      const id = decodeURIComponent(new URL(r.request().url()).pathname.split("/")[3]!);
      revoked.push(id);
      const g = grants.find((x) => x.id === id)!;
      g.live = false;
      g.revoked_at = 1;
      return r.fulfill({ json: {} });
    });
    // Started by an agent (start_agent, character cos): it leads, with no grant given.
    const { head } = await staffRoomOn(page, { machine: "m_laptop", machine_name: "laptop", session: "Chief of staff · Arugula" });
    const panel = page.locator("[data-kit=panel]");
    await expect(head).toHaveAttribute("data-panel-state", "idle");
    // Start's one card, over its room: everything its template needs, on by default.
    const needs = panel.locator('[data-ov-staff-needs="laptop"]');
    await expect(needs).toContainText("Your chief of staff works in");
    await expect(needs).toContainText("as you, from laptop.");
    // One line and Allow; what it gives folds behind "What it can do" (Arugula #2420).
    await expect(needs.locator("[data-ov-staff-what]")).not.toHaveAttribute("open", "");
    await needs.locator("[data-ov-staff-what] summary").click();
    await expect(needs.locator("[data-ov-staff-gives] li")).toHaveCount(8);
    await page.screenshot({ path: info.outputPath("panel-chief-needs.png") });
    await needs.locator("[data-ov-staff-allow]").click();
    await expect(needs).toHaveCount(0);
    // Reads and writes boards, posts, files issues and writes Docs: as the reader, for laptop only.
    const scope = (g: unknown) => (g as { scope: { kind: string } }).scope.kind;
    expect(new Set(given.map((g) => (g as { daemon: string }).daemon))).toEqual(new Set(["m_laptop"]));
    expect(given.filter((g) => scope(g) === "account").map((g) => (g as { power: string }).power)).toEqual(["threads.read", "threads.post"]);
    expect(given.filter((g) => scope(g) === "project").map((g) => (g as { power: string }).power)).toEqual(["threads.read", "threads.post", "issues.write", "docs.write", "boards.read", "boards.write"]);
    // Permissions, in its ⋯: a switch for each, all on.
    await panel.locator("[data-panel-head-more]").click();
    await page.getByRole("menuitem", { name: /^Permissions/ }).click();
    const perms = panel.locator('[data-ov-staff-grants="laptop"]');
    const boards = perms.locator('[data-ov-staff-perm="project/boards.write"] [role=switch]');
    await expect(perms.locator("[role=switch]")).toHaveCount(8);
    await expect(perms.locator('[role=switch][aria-checked="true"]')).toHaveCount(8);
    await expect(boards).toContainText("Work on boards in");
    await page.screenshot({ path: info.outputPath("panel-chief-permissions.png") });
    // It says plainly they're the machine's grants, for all its agents.
    await expect(perms.locator("[data-ov-staff-perms-scope]")).toContainText("Each applies to all of laptop's agents in");
    // Off asks first, naming who else loses it; Keep it revokes nothing.
    const confirm = perms.locator('[data-ov-staff-perm-confirm="project/boards.write"]');
    await boards.click();
    await expect(confirm).toContainText("for all of laptop's agents? Its chief of staff, board leads and issue agents there all lose it.");
    await confirm.locator("[data-ov-staff-perm-keep]").click();
    await expect(confirm).toHaveCount(0);
    await expect(boards).toHaveAttribute("aria-checked", "true");
    expect(revoked).toEqual([]);
    // Switch off: that one grant is revoked, and the tab doesn't ask for it again.
    await boards.click();
    await page.screenshot({ path: info.outputPath("panel-chief-switch-off.png") });
    await confirm.locator("[data-ov-staff-perm-off]").click();
    await expect(boards).toHaveAttribute("aria-checked", "false");
    expect(revoked).toEqual([grants.find((g) => g.power === "boards.write")!.id]);
    await expect(perms.locator('[role=switch][aria-checked="true"]')).toHaveCount(7);
    await expect(needs).toHaveCount(0);
    // On again: given again.
    const before = given.length;
    await boards.click();
    await expect(boards).toHaveAttribute("aria-checked", "true");
    expect(given.slice(before)).toEqual([{ daemon: "m_laptop", power: "boards.write", scope: { kind: "project", id: P } }]);
  });

  test("Voice in the chief of staff's ⋯ shows its template's voice, picks another through control, and goes back to the default (Arugula #2008)", async ({ page }, info) => {
    const row = { id: "chr_mine", template: "cos", zone: "team:t", project: P, session: "Chief of staff · Arugula", owner: "account:a", owner_name: "Ana", mine: true };
    await page.route(`**/api/projects/${P}/characters`, (r) => r.fulfill({ json: { characters: [row] } }));
    const puts: unknown[] = [];
    let refuse = false;
    await page.route("**/api/characters/chr_mine/voice", (r) => {
      puts.push(r.request().postDataJSON());
      if (refuse) return r.fulfill({ status: 422, json: { error: "\"kokoro:x\" isn't one of kokoro's English voices" } });
      return r.fulfill({ json: r.request().postDataJSON() });
    });
    await staffRoomOn(page, { machine: "m_laptop", machine_name: "laptop", session: "old chief" });
    const panel = page.locator("[data-kit=panel]");
    const voice = async () => {
      await panel.locator("[data-panel-head-more]").click();
      await page.getByRole("menuitem", { name: "Voice" }).click();
    };
    await voice();
    const sub = page.getByRole("group", { name: "Voice" });
    await expect(sub.getByRole("menuitemradio", { checked: true })).toHaveText(/Default: Heart · American, female/);
    await page.screenshot({ path: info.outputPath("panel-chief-voice.png") });
    await sub.getByRole("menuitemradio", { name: /George · British, male/ }).click();
    await expect.poll(() => puts).toEqual([{ voice: "kokoro:bm_george" }]);
    await voice();
    await expect(sub.getByRole("menuitemradio", { checked: true })).toHaveText(/George · British, male/);
    await sub.getByRole("menuitemradio", { name: /^Default/ }).click();
    await expect.poll(() => puts).toEqual([{ voice: "kokoro:bm_george" }, { voice: null }]);
    // One control refuses says why, over the room.
    refuse = true;
    await voice();
    await sub.getByRole("menuitemradio", { name: /Lily/ }).click();
    await expect(panel.locator("[data-ov-staff-voice-failed]")).toContainText("Its voice didn't change");
  });

  test("a chief of staff in a terminal: its tab reads Chat / Agent, opens on Chat, and v shows its terminal live (#1793, Arugula #2387)", async ({ page }, info) => {
    await staffRoomOn(page, null, ({ host, term }) => ({ machine: "m_suite", machine_name: host, session: "chief in a terminal", pane: term }));
    const panel = page.locator("[data-kit=panel]");
    await expect(panel.locator("[data-panel-view]")).toHaveText(["Chat", "Agent"], { timeout: 20_000 });
    await expect(panel.locator('[data-panel-view="chat"]')).toHaveAttribute("aria-pressed", "true");
    await expect(panel.locator('[data-ov-staff="dm_cos"]')).toBeVisible();
    await page.screenshot({ path: info.outputPath("panel-chief-chat.png") });
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("v");
    await expect(panel.locator('[data-panel-view="agent"]')).toHaveAttribute("aria-pressed", "true");
    await expect(panel.locator("[data-kit=well] [data-panel-terminal] .xterm")).toBeVisible({ timeout: 20_000 });
    await panel.locator('[data-panel-view="chat"]').click();
    await expect(panel.locator('[data-ov-staff="dm_cos"]')).toBeVisible();
  });

  test("a Restart that fails to start says why and leaves the room led by the running chief of staff (Arugula #1500)", async ({ page }) => {
    const { head } = await staffRoomOn(page, { machine: "m_laptop", machine_name: "laptop", session: "old chief" });
    const panel = page.locator("[data-kit=panel]");
    const restart = panel.locator('[data-ov-staff-restart="laptop"]');
    const calls: { tool: string }[] = [];
    await page.route("**/api/mcp/call", (r) => {
      calls.push(r.request().postDataJSON());
      return r.fulfill({ json: { isError: true, content: [{ type: "text", text: "no agent adapter here" }] } });
    });
    await page.route("**/api/grants", (r) => r.fulfill({ json: r.request().method() === "POST" ? {} : { grants: [] } }));
    await panel.locator("[data-panel-head-more]").click();
    await page.getByRole("menuitem", { name: /^Restart/ }).click();
    await restart.locator("[data-ov-staff-restart-go]").click();
    await restart.locator("[data-ov-staff-allow]").click();
    await expect(restart.locator("[data-ov-staff-failed]")).toHaveText("no agent adapter here");
    expect(calls.map((c) => c.tool)).toEqual(["start_agent"]);
    const session = await page.evaluate(() => (window as unknown as { __chat: { rooms: { staff?: boolean; lead: { session: string } }[] } }).__chat.rooms.find((x) => x.staff)!.lead.session);
    expect(session).toBe("old chief");
    await expect(head).toHaveAttribute("data-panel-state", "idle");
    await expect(head).toContainText("laptop");
  });

  test("a proposal's message in the staff room is its card in the staff tab; answered, a line (Arugula #1278)", async ({ page }) => {
    await overview(page);
    await proposing(page, START);
    const staff = page.locator('[data-ov-staff="dm_cos"]');
    const card = staff.locator('[data-proposal="prp_start"]');
    await expect(card).toHaveAttribute("data-ask", "2");
    await expect(card.locator("[data-proposal-approve]")).toBeVisible();
    // Its plain text is only the fallback.
    await expect(staff).not.toContainText("Your chief of staff asks to start an agent");
    await expect(page.locator('[data-kit=panel] [data-tab="chief"]')).toHaveAttribute("aria-selected", "true");
    await card.locator("[data-proposal-approve]").click();
    const done = staff.locator('[data-proposal="prp_start"][data-ask-state="answered"]');
    await expect(done).toHaveText("Sam approved: Started a session on #12. Its session");
    await expect(done.locator("[data-proposal-started]")).toHaveAttribute("href", /ses_started/);
  });

  test("a card its agent withdrew reads withdrawn, not approved (Arugula #1513)", async ({ page }) => {
    await overview(page);
    await proposing(page, START, "cancelled");
    const done = page.locator('[data-ov-staff="dm_cos"] [data-proposal="prp_start"]');
    await expect(done).toHaveAttribute("data-proposal-state", "cancelled");
    await expect(done).toHaveText("Its agent withdrew it.");
    await expect(done.locator("[data-proposal-approve]")).toHaveCount(0);
  });

  test("a start's long prompt is chat's Markdown in a capped box that scrolls, after its Why, with Show all (Arugula #1885)", async ({ page }) => {
    await overview(page);
    const steps = Array.from({ length: 14 }, (_, i) => `${i + 1}. Step ${i + 1}: read \`crates/mux/src/pane.rs\` and say what the **${i + 1}th** check covers, then move on.`).join("\n");
    const prompt = [
      "**Goal:** fix the installer so `arugulad install` works on a fresh box.",
      "",
      "- Read [the issue](https://example.com/issues/12) first",
      "- Keep the change small",
      "",
      steps,
      "",
      "```sh",
      "just e2e-spec e2e/install.spec.ts",
      "```",
      "",
      'Raw HTML stays text: <img src=x onerror="window.__pwned=1">',
    ].join("\n");
    expect(prompt.length).toBeGreaterThan(1500);
    await proposing(page, { ...START, prompt } as unknown as typeof START);
    const card = page.locator('[data-ov-staff="dm_cos"] [data-proposal="prp_start"]');
    const why = card.locator("[data-need-why] [data-need-body]");
    const box = card.locator("[data-proposal-prompt] .proposal-prompt-box");
    await expect(why).toHaveText("Nobody works on it and the release waits on it.");
    // Why first, outside the prompt's box.
    await expect(box.locator("[data-need-why]")).toHaveCount(0);
    expect((await why.boundingBox())!.y).toBeLessThan((await box.boundingBox())!.y);
    // Chat's renderer, with its sanitising: no raw HTML.
    await expect(box.locator(".md strong").first()).toHaveText("Goal:");
    await expect(box.locator(".md ol > li")).toHaveCount(14);
    await expect(box.locator('.md a[href="https://example.com/issues/12"]')).toHaveText("the issue");
    await expect(box.locator(".md pre")).toContainText("just e2e-spec e2e/install.spec.ts");
    await expect(box.locator("img")).toHaveCount(0);
    await expect(box).toContainText('<img src=x onerror="window.__pwned=1">');
    expect(await page.evaluate(() => (window as unknown as { __pwned?: number }).__pwned)).toBeUndefined();
    // Capped at about 12 lines, and it scrolls.
    const sizes = () => box.evaluate((el) => ({ client: el.clientHeight, scroll: el.scrollHeight, line: parseFloat(getComputedStyle(el).fontSize) * 1.5, overflow: getComputedStyle(el).overflowY }));
    const capped = await sizes();
    expect(capped.overflow).toBe("auto");
    expect(capped.client).toBeLessThan(capped.line * 13 + 14);
    expect(capped.client).toBeGreaterThan(capped.line * 10);
    expect(capped.scroll).toBeGreaterThan(capped.client);
    // Show all lifts the cap; Show less puts it back.
    const all = card.locator("[data-proposal-prompt-all]");
    await expect(all).toHaveText("Show all");
    await all.click();
    await expect(all).toHaveText("Show less");
    await expect(all).toHaveAttribute("aria-expanded", "true");
    const open = await sizes();
    expect(open.client).toBe(open.scroll);
    await all.click();
    await expect(all).toHaveText("Show all");
    await expect(card.locator("[data-proposal-approve]")).toBeVisible();
  });

  test("a start's short prompt has no Show all (Arugula #1885)", async ({ page }) => {
    await overview(page);
    await proposing(page, { ...START, prompt: "Fix it with `just fix`." } as unknown as typeof START);
    const card = page.locator('[data-ov-staff="dm_cos"] [data-proposal="prp_start"]');
    await expect(card.locator("[data-proposal-prompt] .md code")).toHaveText("just fix");
    await expect(card.locator("[data-proposal-prompt-all]")).toHaveCount(0);
  });

  test("a card on a machine with remote input off says so before Approve, and what turns it on; Approve stays (Arugula #1860)", async ({ page }) => {
    await overview(page);
    const offStart = { ...START, remote_input_off: "geek" };
    await proposing(page, offStart);
    const card = page.locator('[data-ov-staff="dm_cos"] [data-proposal="prp_start"]');
    await expect(card.locator('[data-proposal-input-off="geek"]')).toHaveText("Remote input is off on geek; arugulad sharing remote-input on there turns it on");
    await expect(card.locator("[data-proposal-input-off] code")).toHaveText("arugulad sharing remote-input on");
    await expect(card.locator("[data-proposal-approve]")).toBeVisible();
  });

  test("a Lead this board card says which of its machines have remote input off: its lead's, and where no issue agent starts (Arugula #1860)", async ({ page }) => {
    await overview(page);
    const offRun = { ...RUN, run: { ...RUN.run, checkouts: [{ machine: "m_geek", repo: "acme/app", remote_input_off: true }, { machine: "m_mini", remote_input_off: true }] } };
    await proposing(page, offRun);
    const card = page.locator('[data-ov-staff="dm_cos"] [data-proposal="prp_run"]');
    await expect(card.locator('[data-proposal-input-off="geek"]')).toHaveText("Remote input is off on geek; arugulad sharing remote-input on there turns it on");
    await expect(card.locator('[data-proposal-input-off="jake-mini"]')).toHaveText("Remote input is off on jake-mini: no issue agent starts there; arugulad sharing remote-input on there turns it on");
    await expect(card.locator("[data-proposal-approve]")).toBeVisible();
  });

  // The work and the right stand apart (Arugula #2386): the gutter between
  // them is wider than the gap between cards, and the cards keep theirs.
  for (const width of [1440, 1280]) {
    test(`at ${width}, the gutter beside the work is wider than the cards' gap, which stays the kit's`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await overview(page);
      await expect(page.locator("[data-ov-side] .k-panel")).toBeVisible();
      const m = await page.evaluate(() => {
        const box = (s: string) => document.querySelector(s)!.getBoundingClientRect();
        const kit = parseFloat(getComputedStyle(document.querySelector(".ov")!).rowGap);
        const title = box("[data-ov-main] .ov-title"), needs = box("[data-ov-main] .k-needs-list");
        return { kit, gutter: box("[data-ov-side]").left - box("[data-ov-main]").right, work: needs.top - title.bottom };
      });
      expect(m.kit).toBe(12);
      expect(m.work).toBe(m.kit);
      expect(m.gutter).toBeGreaterThan(m.kit);
    });
  }

test("the team's faces are in the header while chat is on", async ({ page }) => {
    await overview(page);
    await expect(page.locator("[data-project-faces]")).toHaveCount(0);
    await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
    await page.evaluate(() => {
      const c = (window as unknown as { __chat: { on: boolean | null; emit(): void } }).__chat;
      c.on = true;
      c.emit();
    });
    const faces = page.locator(`[data-project-home="${P}"] [data-ov-title] [data-project-faces]`);
    await expect(faces.locator("[data-project-face]")).toHaveCount(2);
    await expect(faces.locator('[data-project-face="acct_b"]')).toHaveAttribute("title", "Jo");
  });
});

test.describe("on a phone", () => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
  test.use({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch });

  // One pane at a time, as a machine's (Arugula #1714): Home first (Arugula #1813), then the chief of staff, Boards a swipe or two on.
  test("the Overview is one column, its first pane first", async ({ page }, info) => {
    await overview(page);
    const ov = page.locator("[data-overview]");
    await expect(ov).toHaveClass(/phone/);
    await expect(page.locator("[data-ov-pager]")).toHaveAttribute("data-ov-pager", OV_FIRST);
    await ovView(page, "Chief of staff");
    await expect(page.locator("[data-kit=panel]")).toBeVisible();
    await ovView(page, "Boards");
    await expect(page.locator(`[data-ov-board="${B}"]`)).toBeVisible();
    const fits = await ov.evaluate((e) => e.scrollWidth <= e.clientWidth);
    expect(fits).toBe(true);
    await page.screenshot({ path: info.outputPath("overview-phone.png") });
  });
});

/** #1944: Start in project P, `owner`'s, where the suite's machine holds its
 * DM grants but none over P: one card listing exactly P's two conversation
 * grants; Allow gives just those, then start_agent, and the tab is the room. */
async function startsWithProjectGrants(page: Page, owner: unknown) {
  await page.route("**/api/hosts", async (r) => {
    const list = (await (await r.fetch()).json()) as { this: string; hosts: unknown[] };
    await r.fulfill({ json: { ...list, hosts: [...list.hosts, { name: list.this, id: "m_suite", urls: [], transport: "tailnet", added_ms: 0, last_seen_ms: null }] } });
  });
  await overview(page);
  const host = await suiteHost(page);
  const panel = page.locator("[data-kit=panel]");
  const mine = { id: P, name: "Factorio mods", owner };
  await page.evaluate((mine) => (window as unknown as { __projects(p: unknown[]): void }).__projects([mine]), mine);
  // Its DM grants were given before (another personal project's Start); none over this project.
  const dm = (power: string) => ({ id: `g_${power}`, subject: { kind: "daemon", id: "m_suite", name: host }, power, scope: { kind: "account", id: "a1" }, live: true });
  const other = (power: string) => ({ ...dm(power), id: `g_o_${power}`, scope: { kind: "project", id: "prj_other" } });
  const given: unknown[] = [];
  await page.route("**/api/grants", (r) => {
    if (r.request().method() !== "POST") return r.fulfill({ json: { grants: [dm("threads.read"), dm("threads.post"), other("threads.read"), other("threads.post")] } });
    given.push(r.request().postDataJSON());
    return r.fulfill({ json: {} });
  });
  const calls: unknown[] = [];
  await page.route("**/api/mcp/call", (r) => {
    calls.push(r.request().postDataJSON());
    return r.fulfill({ json: { content: [{ type: "text", text: "Started an agent in %9" }], structuredContent: { block: 9, chief_of_staff: { project: P, session: "Chief of staff · Personal", lead: true, said: "It leads your person's staff room" } } } });
  });
  await page.evaluate(
    ({ P, host }) => {
      const room = { id: "dm_home", kind: "dm", team: null, name: "Chief of staff · Personal", machine: null, machine_name: null, target: null, project: P, with: null, others: [], private: false, last: 0, read: 0, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: { machine: "m_suite", machine_name: host, session: "Chief of staff · Personal" } };
      const json = (body: unknown) => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        if (url.pathname === `/api/chat/projects/${P}/staff` && init?.method === "POST") return json(room);
        if (url.pathname === "/api/chat/rooms/dm_home/messages") return json({ room, messages: [], more: false });
        return before(input, init);
      };
    },
    { P, host },
  );
  await chatOn(page);
  const start = panel.locator("[data-ov-staff-start]");
  await start.locator("[data-ov-staff-go]").click();
  // One card, in words: no command, no trip to Settings first.
  const card = start.locator(`[data-ov-staff-grant="${host}"]`);
  await expect(card).toContainText(`Your chief of staff works in Factorio mods as you, from ${host}.`);
  await expect(card.locator("[data-ov-staff-allow]")).toHaveText("Start");
  // The list is one click away, folded behind "What it can do" (Arugula #2420).
  await expect(card.locator("[data-ov-staff-gives]")).toBeHidden();
  await card.locator("[data-ov-staff-what] summary").click();
  await expect(card).not.toContainText("arugula grants");
  // It lists exactly what Allow gives: everything it needs over this project
  // (Arugula #2189), not the DMs' it has.
  await expect(card.locator("[data-ov-staff-gives] li")).toHaveText([
    "Read threads in Factorio mods",
    "Post to threads in Factorio mods",
    "File and change issues in Factorio mods",
    "Write Docs in Factorio mods",
    "Read boards in Factorio mods",
    "Work on boards in Factorio mods",
  ]);
  expect(calls).toHaveLength(0);
  await card.locator("[data-ov-staff-allow]").click();
  await expect.poll(() => calls).toEqual([{ tool: "start_agent", arguments: { agent: "claude", character: "cos", recipe: "chief-of-staff", project: P, prompt: "" }, client: "Overview" }]);
  // Exactly its template's powers over this project, for this machine: nothing over other projects.
  expect(given).toEqual(["threads.read", "threads.post", "issues.write", "docs.write", "boards.read", "boards.write"].map((power) => ({ daemon: "m_suite", power, scope: { kind: "project", id: P } })));
  await expect(panel.locator("[data-ov-staff-start]")).toHaveCount(0);
  await expect(panel.locator('[data-ov-staff="dm_home"]')).toBeVisible();
  await expect(panel.locator("[data-panel-head]")).toHaveAttribute("data-panel-state", "idle");
}
