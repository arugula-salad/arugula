// The Machines page (Arugula #1346): a section per machine, a card per
// session, its panes as rows. This computer first, then online before
// offline, yours before teammates'; machines with nothing of the project
// folded into one line at the bottom; pinned sessions first; the pane you
// had open last lit; another project's session nowhere; and on a phone,
// one column and nothing wider than the screen. On the app's fixture page
// (app-frame-page.tsx) over the suite's daemon, with made-up machines
// added to the page's fleet beside it, as their summaries would come.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { inProject, panes, reset } from "./helpers";

const P = "prj_aaaa0002";
const SITE = "prj_aaaa0003";

test.use({ permissions: ["local-network-access"], serviceWorkers: "block" });

/** `[id, project, [[tab, [pane...], name?]...]]`: a made-up machine's session. */
type FakeSession = [number, string, [number, number[], string?][]];
type FakeHost = { name: string; id: string; online: boolean; owner?: string; sessions: FakeSession[]; asks?: number[]; agents?: number[]; prs?: Record<number, string> };

const HOSTS: FakeHost[] = [
  // Yours, online: a session of two tabs, one of Site's (not shown) and one asking.
  {
    name: "amy-laptop",
    id: "a11a000000000001",
    online: true,
    sessions: [
      [1, P, [[10, [1, 2], "build"], [11, [3], "logs"]]],
      [2, SITE, [[12, [4]]]],
      [3, P, [[13, [5]]]],
    ],
    asks: [5],
  },
  // Yours, offline.
  { name: "zed-box", id: "2ed0000000000001", online: false, sessions: [[1, P, [[10, [1]]]]] },
  // A teammate's, online: two sessions, one of which gets pinned.
  {
    name: "bob-mini",
    id: "b0b0000000000001",
    online: true,
    owner: "Bob",
    sessions: [
      [1, P, [[10, [1]]]],
      [2, P, [[11, [2]]]],
    ],
  },
  // Quiet: yours with no sessions, and yours with Site's only.
  { name: "idle-box", id: "1d1e000000000001", online: true, sessions: [] },
  { name: "old-box", id: "01d0000000000001", online: false, sessions: [[1, SITE, [[10, [1]]]]] },
  // A teammate's with nothing of the project: not here at all.
  { name: "eve-pc", id: "e7e0000000000001", online: true, owner: "Eve", sessions: [] },
];

/** The made-up machines in the page's fleet, beside the suite's daemon. */
async function addMachines(page: Page, hosts: FakeHost[]) {
  await page.waitForFunction(() => !!(window as unknown as { __app?: unknown }).__app);
  await page.evaluate(
    ([hosts, names]) => {
      const fleet = (window as unknown as { __app: { fleet: { inject(p: unknown[]): void } } }).__app.fleet;
      const proto = Object.getPrototypeOf(fleet);
      const real = (k: string) => Object.getOwnPropertyDescriptor(proto, k)!.get!;
      const project = (id: string) => ({ id, name: names[id] });
      const fakeHosts = hosts.map((h) => ({
        name: h.name,
        id: h.id,
        transport: "relay",
        status: h.online ? "online" : "offline",
        state: h.online ? "connected" : "offline",
        ...(h.owner ? { owner: h.owner, ownerId: `acct_${h.owner}` } : {}),
        lastSeen: null,
        path: null,
        summary: {
          rev: 1,
          sessions: h.sessions.map(([id, p, tabs]) => ({ id, name: `${h.name.split("-")[0]}-${id}`, tabs: tabs.map(([t]) => t), project: project(p) })),
          tabs: h.sessions.flatMap(([, , tabs]) => tabs.map(([id, ps, name]) => ({ id, name: name ?? null, layout: { panes: ps.map((p) => [p, { x: 0, y: 0, w: 1, h: 1 }]), splits: [] } }))),
          panes: [],
          machines: [],
          options: {},
        },
      }));
      const fakePanes = hosts.flatMap((h) =>
        h.sessions.flatMap(([sid, p, tabs]) =>
          tabs.flatMap(([, ps]) =>
            ps.map((id) => ({
              key: `${h.name}:${id}`,
              host: h.name,
              id,
              info: { id, type: h.prs?.[id] ? "forge" : "terminal", title: h.prs?.[id], attention: h.asks?.includes(id) ? "needs_input" : "idle", command: `job-${h.name}-${id}`, branch: "main", session_project: project(p) },
              session: { id: sid, name: `${h.name.split("-")[0]}-${sid}` },
              stale: !h.online,
              owner: h.owner,
              person: h.owner ? { id: `account:acct_${h.owner}`, name: h.owner, kind: "person" } : { id: "me", name: "me", kind: "me" },
              driver: null,
              watchers: [],
              unread: 0,
              mention: false,
            })),
          ),
        ),
      );
      Object.defineProperty(fleet, "list", { configurable: true, get: () => [...real("list").call(fleet), ...fakeHosts] });
      Object.defineProperty(fleet, "panes", { configurable: true, get: () => [...real("panes").call(fleet).filter((p: { key: string }) => !fakePanes.some((f) => f.key === p.key)), ...fakePanes] });
      fleet.inject([]);
    },
    [hosts, { [P]: "Arugula", [SITE]: "Site" }] as const,
  );
}

/** `GET` and `PUT /api/sessions/pins`, kept here. */
async function stubPins(page: Page, pins: { machine: string; session: number }[]) {
  const kept = { pins };
  await page.route("**/api/sessions/pins", async (r) => {
    if (r.request().method() === "PUT") kept.pins = (r.request().postDataJSON() as { pins: typeof pins }).pins;
    await r.fulfill({ json: { pins: kept.pins } });
  });
  return kept;
}

/** A fresh pane on the suite's daemon, in the project, then the app at `path(pane)`. */
async function openApp(page: Page, path: (pane: number) => string): Promise<number> {
  await reset(page);
  const [pane] = await panes(page);
  await inProject(page, P, "Arugula");
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(new RegExp(`/p/${P}`), (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(path(pane));
  return pane;
}

const groups = (page: Page) =>
  page.locator("[data-machines-grid] > [data-machines-group]").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label")));

test.describe("on a computer", () => {
  test.use({ viewport: { width: 1280, height: 900 } });

  test("machines in order, each with its sessions as cards and their panes; pins first; the last pane lit; quiet ones folded", async ({ page }, info) => {
    await stubPins(page, [{ machine: "b0b0000000000001", session: 2 }]);
    // One approval for you: the head line's count is Needs you's (Arugula #1718).
    const ask = { id: "prp_m1", kind: "approval", group: "decide", counts: true, title: "Start an agent on #7?", lines: [], from: { agent: "claude@amy" }, subject: { type: "proposal", id: "prp_m1", url: "/inbox", project: P }, answer: { via: "card", options: ["Approve", "Deny"] }, since: Date.now() - 60_000 };
    await page.addInitScript((items) => ((window as unknown as { __inbox: unknown }).__inbox = items), [ask]);
    // Open the suite's pane, so it's the one you had open last; then Machines.
    const pane = await openApp(page, (p) => `/p/${P}/machines?pane=${p}`);
    await expect(page.locator(`[data-pane="${pane}"]`)).toBeVisible();
    await page.locator("[data-rail] [data-open-machines]").click();
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
    await addMachines(page, HOSTS);
    const list = page.locator("[data-machines-list]");

    // This computer, then online (yours, then teammates'), then offline.
    await expect.poll(() => groups(page)).toHaveLength(4);
    const order = await groups(page);
    expect(order.slice(1)).toEqual(["amy-laptop", "bob-mini", "zed-box"]);
    const suite = list.locator("[data-machines-grid] > [data-machines-group]").first();
    await expect(suite.locator("[data-machines-here]")).toHaveText("this computer");
    await expect(list.locator('[data-machines-grid] > [data-machines-group="b0b0000000000001"] .machines-head')).toContainText("Bob's");

    // Grouped: amy's sessions are rows (Lift 6a), what each is and its panes' count; under each its tabs (#1628), only one that needs you open to its panes.
    const amy = list.locator('[data-machines-grid] > [data-machines-group="a11a000000000001"]');
    await expect(amy.locator("[data-machines-session]")).toHaveCount(2);
    // What needs you first.
    await expect(amy.locator("[data-machines-session]").first()).toHaveAttribute("data-machines-session", "3");
    await expect(amy.locator("[data-machines-session]").first()).toContainText("Needs you");
    const two = amy.locator('[data-machines-session="1"]');
    await expect(two).toContainText("3 panes");
    await expect(two.locator("[data-panes-pane]")).toHaveCount(0);
    await expect(amy.locator('[data-machines-session="3"] [data-panes-pane]')).toHaveCount(1);
    // Site's session isn't anywhere.
    await expect(list.locator('[data-panes-host="amy-laptop"][data-panes-pane="4"]')).toHaveCount(0);
    await expect(list).not.toContainText("amy-2");

    // Pinned first; not again under its machine.
    const pinned = list.locator("[data-machines-pinned]");
    const firsts = await list.locator("[data-machines-grid] > :is([data-machines-pinned], [data-machines-group])").evaluateAll((els) => els.map((e) => (e.hasAttribute("data-machines-pinned") ? "pinned" : "machine")));
    expect(firsts[0]).toEqual("pinned");
    await expect(pinned.locator('[data-machines-pinned-session="b0b0000000000001/2"]')).toContainText("on bob-mini");
    await expect(list.locator('[data-machines-grid] > [data-machines-group="b0b0000000000001"] [data-machines-session]')).toHaveCount(1);

    // The pane you had open last is lit, where you were.
    const last = list.locator("[data-panes-last]");
    await expect(last).toHaveCount(1);
    await expect(last).toHaveAttribute("data-panes-pane", String(pane));
    await expect(last).toContainText("where you were");
    await expect(suite.locator("[data-panes-last]")).toHaveCount(1);

    // The quiet ones: one line at the bottom that opens to a list; a teammate's with nothing isn't there.
    const quiet = list.locator("[data-machines-quiet]");
    await expect(quiet.locator("summary")).toHaveText("2 machines with no Arugula sessions");
    await expect(quiet.locator("[data-machines-group]").first()).toBeHidden();
    await quiet.locator("summary").click();
    await expect(quiet.locator("[data-machines-group]")).toHaveCount(2);
    await expect(quiet.locator("[data-machines-machine-link]")).toHaveText(["idle-box", "old-box"]);
    await expect(list).not.toContainText("eve-pc");
    // The head line and Needs you agree: one source (Arugula #1718).
    await expect(list.locator("[data-machines-stats]")).toHaveText(/^6 machines · \d+ sessions · \d+ panes · 1 needs you$/);
    await expect(list.getByRole("region", { name: "Needs you" })).toContainText("Start an agent on #7?");
    // No lone Machines view beside the breadcrumb (Arugula #1718); the title in capitals (a phone's are Arugula #1620's).
    await expect(page.locator("[data-place-views]")).toHaveCount(0);
    await expect(list.locator(".page-head h1")).toHaveCSS("text-transform", "uppercase");
    await page.screenshot({ path: info.outputPath("machines-desktop.png"), fullPage: true });

    // A session's name opens it on its machine's page.
    await expect(two.locator("[data-machines-session-link]")).toHaveAttribute("href", new RegExp(`/p/${P}[^/]*/machines/a11a000000000001[^?]*\\?pane=1$`));
  });
});

// Arugula #1568: a pane's line under its session (a PR with a long title,
// asking) stays in its card at any width and in either theme: its title
// gives way, its mark is the session rows', and it says one word and its kind.
for (const width of [1440, 2000]) {
  for (const theme of ["light", "dark"] as const) {
    test.describe(`at ${width}, ${theme}`, () => {
      test.use({ viewport: { width, height: 900 }, colorScheme: theme });

      test("a pane's line under its session stays inside the card", async ({ page }, info) => {
        // The Look's System palette, so the theme is colorScheme's.
        await page.addInitScript(() => localStorage.setItem("arugula-appearance", JSON.stringify({ palette: "system" })));
        await stubPins(page, []);
        await openApp(page, () => `/p/${P}/machines`);
        const long = "arugula-salad/arugula#2999 A Doc's panel opens the live chief of staff, its tabs switch, and a chief of staff reads it, then much more ".repeat(2);
        await addMachines(page, [{ name: "amy-laptop", id: "a11a000000000001", online: true, sessions: [[1, P, [[10, [1, 2]]]]], asks: [2], prs: { 2: long } }]);
        const card = page.locator('[data-machines-grid] > [data-machines-group="a11a000000000001"]');
        const row = card.locator('[data-panes-pane="2"]');
        await expect(row).toContainText("Needs you · Pull request");
        await expect(row.locator('[data-state="asks"]')).toHaveCount(1);
        await expect(row).not.toContainText("where you were");
        const fits = await card.evaluate((c) => {
          const edge = c.getBoundingClientRect().right;
          return [...c.querySelectorAll<HTMLElement>(".panes-row, .k-row-line")].map((r) => ({ scroll: r.scrollWidth, room: c.clientWidth, over: r.getBoundingClientRect().right - edge }));
        });
        for (const f of fits) {
          expect(f.scroll).toBeLessThanOrEqual(f.room);
          expect(f.over).toBeLessThanOrEqual(0);
        }
        await page.screenshot({ path: info.outputPath(`machines-${width}-${theme}.png`) });
      });
    });
  }
}

test.describe("wide", () => {
  test.use({ viewport: { width: 2000, height: 1000 } });

  test("Machines fills the page in columns; a session lists its tabs, a tab opens to its panes, and a fold is remembered (#1628)", async ({ page }, info) => {
    await stubPins(page, []);
    await openApp(page, () => `/p/${P}/machines`);
    await addMachines(page, HOSTS);
    const list = page.locator("[data-machines-list]");
    await expect.poll(() => groups(page)).toHaveLength(4);
    // Not a centred column: the page's width, the cards side by side.
    const [page_, main] = await Promise.all([list.boundingBox(), page.locator("[data-machines-grid]").boundingBox()]);
    expect(main!.width).toBeGreaterThan(page_!.width - 80);
    const xs = await page.locator("[data-machines-grid] > [data-machines-group]").evaluateAll((els) => new Set(els.map((e) => Math.round(e.getBoundingClientRect().x))).size);
    expect(xs).toBeGreaterThanOrEqual(3);

    // amy's two-tab session lists its tabs, named, each its panes' count, shut.
    const amy = list.locator('[data-machines-grid] > [data-machines-group="a11a000000000001"]');
    const two = amy.locator('[data-machines-session="1"]');
    await expect(two.locator("[data-machines-tab]")).toHaveCount(2);
    await expect(two.locator('[data-machines-tab="10"]')).toContainText(/build\s*2 panes/);
    await expect(two.locator('[data-machines-tab="11"]')).toContainText(/logs\s*1 pane/);
    await expect(two.locator('[data-machines-tab="10"] [data-machines-tab-link]')).toHaveAttribute("href", /\?pane=1$/);
    // A tab opens to its panes.
    const fold = two.locator('[data-machines-tab="10"] [data-machines-fold]');
    await expect(fold).toHaveAttribute("aria-expanded", "false");
    await fold.click();
    await expect(fold).toHaveAttribute("aria-expanded", "true");
    await expect(two.locator('[data-machines-tab="10"] [data-panes-pane]')).toHaveCount(2);
    await page.screenshot({ path: info.outputPath("machines-wide.png") });

    // Fold the session and bob's machine; a reload keeps both folded.
    await two.locator(":scope > [data-machines-fold]").click();
    await expect(two.locator("[data-machines-tab]")).toHaveCount(0);
    const bob = list.locator('[data-machines-grid] > [data-machines-group="b0b0000000000001"]');
    await bob.locator(".machines-head [data-machines-fold]").click();
    await expect(bob.locator("[data-machines-session]").first()).toBeHidden();
    await page.reload();
    await addMachines(page, HOSTS);
    await expect.poll(() => groups(page)).toHaveLength(4);
    await expect(amy.locator('[data-machines-session="1"] > [data-machines-fold]')).toHaveAttribute("aria-expanded", "false");
    await expect(bob.locator(".machines-head [data-machines-fold]")).toHaveAttribute("aria-expanded", "false");
    await expect(bob.locator("[data-machines-session]").first()).toBeHidden();
    const axe = await new AxeBuilder({ page }).include("[data-machines-list]").analyze();
    expect(axe.violations).toEqual([]);
  });
});

test.describe("on a laptop", () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test("a session of many tabs lists them, only the one that needs you open to its pane, so the next machine's still on the first screen (#1628)", async ({ page }) => {
    await stubPins(page, []);
    await openApp(page, () => `/p/${P}/machines`);
    // Fifteen tabs of one pane each, the tenth's asking; then a teammate's machine.
    const tabs: [number, number[]][] = Array.from({ length: 15 }, (_, i) => [20 + i, [i + 1]]);
    await addMachines(page, [
      { name: "amy-laptop", id: "a11a000000000001", online: true, sessions: [[1, P, tabs]], asks: [10] },
      { name: "bob-mini", id: "b0b0000000000001", online: true, owner: "Bob", sessions: [[1, P, [[10, [1]]]]] },
    ]);
    const list = page.locator("[data-machines-list]");
    const busy = list.locator('[data-machines-grid] > [data-machines-group="a11a000000000001"] [data-machines-session="1"]');
    await expect(busy).toContainText("15 panes");
    await expect(busy).toContainText("Needs you");
    await expect(busy.locator("[data-panes-pane]")).toHaveCount(1);
    await expect(busy.locator("[data-panes-pane]")).toHaveAttribute("data-panes-pane", "10");
    await expect(busy.locator("[data-machines-tab]")).toHaveCount(15);
    await expect(busy.locator('[data-machines-tab="29"] [data-machines-fold]')).toHaveAttribute("aria-expanded", "true");

    // The next machine's heading is above the fold.
    const bob = list.locator('[data-machines-grid] > [data-machines-group="b0b0000000000001"] [data-machines-machine-link]');
    await expect(bob).toBeVisible();
    const box = (await bob.boundingBox())!;
    expect(box.y + box.height).toBeLessThanOrEqual(800);
  });
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

  test("one column of cards, no row meta, and nothing wider than the screen", async ({ page }, info) => {
    await stubPins(page, []);
    await openApp(page, () => `/p/${P}/machines`);
    await addMachines(page, HOSTS);
    const list = page.locator("[data-machines-list]");
    const amy = list.locator('[data-machines-grid] > [data-machines-group="a11a000000000001"]');
    await expect(amy.locator("[data-machines-session]")).toHaveCount(2);
    // One column: every card starts at the same x.
    const xs = await amy.locator("[data-machines-session]").evaluateAll((els) => els.map((e) => Math.round(e.getBoundingClientRect().x)));
    expect(new Set(xs).size).toBe(1);
    await expect(list.locator(".panes-row-meta")).toHaveCount(0);
    await list.locator("[data-machines-quiet] summary").click();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(await page.evaluate(() => document.documentElement.clientWidth));
    await page.screenshot({ path: info.outputPath("machines-phone.png"), fullPage: true });
  });
});

// Arugula #1620: a phone, upright and on its side, under a finger. The bar
// has no lone Machines view (it repeats the tab), the title is set as the
// other places' are, its buttons start at the left, and a machine's words
// are its name's size.
for (const [width, height] of [
  [390, 844],
  [844, 390],
] as const) {
  test.describe(`on a phone at ${width}×${height}`, () => {
    test.use({ viewport: { width, height }, isMobile: true, hasTouch: true });

    test("the Machines head and list: no lone view in the bar, the title in its case, buttons from the left, the owner's word at the name's size", async ({ page }, info) => {
      await stubPins(page, []);
      await openApp(page, () => `/p/${P}/machines`);
      await addMachines(page, HOSTS);
      const list = page.locator("[data-machines-list]");
      await expect(list.locator('[data-machines-grid] > [data-machines-group="b0b0000000000001"] .machines-head')).toContainText("Bob's");
      await expect(page.locator("[data-platform-bar]")).toBeVisible();
      await expect(page.locator("[data-place-views]")).toHaveCount(0);
      const h1 = list.locator(".page-head h1");
      await expect(h1).toHaveText("Machines");
      await expect(h1).toHaveCSS("text-transform", "none");
      // The buttons start where the title does, on its line or under it.
      const add = (await list.locator("[data-machines-add]").boundingBox())!;
      const title = (await h1.boundingBox())!;
      if (add.y >= title.y + title.height) expect(Math.round(add.x)).toBe(Math.round(title.x));
      else expect(add.x).toBeGreaterThan(title.x + title.width);
      const bob = list.locator('[data-machines-grid] > [data-machines-group="b0b0000000000001"]');
      const size = (sel: string) => bob.locator(sel).first().evaluate((e) => getComputedStyle(e).fontSize);
      expect(await size(".machines-head > .m-meta:not(.machines-count)")).toBe(await size("[data-machines-machine-link]"));
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(await page.evaluate(() => document.documentElement.clientWidth));
      await page.screenshot({ path: info.outputPath(`machines-phone-${width}.png`) });
      // A tap on a session's name opens it.
      await bob.locator("[data-machines-session-link]").first().tap();
      await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines/b0b0000000000001`));
    });
  });
}

// Lift 7: Add a machine is Machines', a sheet from its header, with the line
// to run on the machine; the project's old Settings › Machines lands on it.
test("Add a machine: a sheet from the header with the command to copy, for the project's team; the old Settings address opens it", async ({ page }) => {
  const posted: unknown[] = [];
  await page.route("**/api/join-tokens", async (r) => {
    posted.push(r.request().postDataJSON());
    await r.fulfill({ json: { token: "ajt_abc", expires: Math.floor(Date.now() / 1000) + 5400 } });
  });
  await openApp(page, () => `/p/${P}/machines`);
  await page.locator("[data-machines-add]").click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines\\?add$`));
  const sheet = page.getByRole("dialog", { name: "Add a machine to Arugula team" });
  await expect(sheet).toBeVisible();
  await sheet.locator("[data-join-token-make]").click();
  await expect(sheet.locator("[data-join-token-line]")).toHaveText("arugulad join --token ajt_abc");
  await expect(sheet.locator("[data-join-token-expires]")).toContainText("(in 1h)");
  expect(posted).toEqual([{ team: "tm_1" }]);
  await sheet.getByRole("button", { name: "Done", exact: true }).click();
  await expect(sheet).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines$`));
  // A refusal says why, in the sheet.
  await page.unroute("**/api/join-tokens");
  await page.route("**/api/join-tokens", (r) => r.fulfill({ status: 403, json: { error: "only the team's owners and editors make join tokens" } }));
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(/\/settings\/project\//, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/settings/project/${P}/machines`);
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/machines\\?add$`));
  await page.getByRole("dialog", { name: "Add a machine to Arugula team" }).locator("[data-join-token-make]").click();
  await expect(page.locator("[data-join-token-error]")).toHaveText("only the team's owners and editors make join tokens");
});

// Arugula #2200: Add a machine's other choice is In the cloud, with nothing
// to install: the Cloud workspaces dialog's name and size, made there, then
// its page. Its own address opens on it; an account not on the cloud
// workspaces' list sees it, off, and why.
test("Add a machine: In the cloud makes a cloud workspace, or says why it can't", async ({ page }) => {
  await page.addInitScript(() => ((window as unknown as { __hosted: boolean }).__hosted = true));
  const posted: unknown[] = [];
  await page.route(`**/api/projects/${P}/workspaces`, async (r) => {
    if (r.request().method() !== "POST") return r.fallback();
    posted.push(r.request().postDataJSON());
    await r.fulfill({ json: { id: "hw_new" } });
  });
  await openApp(page, () => `/p/${P}/machines`);
  await page.locator("[data-machines-add]").click();
  const sheet = page.getByRole("dialog", { name: "Add a machine to Arugula team" });
  // This computer first, as before.
  await expect(sheet.getByRole("radio", { name: "This computer" })).toHaveAttribute("aria-checked", "true");
  await expect(sheet.locator("[data-join-token-make]")).toBeVisible();
  await expect(sheet.locator("[data-add-machine-no-cloud]")).toHaveCount(0);
  await sheet.getByRole("radio", { name: "In the cloud: nothing to install" }).click();
  await expect(sheet.locator("[data-join-token-make]")).toHaveCount(0);
  await expect(sheet.locator("[data-hosted-new-price]")).toHaveText("Free in the beta: 2 workspaces, 60 hours a month.");
  await sheet.locator("[data-hosted-new-name]").fill("dev");
  await sheet.locator('[data-hosted-new-size="large"]').check();
  await sheet.locator("[data-hosted-new-create]").click();
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/workspaces/hw_new`));
  expect(posted).toEqual([{ name: "dev", spec: { size: "large" } }]);

  // Its own address opens on it.
  await page.goto(`/p/${P}/machines?add&cloud`);
  await expect(page.getByRole("dialog", { name: "Add a machine to Arugula team" }).locator("[data-hosted-new-form]")).toBeVisible();
});

test("Add a machine: In the cloud is off, with why, for an account not let in", async ({ page }) => {
  await openApp(page, () => `/p/${P}/machines?add&cloud`);
  const sheet = page.getByRole("dialog", { name: "Add a machine to Arugula team" });
  await expect(sheet.getByRole("radio", { name: "In the cloud: nothing to install" })).toBeDisabled();
  await expect(sheet.locator("[data-add-machine-no-cloud]")).toHaveText("Cloud machines aren't open to your account yet.");
  // This computer's command, instead.
  await expect(sheet.getByRole("radio", { name: "This computer" })).toHaveAttribute("aria-checked", "true");
  await expect(sheet.locator("[data-join-token-make]")).toBeVisible();
});

// Arugula #2200: with no team, control's link (`/machines?add&cloud`) lands
// on the personal project's Add a machine, and makes the workspace there.
test("Add a machine: In the cloud, for someone with no team, makes it in their personal project", async ({ page }) => {
  const ME = "prj_aaaa0001";
  await page.addInitScript((id) => {
    const w = window as unknown as { __hosted: boolean; __projectList: unknown[] };
    w.__hosted = true;
    w.__projectList = [{ id, name: "Default", owner: { kind: "personal" }, team: null }];
  }, ME);
  const posted: string[] = [];
  await page.route("**/api/projects/*/workspaces", async (r) => {
    if (r.request().method() !== "POST") return r.fallback();
    posted.push(new URL(r.request().url()).pathname);
    await r.fulfill({ json: { id: "hw_mine" } });
  });
  await reset(page);
  await inProject(page, ME, "Default");
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(/\/(p\/|machines)/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/machines?add&cloud");
  const sheet = page.getByRole("dialog", { name: "Add a machine", exact: true });
  await expect(sheet.locator("[data-hosted-new-form]")).toBeVisible();
  await sheet.locator("[data-hosted-new-name]").fill("dev");
  await sheet.locator("[data-hosted-new-create]").click();
  await expect(page).toHaveURL(new RegExp(`/p/${ME}[^/]*/workspaces/hw_mine`));
  expect(posted).toEqual([`/api/projects/${ME}/workspaces`]);
});

// Arugula #2203: a project with no model login asks its owner for one as the
// workspace is made: Sign in with Claude (on its page, once it's up), or an
// API key, set as the project's once the workspace is made. Codex is a key.
test("Create a cloud workspace: its owner picks a Model login, a Claude subscription or an API key, kept as the project's", async ({ page }) => {
  const ME = "prj_aaaa0002";
  await page.addInitScript((id) => {
    const w = window as unknown as { __hosted: boolean; __projectList: unknown[] };
    w.__hosted = true;
    w.__projectList = [{ id, name: "Default", owner: { kind: "personal" }, team: null }];
  }, ME);
  const keys = `**/api/projects/${ME}/inference-keys`;
  await page.route(keys, (r) => r.fulfill({ json: { keys: [{ provider: "anthropic", set: false }, { provider: "openai", set: false }] } }));
  const put: { path: string; body: unknown }[] = [];
  await page.route(`${keys}/*`, async (r) => {
    put.push({ path: new URL(r.request().url()).pathname, body: r.request().postDataJSON() });
    await r.fulfill({ json: {} });
  });
  await page.route("**/api/projects/*/workspaces", async (r) => {
    if (r.request().method() !== "POST") return r.fallback();
    await r.fulfill({ json: { id: "hw_keyed" } });
  });
  await reset(page);
  await inProject(page, ME, "Default");
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(/\/(p\/|machines)/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/machines?add&cloud");
  const form = page.getByRole("dialog", { name: "Add a machine", exact: true }).locator("[data-hosted-new-form]");
  const login = form.locator("[data-hosted-new-login]");
  await expect(login.locator("legend")).toHaveText("Model login");
  await expect(login).toContainText("Claude subscription");
  await expect(login).not.toContainText("never pays");
  await expect(login).toContainText("Codex takes an OpenAI API key; signing in with ChatGPT isn't supported yet.");
  await expect(login.locator("[data-hosted-new-login-claude]")).toBeChecked();
  await form.locator("[data-hosted-new-name]").fill("dev");
  // An API key, Codex's: asked for before anything is made.
  await login.locator("[data-hosted-new-login-key]").check();
  await form.locator("[data-hosted-new-create]").click();
  await expect(form.locator("[data-hosted-new-error]")).toContainText("Paste the API key");
  await login.locator("[data-hosted-new-key-provider]").selectOption("openai");
  await login.locator("[data-hosted-new-key]").fill("sk-e2e-not-a-key");
  await form.locator("[data-hosted-new-create]").click();
  await expect(page).toHaveURL(new RegExp(`/p/${ME}[^/]*/workspaces/hw_keyed`));
  expect(put).toEqual([{ path: `/api/projects/${ME}/inference-keys/openai`, body: { value: "sk-e2e-not-a-key" } }]);
});
