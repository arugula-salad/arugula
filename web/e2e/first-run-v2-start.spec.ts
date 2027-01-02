// First run v2's start (Arugula #2450), on the app's frame
// (app-frame-page.tsx) over the suite's daemon, as first-run-v2-chief.spec.ts
// opens it, but with no staff room yet. With the switch on, the chief of
// staff starts by itself, with no Start and no grant card, and its hello
// shows; a reload or a second window mid-start starts no second one. With
// Claude Code not installed or not signed in, one plain step says what to
// run, and it starts by itself once Claude Code is ready. With the switch
// off, Start is today's.
import { expect, test, type BrowserContext, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { reset } from "./helpers";
import { P, serve } from "./overview-fixture";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const HELLO = "Hi, I'm your chief of staff. What are you working on?";

/** What the suite's daemon is faked to say and was asked, for every page of the test. */
interface Fake {
  /** `GET /api/agents/adapters`' Claude Code; null, none (a daemon from before #2450). */
  claude: { found: boolean; signed_in: boolean } | null;
  /** Its adapter's state, when not the daemon's own: no_node, with the Node there is. */
  node?: { state: string; node: string | null };
  calls: unknown[];
  given: unknown[];
  /** How long start_agent takes to answer. */
  slow: number;
}

/** The daemon's side: its id in the fleet, its grants, its adapters and start_agent. */
async function fake(ctx: BrowserContext, f: Fake) {
  await ctx.route("**/api/hosts", async (r) => {
    const list = (await (await r.fetch()).json()) as { this: string; hosts: unknown[] };
    await r.fulfill({ json: { ...list, hosts: [...list.hosts, { name: list.this, id: "m_suite", urls: [], transport: "tailnet", added_ms: 0, last_seen_ms: null }] } });
  });
  await ctx.route("**/api/grants", (r) => {
    if (r.request().method() !== "POST") return r.fulfill({ json: { grants: [] } });
    f.given.push(r.request().postDataJSON());
    return r.fulfill({ json: {} });
  });
  await ctx.route("**/api/agents/adapters", async (r) => {
    const real = (await (await r.fetch()).json()) as { adapters: { kind: string }[] };
    // null: a daemon from before the readout.
    const claude = (a: { kind: string }) => ({ ...a, ...(f.node ?? {}), claude: f.claude ?? undefined });
    await r.fulfill({ json: { adapters: real.adapters.map((a) => (a.kind === "claude" ? claude(a) : a)) } });
  });
  await ctx.route("**/api/mcp/call", async (r) => {
    f.calls.push(r.request().postDataJSON());
    await new Promise((d) => setTimeout(d, f.slow));
    // The staff room exists, led, from here on: every page of the test reads it.
    for (const p of ctx.pages()) await p.evaluate(() => localStorage.setItem("e2e.started", "1")).catch(() => {});
    return r.fulfill({ json: { content: [{ type: "text", text: "Started an agent in %9" }], structuredContent: { block: 9, chief_of_staff: { project: P, session: "Chief of staff", lead: true, said: "It leads your person's staff room" } } } });
  });
}

/** The app at the reader's personal project, the switch `on` or off, with
 * no staff room until start_agent has answered. `again`: a second window,
 * on the daemon as the first left it. */
async function open(page: Page, on: boolean, again = false) {
  if (!again) await reset(page);
  await serve(page);
  const body = await fixturePage("./app-frame-page.tsx", { appLast: true });
  await page.route(new RegExp(`/p/${P}`), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.addInitScript(
    ({ P, on }) => {
      const w = window as unknown as { __projectList: unknown[]; __inbox: unknown[] };
      w.__projectList = [{ id: P, name: "Default", owner: { kind: "personal" }, team: null }];
      w.__inbox = [];
      if (on) Object.assign(window, { __arugulaApp: { name: "Arugula app on test-mac", signedIn: true, firstRunV2: true } });
    },
    { P, on },
  );
  await page.goto(`/p/${P}`);
  await loaded(page);
}

/** Once the page is up: its staff room answered in the page (over the
 * fixture's chat, as first-run-v2-chief.spec.ts does), the suite's daemon
 * dialled (as overview-fixture.ts does), and chat on. */
async function loaded(page: Page) {
  await page.waitForFunction(() => !!(window as unknown as { __app?: unknown; __chat?: unknown }).__app && !!(window as unknown as { __chat?: unknown }).__chat);
  await page.evaluate(
    ({ P, HELLO }) => {
      const room = { id: "dm_cos", kind: "dm", team: null, name: "Chief of staff", machine: null, machine_name: null, target: null, project: "personal", with: null, others: [], private: false, last: 1, read: 1, unread: 0, mentions: 0, wants: 0, muted: false, level: "all", level_own: false, archived: false, writable: true, topic: "", description: "", pins: 0, topic_writable: true, staff: true, lead: { machine: "m_suite", machine_name: "suite", session: "Chief of staff" } };
      const hello = { seq: 1, at: Date.now(), author: "acct_a", name: "Sam's agent on suite", text: HELLO, quote: null, pane: null, mentions: [], edited: null, deleted: null, imported: null, agent: { machine: "m_suite", machine_name: "suite" }, reactions: [], files: [], pinned: false };
      const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
      const before = window.fetch;
      window.fetch = async (input, init) => {
        const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, location.href);
        // Led once start_agent has answered, in any window of the test.
        const started = localStorage.getItem("e2e.started") === "1";
        if (url.pathname === `/api/chat/projects/${P}/staff` && init?.method === "POST") return started ? json(room) : json({ error: "no staff room yet" }, 404);
        if (url.pathname === "/api/chat/rooms/dm_cos/messages") return json({ room, messages: [hello], more: false });
        return before(input, init);
      };
    },
    { P, HELLO },
  );
  await page.evaluate(() => (window as unknown as { __app: { show(): void } }).__app.show());
  await expect.poll(() => page.evaluate(() => (window as unknown as { __app?: { client: { state: unknown } } }).__app?.client.state !== null)).toBe(true);
  await page.waitForFunction(() => (window as unknown as { __chat?: { on: boolean | null } }).__chat?.on === false);
  await page.evaluate(() => {
    const c = (window as unknown as { __chat: { on: boolean | null; emit(): void } }).__chat;
    c.on = true;
    c.emit();
  });
}

const whole = (page: Page) => page.locator("[data-first-run]");
const START = { tool: "start_agent", arguments: { agent: "claude", character: "cos", recipe: "chief-of-staff", project: P, prompt: "", keep: true }, client: "Overview" };

async function saysHello(page: Page) {
  await expect(whole(page).locator('[data-ov-staff="dm_cos"]')).toContainText("What are you working on?", { timeout: 20_000 });
  await expect(whole(page).locator("[data-ov-staff-go], [data-ov-staff-grant], [data-ov-staff-auto]")).toHaveCount(0);
}

test("switch on: the chief of staff starts by itself, with no Start and no grant card, and says hello (Arugula #2450)", async ({ page, context }) => {
  const f: Fake = { claude: { found: true, signed_in: true }, calls: [], given: [], slow: 0 };
  await fake(context, f);
  await open(page, true);
  await saysHello(page);
  expect(f.calls).toEqual([START]);
  // Start's grants, given with no card: its template's, for this machine.
  expect(f.given.length).toBeGreaterThan(0);
  for (const g of f.given) expect((g as { daemon: string }).daemon).toBe("m_suite");
  // A reload finds it leading: nothing starts again.
  await page.reload();
  await loaded(page);
  await saysHello(page);
  await page.waitForTimeout(1500);
  expect(f.calls).toHaveLength(1);
});

test("switch on: a reload and a second window while it starts start no second one (Arugula #2450)", async ({ page, context }) => {
  const f: Fake = { claude: { found: true, signed_in: true }, calls: [], given: [], slow: 3000 };
  await fake(context, f);
  await open(page, true);
  await expect.poll(() => f.calls.length).toBe(1);
  await expect(whole(page).locator('[data-ov-staff-auto="starting"]')).toContainText("Starting your chief of staff");
  const other = await context.newPage();
  await open(other, true, true);
  await saysHello(other);
  await saysHello(page);
  expect(f.calls).toHaveLength(1);
  await other.close();
});

test("switch on: with Claude Code missing, one plain step, then it starts by itself once it's ready (Arugula #2450)", async ({ page, context }) => {
  const f: Fake = { claude: { found: false, signed_in: false }, calls: [], given: [], slow: 0 };
  await fake(context, f);
  await open(page, true);
  const step = whole(page).locator('[data-ov-staff-auto="claude"]');
  await expect(step.getByRole("heading")).toHaveText("You need Claude Code: install it, sign in, then come back here", { timeout: 20_000 });
  await expect(step.locator("[data-ov-staff-claude-install]")).toHaveText("curl -fsSL https://claude.ai/install.sh | bash");
  await expect(step.locator("[data-ov-staff-claude-login]")).toHaveText("claude");
  await expect(step.getByRole("button", { name: /start/i })).toHaveCount(0);
  expect(f.calls).toHaveLength(0);

  // Installed, not signed in yet: the step says only that.
  f.claude = { found: true, signed_in: false };
  await expect(step).toHaveAttribute("data-ov-staff-claude", "sign-in", { timeout: 10_000 });
  await expect(step.getByRole("heading")).toHaveText("You need to sign in to Claude Code, then come back here");
  await expect(step.locator("[data-ov-staff-claude-install]")).toHaveCount(0);
  expect(f.calls).toHaveLength(0);

  // Signed in: it starts with no press.
  f.claude = { found: true, signed_in: true };
  await saysHello(page);
  expect(f.calls).toEqual([START]);
});

test("switch on: with no Node 20+ for Claude Code's adapter, the same kind of step, then it starts by itself (Arugula #2450)", async ({ page, context }) => {
  const f: Fake = { claude: { found: true, signed_in: true }, node: { state: "no_node", node: "v18.2.0" }, calls: [], given: [], slow: 0 };
  await fake(context, f);
  await open(page, true);
  const step = whole(page).locator('[data-ov-staff-auto="node"]');
  await expect(step.getByRole("heading")).toHaveText("You need Node: install it, then come back here", { timeout: 20_000 });
  await expect(step).toContainText("which has v18.2.0");
  await expect(step.locator("[data-ov-staff-node-install]")).toHaveText("mise use -g node@22");
  await expect(step.getByRole("button", { name: /start/i })).toHaveCount(0);
  expect(f.calls).toHaveLength(0);
  f.node = undefined;
  await saysHello(page);
  expect(f.calls).toEqual([START]);
});

test("switch on: a start the machine refuses while it doesn't know its owner yet is tried again, with no press (Arugula #2450)", async ({ page, context }) => {
  const f: Fake = { claude: { found: true, signed_in: true }, calls: [], given: [], slow: 0 };
  await fake(context, f);
  // The moments after a new account's join: the machine doesn't take the page as its owner yet.
  let refusals = 2;
  await context.route("**/api/mcp/call", (r) => (refusals-- > 0 ? (f.calls.push(r.request().postDataJSON()), r.fulfill({ status: 403, json: { error: "only the owner can do that" } })) : r.fallback()));
  await open(page, true);
  await expect(whole(page).locator("[data-ov-staff-failed]")).toHaveCount(0);
  await saysHello(page);
  expect(f.calls).toEqual([START, START, START]);
});

test("switch on: a start the daemon says Claude Code isn't installed for shows the same step (Arugula #2450)", async ({ page, context }) => {
  const f: Fake = { claude: null, calls: [], given: [], slow: 0 };
  await fake(context, f);
  await context.route("**/api/mcp/call", (r) => {
    f.calls.push(r.request().postDataJSON());
    return r.fulfill({ json: { isError: true, content: [{ type: "text", text: "Your chief of staff couldn't start: Claude Code isn't installed on this machine. Install it with `curl -fsSL https://claude.ai/install.sh | bash`, then start it again. Its block (%9) is closed." }] } });
  });
  await open(page, true);
  const step = whole(page).locator('[data-ov-staff-auto="claude"]');
  await expect(step).toHaveAttribute("data-ov-staff-claude", "install", { timeout: 20_000 });
  expect(f.calls).toHaveLength(1);
});

test("switch off: Start is today's, and nothing starts by itself (Arugula #2450)", async ({ page, context }) => {
  const f: Fake = { claude: { found: true, signed_in: true }, calls: [], given: [], slow: 0 };
  await fake(context, f);
  await open(page, false);
  await expect(whole(page)).toHaveCount(0);
  const start = page.locator("[data-overview] [data-kit=panel] [data-ov-staff-start]");
  await expect(start.getByRole("heading")).toHaveText("Meet your chief of staff", { timeout: 20_000 });
  await expect(start.locator("[data-ov-staff-go]")).toHaveText("Start");
  await page.waitForTimeout(2000);
  expect(f.calls).toHaveLength(0);
  await expect(page.locator("[data-ov-staff-auto]")).toHaveCount(0);
});
