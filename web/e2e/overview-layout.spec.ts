// The Overview as the chief of staff's view (Lift 9, design lift §3.12;
// Arugula #1498), v7's story: tab 1 is the title line over its default
// panes, Boards and Running. The chief of staff (MCP `show` with
// `place: overview`) opens a thread and a Doc beside them without taking
// the focus or the tab, and Boards compacts to a list; busy, its pane
// arrives quietly with a dot; a review moves to a tab of its own with a
// Needs-you row pointing at it; a fourth pane closes its oldest untouched
// one; a failing run stands in place of Boards for a while, ↺ puts Boards
// back; Reset puts tab 1 back; a closed default pane stays closed; an
// agent's prompt waits in a tab of its own, answered there; the next
// morning yesterday's panes go to the closed list; and an empty tab 1
// invites you to ask the chief of staff for something. Its panes drag as
// Machines' do (Arugula #1897). There is no tab strip (Arugula #2475): a
// tab the chief of staff placed is a view of the canvas, opened from its
// Needs-you row or the title's ⋯, with its way back and Esc. On the
// Overview's fixture (./overview-fixture.ts), with the platform's layouts
// made up here (./place-layout-fake.ts).
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { B, overview, P, staffRoomOn } from "./overview-fixture";
import { fakeLayouts, type FakeLayouts } from "./place-layout-fake";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const PLACE = `overview:${P}`;
const doc = (n: number) => ({ kind: "doc" as const, ref: `pdc_${n}`, title: `Doc ${n}` });
const STANDUP = { kind: "doc" as const, ref: "pdc_standup", title: "Needs you on boards" };

/** The Overview, its layout served by a fake platform; `before` runs ahead of the page (a record already arranged). */
async function open(page: Page, before?: (l: FakeLayouts) => void): Promise<FakeLayouts> {
  await page.route(`**/api/projects/${P}/docs/*`, (r) => {
    const id = new URL(r.request().url()).pathname.split("/").pop()!;
    const d = { id, project: P, title: id, author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: 1, updated_at: 1 };
    return r.fulfill({ json: { doc: d, sections: [{ id: "s1", heading: "Flat by default", intent: "", body: "A third of the width for Needs you.", rev: 1 }], assets: [], writer: true, deleter: true, link: null } });
  });
  const l = await fakeLayouts(page, PLACE);
  before?.(l);
  await overview(page);
  await expect(page.locator('[data-ov-default="boards"]')).toBeVisible();
  return l;
}

/** No tab strip on the Overview (Arugula #2475). */
const strip = (page: Page) => page.locator("[data-ov-tabs], [data-place-tabs]");
/** A tab the chief of staff placed, opened from the title's ⋯. */
async function openTab(page: Page, tab: string) {
  await page.locator("[data-ov-more]").click();
  await page.locator(`[data-ov-open-tab="${tab}"]`).click();
  await expect(page.locator(`[data-ov-tab-back="${tab}"]`)).toBeVisible();
}
/** Add a pane: the + on Boards' head, now the tab strip's gone. */
const addPane = (page: Page) => page.locator('[data-ov-default="boards"] [data-pane-split]').click();
const pane = (page: Page, title: string) => page.locator(`[data-layout-pane]`, { has: page.locator(".k-pane-title", { hasText: title }) });
const side = async (page: Page) => (await page.locator("[data-ov-side]").boundingBox())!.width;
/** Long enough since the last key or click that the person isn't busy. */
const idle = (page: Page) => page.waitForTimeout(4_300);
const forYou = (id: string, title: string, tab: string) => ({ id, kind: "for_you", group: "decide", counts: true, title, lines: [], from: { agent: "claude@dust", machine: "mch_dust" }, subject: { type: "tab", id: tab, url: `/p/${P}`, project: P, place: PLACE, tab }, since: Date.now() });
const say = (page: Page, items: unknown[]) => page.evaluate((items) => (window as unknown as { __inboxSay(i: unknown[]): void }).__inboxSay(items), items);

test("tab 1 is the title line over Boards, quiet, with Running a one-line footer under the panes: no title rows, the right column as wide as the panel", async ({ page }, info) => {
  await open(page);
  await expect(strip(page)).toHaveCount(0);
  await expect(page.locator("[data-ov-title] h1")).toHaveText("Arugula");
  await expect(page.locator('[data-ov-default="boards"] [data-ov-boards]')).not.toHaveAttribute("data-compact", "");
  // Running isn't a pane (#1626): one line under the panes, across the main column.
  await expect(page.locator('[data-ov-default="running"]')).toHaveCount(0);
  const footer = page.locator("[data-ov-main] > [data-ov-running]");
  await expect(footer).toBeVisible();
  const [f, boards, main] = await Promise.all([footer.boundingBox(), page.locator('[data-ov-default="boards"]').boundingBox(), page.locator("[data-ov-main]").boundingBox()]);
  expect(f!.height).toBeLessThanOrEqual(32);
  expect(f!.y).toBeGreaterThanOrEqual(boards!.y + boards!.height);
  expect(Math.round(f!.y + f!.height)).toBeGreaterThanOrEqual(Math.round(main!.y + main!.height) - 24);
  await expect(page.locator("[data-ov-default] .k-pane-title")).toHaveCount(0);
  await expect(page.locator("[data-board-changed]")).toHaveCount(0);
  expect(Math.round(await side(page))).toBe(420);
  await page.screenshot({ path: info.outputPath("overview-layout-default.png") });
});

test("the chief of staff opens a Doc beside Boards without taking the focus; Boards compacts, its own column keeps its width, the header says who changed it", async ({ page }, info) => {
  const l = await open(page);
  await idle(page);
  const before = await page.evaluate(() => document.activeElement?.outerHTML.slice(0, 80));
  await l.lead(doc(1));
  const d = pane(page, "Doc 1");
  await expect(d).toBeVisible();
  await expect(d).toHaveAttribute("data-pane-by", "chief of staff");
  await expect(d.locator(".k-pane-meta")).toHaveText("chief of staff");
  await expect(d.locator("[data-pane-dot]")).toHaveCount(0);
  await expect(d).not.toHaveAttribute("data-pane-focused", "");
  expect(await page.evaluate(() => document.activeElement?.outerHTML.slice(0, 80))).toBe(before);
  await expect(page.locator("[data-ov-boards]")).toHaveAttribute("data-compact", "");
  await expect(page.locator("[data-board-changed]")).toContainText("changed by chief of staff");
  await expect(strip(page)).toHaveCount(0);
  expect(Math.round(await side(page))).toBe(420);
  await page.screenshot({ path: info.outputPath("overview-layout-doc.png") });
});

test("the side has no collapse, with or without panes beside Boards (Arugula #2465)", async ({ page }) => {
  const l = await open(page);
  for (const beside of [false, true]) {
    if (beside) {
      await l.lead(doc(1));
      await expect(page.locator(".ov.is-beside")).toBeVisible();
    }
    await expect(page.locator("[data-kit=panel]")).toBeVisible();
    await expect(page.locator("[data-panel-collapse], [data-panel-open], [data-panel-edge]")).toHaveCount(0);
  }
});

test("a Doc pane on the Overview at 1280, maximised, is the Doc alone at a reading width: no agent column, Needs you or list of its own (Arugula #2482)", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  const l = await open(page);
  await l.lead(doc(1));
  const d = pane(page, "Doc 1");
  const place = d.locator("[data-doc-page=pdc_1]");
  await expect(place).toHaveAttribute("data-doc-pane", "");
  await d.hover();
  await d.locator("[data-pane-max]").click();
  await expect(place).not.toHaveAttribute("data-doc-pane", "");
  await expect(d.locator("[data-section=s1]")).toBeVisible();
  await expect(d.locator("[data-agent-column], [data-panel-col], [data-needs-list], [data-work-list], [data-work-frame]")).toHaveCount(0);
  const chars = await d.locator("[data-section] .doc-body p").first().evaluate((p) => {
    const ctx = document.createElement("canvas").getContext("2d")!;
    ctx.font = getComputedStyle(p).font;
    const sample = "The launch plan keeps one frame for the work and its agent, flat by default.";
    return p.getBoundingClientRect().width / (ctx.measureText(sample).width / sample.length);
  });
  expect(chars).toBeGreaterThanOrEqual(68);
});

test("busy in the last 4 seconds, the chief of staff's pane arrives quietly with a dot; looking at it takes the dot", async ({ page }) => {
  const l = await open(page);
  await page.locator("[data-ov-title] h1").click();
  await l.lead(doc(2));
  const d = pane(page, "Doc 2");
  await expect(d.locator("[data-pane-dot]")).toBeVisible();
  await d.click();
  await expect(d.locator("[data-pane-dot]")).toHaveCount(0);
});

test("a review moves to a tab of its own, off the canvas, with a Needs-you row that opens it there; Esc comes back, and ⋯ keeps it", async ({ page }, info) => {
  const l = await open(page);
  const r = await l.lead(STANDUP, "for_you");
  await say(page, [forYou("fy_review", "Review: Needs you on boards", r.tab)]);
  await expect(page.locator("[data-ov-boards]")).not.toHaveAttribute("data-compact", "");
  await expect(pane(page, "Needs you on boards")).toHaveCount(0);
  await expect(strip(page)).toHaveCount(0);
  const row = page.locator('[data-needs-list] [data-need-item="fy_review"]');
  await expect(row).toContainText("Review: Needs you on boards");
  await expect(row).toContainText("for you");
  await page.screenshot({ path: info.outputPath("overview-layout-review-tab.png") });
  await row.locator(".k-row-line").click();
  await row.getByRole("button", { name: /Open/ }).click();
  await expect(page.locator(`[data-ov-tab-back="${r.tab}"]`)).toBeVisible();
  await expect(pane(page, "Needs you on boards")).toBeVisible();
  await expect(page.locator("[data-ov-title], [data-ov-main] [data-needs-list]")).toHaveCount(0);
  // Opened, it's seen (Arugula #1680): its Needs you row goes, and its tab stays where it was put.
  expect(l.posted).toContainEqual({ op: "seen", tab: r.tab });
  await page.locator("[data-ov-title], [data-ov-tab-back] h2").first().click();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-ov-title]")).toBeVisible();
  await expect(page.locator("[data-ov-tab-back]")).toHaveCount(0);
  await expect(row).toHaveCount(0);
  await openTab(page, r.tab);
  await page.locator("[data-ov-canvas]").click();
  await expect(page.locator("[data-ov-title]")).toBeVisible();
});

test("a fourth pane closes the oldest the chief of staff opened and you haven't touched", async ({ page }) => {
  const l = await open(page);
  for (const n of [1, 2, 3]) await l.lead(doc(n));
  await expect(page.locator("[data-layout-pane]")).toHaveCount(3);
  await l.lead(doc(4));
  await expect(pane(page, "Doc 4")).toBeVisible();
  await expect(pane(page, "Doc 1")).toHaveCount(0);
  await expect(page.locator("[data-layout-pane]")).toHaveCount(3);
});

test("a failing run stands in place of Boards for a while; ↺ Boards puts Boards back", async ({ page }, info) => {
  const l = await open(page);
  await l.lead({ kind: "run", ref: "run_red", title: "Run · main red" }, "beside", "boards");
  const run = pane(page, "Run · main red");
  await expect(run.locator(".k-pane-meta")).toHaveText("in place of Boards · chief of staff");
  await expect(page.locator('[data-ov-default="boards"]')).toHaveCount(0);
  await expect(page.locator("[data-ov-running]")).toBeVisible();
  await page.screenshot({ path: info.outputPath("overview-layout-in-place-of-boards.png") });
  await run.hover();
  await run.locator('[data-pane-restore="boards"]').click();
  await expect(page.locator('[data-ov-default="boards"]')).toBeVisible();
  await expect(run).toHaveCount(0);
});

test("a closed default pane stays closed, and the layout follows a reload; Reset puts tab 1 back and lists what was opened to reopen", async ({ page }) => {
  const l = await open(page);
  await l.lead(doc(1));
  await expect(pane(page, "Doc 1")).toBeVisible();
  const boards = page.locator('[data-ov-default="boards"]');
  await boards.hover();
  await boards.locator("[data-pane-close]").click();
  await expect(boards).toHaveCount(0);
  await page.reload();
  await expect(pane(page, "Doc 1")).toBeVisible();
  await expect(boards).toHaveCount(0);
  await page.locator("[data-board-reset]").click();
  await expect(boards).toBeVisible();
  await expect(pane(page, "Doc 1")).toHaveCount(0);
  await expect(page.locator("[data-board-changed]")).toHaveCount(0);
  await page.locator("[data-ov-more]").click();
  await page.locator("[data-board-reopen]").first().click();
  await expect(pane(page, "Doc 1")).toBeVisible();
});

test("a blocked agent's prompt waits in a tab of its own while you're away, and you open it from Needs you; answered, the tab goes", async ({ page }, info) => {
  const l = await open(page);
  const r = await l.lead({ kind: "prompt", ref: "%7", title: "Allow git clone", machine: "dust" }, "for_you");
  await say(page, [forYou("fy_prompt", "Allow git clone", r.tab)]);
  await expect(page.locator("[data-ov-title]")).toBeVisible();
  const row = page.locator('[data-needs-list] [data-need-item="fy_prompt"]');
  await expect(row).toContainText("for you");
  await openTab(page, r.tab);
  await expect(page.locator('[data-pane-kind="prompt"]')).toBeVisible();
  await page.screenshot({ path: info.outputPath("overview-layout-prompt.png") });
  // Answered on its machine: the platform closes the pane and its tab, and the row goes.
  l.layout.tabs = l.layout.tabs.filter((t) => t.id !== r.tab);
  l.layout.rev++;
  await l.say();
  await say(page, []);
  await expect(page.locator("[data-ov-tab-back]")).toHaveCount(0);
  await expect(page.locator("[data-ov-title]")).toBeVisible();
  await expect(row).toHaveCount(0);
});

test("the next morning, what the chief of staff opened before today and you haven't touched goes to the closed list; a prompt's tab and today's pane stay; ⋯ offers them back", async ({ page }, info) => {
  const yesterday = new Date(new Date().setHours(0, 0, 0, 0)).getTime() - 3 * 3_600_000;
  const cos = { account: "acct_a", machine: "mch_dust" };
  const p = (id: string, kind: "doc" | "pr" | "prompt", title: string, at: number) => ({ id, kind, ref: kind === "prompt" ? "%7" : id, title, machine: kind === "prompt" ? "dust" : null, state: null, opened_by: cos, opened_at: at, touched: false, in_place_of: null, size: null, offline: false });
  const tab = (id: string, pane: ReturnType<typeof p>, forYou: boolean) => ({ id, title: pane.title, opened_by: cos, opened_at: yesterday, for_you: forYou, panes: [pane] });
  const l = await open(page, (l) => {
    l.layout.tabs[0]!.panes = [p("pan_old", "doc", "Yesterday's thread", yesterday), p("pan_standup", "doc", "Standup", Date.now())];
    l.layout.tabs.push(tab("tab_review", p("pan_review", "doc", "Review: Needs you on boards", yesterday), false), tab("tab_prompt", p("pan_prompt", "prompt", "Allow git clone", yesterday), true));
    l.layout.changed = { by: cos, at: yesterday };
    l.layout.rev = 3;
  });
  await expect.poll(() => l.posted).toEqual([
    { op: "close", pane: "pan_old" },
    { op: "close_tab", tab: "tab_review" },
  ]);
  await expect(pane(page, "Standup")).toBeVisible();
  await expect(pane(page, "Yesterday's thread")).toHaveCount(0);
  await page.locator("[data-ov-more]").click();
  await expect(page.locator("[data-ov-reopen]")).toHaveCount(2);
  await expect(page.locator('[data-ov-open-tab="tab_prompt"]')).toBeVisible();
  await expect(page.locator('[data-ov-open-tab="tab_review"]')).toHaveCount(0);
  // The tidy is yours, but the layout is still the chief of staff's change.
  await expect(page.locator("[data-board-changed]")).toContainText("changed by chief of staff");
  await page.screenshot({ path: info.outputPath("overview-layout-next-morning.png") });
  // Once a day: a reload tidies nothing more.
  await page.reload();
  await expect(pane(page, "Standup")).toBeVisible();
  expect(l.posted).toHaveLength(2);
  await page.locator("[data-ov-more]").click();
  await expect(page.locator('[data-ov-open-tab="tab_prompt"]')).toBeVisible();
  await expect(page.locator("[data-ov-reopen]")).toHaveCount(0);
});

test("while tab 1 has nothing beside Boards, an invitation's asks fill the chief of staff's composer; it goes once something opens", async ({ page }, info) => {
  await page.route(`**/api/projects/${P}/docs/*`, (r) => r.fulfill({ status: 404, json: { error: "not found" } }));
  const l = await fakeLayouts(page, PLACE);
  await staffRoomOn(page, { machine: "m_suite", machine_name: "suite", session: "Chief of staff · Arugula" });
  const invite = page.locator("[data-ov-invite]");
  await expect(invite).toBeVisible();
  await expect(invite.locator("[data-ov-ask]")).toHaveCount(4);
  await page.screenshot({ path: info.outputPath("overview-layout-invite.png") });
  await invite.locator('[data-ov-ask="Show me what merged today"]').click();
  const composer = page.locator("[data-kit=panel] textarea");
  await expect(composer).toHaveValue("Show me what merged today");
  await expect(composer).toBeFocused();
  expect(l.posted).toEqual([]);
  await l.lead(doc(1));
  await expect(pane(page, "Doc 1")).toBeVisible();
  await expect(invite).toHaveCount(0);
});

test("the grip over Boards is a drag with a tip, which axe passes (no name on a role-less span)", async ({ page }) => {
  await open(page);
  const grips = page.locator("[data-pane-grip]");
  await expect(grips).toHaveCount(1);
  await expect(grips.first()).toHaveAttribute("title", "Drag Boards to move it");
  const r = await new AxeBuilder({ page }).include("[data-pane-grip]").withRules(["aria-prohibited-attr", "aria-allowed-attr"]).analyze();
  expect(r.violations).toEqual([]);
});

test("a pane dragged onto Boards' edge sits there, as on Machines (Arugula #1897); there's no strip to drag it to (Arugula #2475)", async ({ page }, info) => {
  const l = await open(page);
  await l.lead(doc(1));
  const two = (await l.lead(doc(2))).pane;
  await expect(strip(page)).toHaveCount(0);
  await expect(page.locator("[data-pane-move]")).toHaveCount(0);
  const press = async (from: { x: number; y: number; width: number; height: number }, x: number, y: number) => {
    await page.mouse.move(from.x + Math.min(40, from.width / 2), from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(x, y, { steps: 8 });
  };
  // Doc 2's title row onto Boards' bottom edge: the half it would take shows, then Doc 2 sits under Boards.
  const boards = page.locator('[data-ov-default="boards"]');
  const b = (await boards.boundingBox())!;
  await press((await pane(page, "Doc 2").locator(".k-pane-head").boundingBox())!, b.x + b.width / 2, b.y + b.height - 20);
  await expect(boards.locator('[data-drop-edge="bottom"]')).toBeVisible();
  await page.screenshot({ path: info.outputPath("overview-drag-pane-to-pane.png") });
  await page.mouse.up();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "place", pane: two, target: "boards", edge: "bottom" });
  const col = page.locator('[data-tree-dir="column"]', { has: boards });
  await expect(col.locator("[data-layout-pane] .k-pane-title")).toHaveText(["Doc 2"]);
});

test("Add a pane is Open anything: kinds while empty, a search across them, and axe passes it (#1602)", async ({ page }) => {
  await page.route(`**/api/projects/${P}/docs`, (r) => r.fulfill({ json: { project: P, docs: [{ id: "pdc_plan", title: "Release plan", sections: 1, written: 1, updated_at: 2 }] } }));
  await page.route(`**/api/projects/${P}/work?*`, (r) => {
    const q = new URL(r.request().url()).searchParams.get("q") ?? "";
    const items = [
      { pointer: { kind: "issue", id: "iss_1" }, source: "native", kind: "issue", number: 12, title: "Open anything from Add a pane", state: "open", assignees: [], updated_at: 3 },
      { pointer: { kind: "run", id: "run_1" }, source: "run", kind: "run", title: "deploy-preview", state: "succeeded", assignees: [], updated_at: 2 },
    ].filter((i) => !q || i.title.toLowerCase().includes(q.toLowerCase()));
    return r.fulfill({ json: { project: P, items, next: null } });
  });
  const l = await open(page);
  await addPane(page);
  const sheet = page.locator("[data-add-pane-sheet]");
  await expect(sheet.locator('[data-open-anything-kind="doc"]')).toContainText("Release plan");
  await expect(sheet.locator('[data-open-anything-kind="issue"]')).toContainText("Open anything from Add a pane");
  await expect(sheet.locator('[data-open-anything-kind="run"]')).toContainText("deploy-preview");
  const r = await new AxeBuilder({ page }).include("[data-add-pane-sheet]").withRules(["aria-prohibited-attr", "aria-allowed-attr", "label", "nested-interactive"]).analyze();
  expect(r.violations).toEqual([]);
  await sheet.locator("[data-open-anything-box]").fill("deploy-preview");
  await expect(sheet.locator('[data-open-anything-kind="doc"]')).toHaveCount(0);
  await sheet.locator("[data-open-anything-box]").press("Enter");
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "run", ref: "run_1" } });
});

test("Open anything offers the project's boards and its GitHub issues, as board and issue panes that open their pages (#1602)", async ({ page }) => {
  await page.route(`**/api/projects/${P}/work?*`, (r) =>
    r.fulfill({ json: { project: P, items: [{ pointer: { kind: "forge_item", id: "fi_9" }, source: "github", kind: "issue", repo: "arugula-salad/arugula", number: 9, title: "Sidebar caret", state: "open", assignees: [], updated_at: 3 }], next: null } }),
  );
  const l = await open(page);
  await addPane(page);
  const sheet = page.locator("[data-add-pane-sheet]");
  await expect(sheet.locator('[data-open-anything-kind="board"]')).toContainText("Launch");
  await sheet.locator('[data-open-anything-row="arugula-salad/arugula#9"] .k-row-line').click();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "issue", ref: "arugula-salad/arugula#9" } });
  await expect(pane(page, "#9 Sidebar caret").locator("[data-pane-open]")).toHaveAttribute("href", "https://github.com/arugula-salad/arugula/issues/9");
  await addPane(page);
  await sheet.locator("[data-open-anything-box]").fill("launch");
  await sheet.locator(`[data-open-anything-row="${B}"] .k-row-line`).click();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "board", ref: B, title: "Launch" } });
  await expect(pane(page, "Launch").locator("[data-board-pane-open]")).toBeVisible();
});

test("a PR pane on the Overview is the PR's item block, read from the mirror; Comment sends it as you (Arugula #1629)", async ({ page }, info) => {
  await page.route(`**/api/projects/${P}/work?*`, (r) =>
    r.fulfill({ json: { project: P, items: [{ pointer: { kind: "forge_item", id: "fi_31" }, source: "github", kind: "pr", repo: "arugula-salad/arugula", number: 31, title: "Rows show checks", state: "open", assignees: [], updated_at: 3 }], next: null } }),
  );
  await page.route("**/api/forge/items/fi_31", (r) =>
    r.fulfill({ json: { id: "fi_31", repo: "arugula-salad/arugula", number: 31, kind: "pr", state: "open", title: "Rows show checks", labels: [], assignees: [], reviewers: [], draft: false, merge_state: "clean", head_ref: "fix/rows", base_ref: "main", url: "https://github.com/arugula-salad/arugula/pull/31" } }),
  );
  await page.route("**/api/forge/items/fi_31/checks", (r) =>
    r.fulfill({ json: { item: "fi_31", head_sha: "abc", checks: [{ kind: "check_run", name: "e2e (10)", status: "completed", conclusion: "failure", url: null, updated_at: 1 }, { kind: "check_run", name: "web/unit", status: "completed", conclusion: "success", url: null, updated_at: 1 }] } }),
  );
  await page.route("**/api/forge/items/fi_31/content", (r) => r.fulfill({ json: { item: "fi_31", from: "mirror", body: { kind: "body", id: 1, author: "alec", body: "Each row says its checks.", path: null, line: null, reply_to: null, created_at: 1, updated_at: 1 }, comments: [] } }));
  const posted: unknown[] = [];
  await page.route("**/api/forge/drafts", (r) => (posted.push(r.request().postDataJSON()), r.fulfill({ json: { draft: { id: "dft_9" }, created: true } })));
  await page.route("**/api/forge/drafts/dft_9/send", (r) => r.fulfill({ json: { draft: { id: "dft_9" }, authorize: null, via: "machine", machine: "dust" } }));
  const l = await open(page);
  await l.lead({ kind: "pr", ref: "arugula-salad/arugula#31", title: "#31 Rows show checks" });
  const p = pane(page, "#31 Rows show checks");
  await expect(p.locator('[data-pr-pane="fi_31"] [data-item-pill]')).toHaveText("Open");
  await expect(p.locator("[data-item-head] .item-number")).toHaveText("#31");
  await expect(p.locator('[data-item-next="danger"]')).toContainText("e2e (10) failed");
  await expect(p.locator('[data-check="failure"]')).toContainText("e2e (10)");
  await expect(p.locator("[data-item-body]")).toContainText("Each row says its checks.");
  await page.screenshot({ path: info.outputPath("overview-pr-pane.png") });
  await p.locator("[data-pr-pane-comment]").click();
  await page.locator(".prompt textarea, .prompt input").first().fill("Rebased.");
  await page.keyboard.press("Enter");
  await expect(p.locator("[data-pr-pane-said]")).toHaveText("Sent from dust");
  expect(posted).toEqual([{ repo: "arugula-salad/arugula", number: 31, kind: "comment", body: "Rebased." }]);
  const r = await new AxeBuilder({ page }).include("[data-pr-pane]").withRules(["aria-required-children", "aria-allowed-attr", "button-name", "link-name", "list", "listitem", "nested-interactive"]).analyze();
  expect(r.violations).toEqual([]);
  // Arugula #1800: Review opens it as a forge block on your machine, whose Files tab comments on lines:
  // beside the PR on the Overview, which stays where it is (Arugula #2368).
  const at = page.url();
  await p.locator("[data-pr-pane-review]").click();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "block", ref: expect.stringMatching(/^%\d+$/), title: "Review arugula-salad/arugula#31" }, intent: "beside" });
  await expect(pane(page, "Review arugula-salad/arugula#31")).toHaveAttribute("data-pane-focused", "");
  expect(page.url()).toBe(at);
});

test("a board pane draws the board: its lanes and rows, Lanes | Steps, ⤢ to its page and no lead; an issue pane reads the issue (#1613)", async ({ page }, info) => {
  await page.route(`**/api/projects/${P}/work?*`, (r) =>
    r.fulfill({ json: { project: P, items: [{ pointer: { kind: "forge_item", id: "fi_9" }, source: "github", kind: "issue", repo: "arugula-salad/arugula", number: 9, title: "Sidebar caret", state: "open", assignees: [], updated_at: 3 }], next: null } }),
  );
  await page.route("**/api/forge/items/fi_9/content", (r) =>
    r.fulfill({ json: { item: "fi_9", from: "mirror", body: { kind: "body", body: "The caret points the wrong way.", author: "aaron", created_at: 1 }, comments: [{ kind: "comment", body: "Seen on the phone too.", author: "jake", created_at: 2 }] } }),
  );
  const l = await open(page);
  await l.lead({ kind: "board", ref: B, title: "Launch" });
  const b = pane(page, "Launch");
  await expect(b).toHaveAttribute("data-pane-kind", "board");
  for (const lane of ["lane_next", "lane_doing", "lane_review", "lane_done"]) await expect(b.locator(`[data-board-zone="${lane}"]`)).toBeVisible();
  for (const row of ["row_a", "row_b", "row_c", "row_r"]) await expect(b.locator(`[data-board-row="${row}"]`)).toBeVisible();
  await expect(b.locator('[data-board-row="row_b"]')).toContainText("Fix the installer");
  await expect(b.locator("[data-board-docs]")).toBeVisible();
  await expect(b.locator("[data-board-lead], [data-board-heading], .board-desk-side")).toHaveCount(0);
  await expect(b.locator("[data-board-pane-open]")).toHaveAttribute("href", `/p/${P}/boards/${B}`);
  await expect(b.locator("[data-pane-max]")).toHaveCount(0);
  await b.getByRole("radio", { name: "Steps" }).click();
  // Steps in a pane is the chart (#1614); narrow, its done rows start hidden. These rows link to nothing, so they're its strip.
  const chart = b.locator("[data-board-steps-chart]");
  await expect(chart).toBeVisible();
  await expect(b.locator("[data-board-zone]")).toHaveCount(0);
  await expect(chart.locator("[data-board-steps-loose] [data-board-steps-row]").first()).toBeVisible();
  const steps = await new AxeBuilder({ page })
    .include("[data-pane-kind=board] .k-pane-body")
    .withRules(["aria-prohibited-attr", "aria-allowed-attr", "aria-required-children", "button-name", "list", "listitem", "nested-interactive", "color-contrast"])
    .analyze();
  expect(steps.violations).toEqual([]);
  await page.screenshot({ path: info.outputPath("overview-board-pane-steps.png") });
  await b.getByRole("radio", { name: "Lanes" }).click();
  await page.screenshot({ path: info.outputPath("overview-board-pane.png") });
  await l.lead({ kind: "issue", ref: "arugula-salad/arugula#9", title: "#9 Sidebar caret" });
  const i = pane(page, "#9 Sidebar caret");
  await expect(i.locator("[data-issue-pane-title]")).toHaveText("Sidebar caret");
  await expect(i.locator("[data-issue-pane-state]")).toContainText("open");
  await expect(i.locator("[data-issue-pane-body]")).toContainText("The caret points the wrong way.");
  await expect(i.locator("[data-issue-pane-comments]")).toContainText("Seen on the phone too.");
  await expect(i.locator("[data-pane-open]")).toHaveAttribute("href", "https://github.com/arugula-salad/arugula/issues/9");
  const r = await new AxeBuilder({ page })
    .include("[data-pane-kind=board] .k-pane-body")
    .include("[data-pane-kind=issue] .k-pane-body")
    .withRules(["aria-prohibited-attr", "aria-allowed-attr", "aria-required-children", "button-name", "link-name", "label", "list", "listitem", "nested-interactive"])
    .analyze();
  expect(r.violations).toEqual([]);
});

test("a private Doc kept on a machine shows where it is, not as a project Doc (Arugula #1649)", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (r) => /\/docs\/0123456789abcdef/.test(r.url()) && asked.push(r.url()));
  const l = await open(page);
  await l.lead({ kind: "doc", ref: "0123456789abcdef", title: "My daily briefing", machine: "mch_dust", state: "Doc on dust" });
  const p = pane(page, "My daily briefing");
  await expect(p).toBeVisible();
  const body = p.locator('[data-pane-machine-doc="0123456789abcdef"]');
  await expect(body).toContainText("Doc on dust");
  await expect(body).toContainText("is kept on its machine: open it there.");
  // Never asked of the project: a library id isn't one of its Docs.
  expect(asked).toEqual([]);
});

// The Inbox as a pane of a place (#1648): its rows are the Inbox's, filtered by the pane's ref.
const item = (id: string, kind: string, title: string, url: string, since: number) => ({ id, kind, group: kind === "checks_failed" ? "decide" : "named", counts: kind !== "checks_failed", title, lines: [], from: { name: "sam" }, subject: { type: "pr", id, url, project: P }, since });
const WEB_REVIEW = item("fi_1:review_requested", "review_request", "Review the sidebar", "https://github.com/acme/web/pull/1", 1);
const API_REVIEW = item("fi_2:review_requested", "review_request", "Review the api", "https://github.com/acme/api/pull/2", 2);
const MENTION = item("fi_3:mentioned", "mention", "Sam mentioned you", "https://github.com/acme/web/issues/3", 3);
const FAILED = item("fi_4:checks_failed", "checks_failed", "Checks failed on the api", "https://github.com/acme/api/pull/4", 4);
const rowsOf = (page: Page) => page.locator("[data-inbox-pane] [data-need-item]");

const ASK = { id: "prp_1", kind: "approval", group: "decide", counts: true, title: "Approve a start", lines: [], from: {}, subject: { type: "proposal", id: "prp_1", url: "/", project: P }, since: 5 };
/** Where a pane is: its id, its place among the page's panes, and the tab's tree and pane order in the record. Not its pixels: those move with the rows and the viewport. */
const slot = async (page: Page, l: FakeLayouts, title: string) => {
  const ids = await page.locator("[data-layout-pane]").evaluateAll((els) => els.map((e) => e.getAttribute("data-layout-pane")));
  const id = await pane(page, title).getAttribute("data-layout-pane");
  return { id, order: ids.indexOf(id), panes: l.layout.tabs[0]!.panes.map((x) => x.id), tree: JSON.stringify(l.layout.tabs[0]!.root ?? null) };
};

test("An Inbox pane shows the Inbox's rows its filter keeps, and a chip retargets the pane in place, saving its ref (#1648)", async ({ page }) => {
  const l = await open(page);
  await say(page, [WEB_REVIEW, API_REVIEW, MENTION, FAILED]);
  await l.lead({ kind: "inbox", ref: "review_requested", title: "Waiting for my review" });
  const p = pane(page, "Waiting for my review");
  await expect(p.locator("[data-inbox-pane]")).toHaveAttribute("data-inbox-filter", "review_requested");
  await expect(rowsOf(page)).toHaveCount(2);
  await expect(rowsOf(page).filter({ hasText: "Review the sidebar" })).toHaveCount(1);
  await expect(rowsOf(page).filter({ hasText: "Sam mentioned you" })).toHaveCount(0);
  await expect(p.locator('[data-inbox-reason="review_requested"]')).toHaveAttribute("aria-pressed", "true");
  // Review requests to a GitHub team aren't listed (#1650): said while reviews are in the filter, not for others.
  await expect(p.locator("[data-inbox-team-note]")).toHaveText("Review requests sent to a team aren't listed yet.");
  const before = await slot(page, l, "Waiting for my review");

  // A reason ORs with the others: the mention joins, the failed checks don't. The pane stays where it is.
  await p.locator('[data-inbox-reason="mentioned"]').click();
  await expect.poll(() => l.posted.at(-1)).toEqual({ op: "retarget", pane: before.id, target: "review_requested mentioned" });
  await expect(rowsOf(page)).toHaveCount(3);
  await expect(rowsOf(page).filter({ hasText: "Checks failed" })).toHaveCount(0);
  expect(await slot(page, l, "Waiting for my review")).toEqual(before);
  expect(l.layout.tabs[0]!.panes.map((x) => [x.id, x.ref])).toEqual([[before.id, "review_requested mentioned"]]);
  expect(l.posted.some((c) => c.op === "close" || (c.op === "show" && c.pane.kind === "inbox" && c.pane.ref.includes("mentioned")))).toBe(false);

  // Reviews off: mentions alone, with no note about teams.
  await p.locator('[data-inbox-reason="review_requested"]').click();
  await expect.poll(() => l.posted.at(-1)).toEqual({ op: "retarget", pane: before.id, target: "mentioned" });
  await expect(rowsOf(page)).toHaveCount(1);
  await expect(p.locator("[data-inbox-team-note]")).toHaveCount(0);
  // Every reason off: the whole Inbox is `all`, never an empty ref.
  await p.locator('[data-inbox-reason="mentioned"]').click();
  await expect.poll(() => l.posted.at(-1)).toEqual({ op: "retarget", pane: before.id, target: "all" });
  await expect(rowsOf(page)).toHaveCount(4);
  await expect(p.locator("[data-inbox-team-note]")).toHaveCount(1);
  expect(await slot(page, l, "Waiting for my review")).toEqual(before);
});

test("An Inbox pane's repo chip comes off, and a filter nothing matches says so in words (#1648)", async ({ page }) => {
  const l = await open(page);
  await say(page, [WEB_REVIEW, API_REVIEW, MENTION, FAILED]);
  const { pane: id } = await l.lead({ kind: "inbox", ref: "review_requested repo:acme/web", title: "Web reviews" });
  await expect(rowsOf(page)).toHaveCount(1);
  await expect(rowsOf(page).first()).toContainText("Review the sidebar");
  await pane(page, "Web reviews").locator('[data-inbox-repo-chip="acme/web"] [data-chip-remove]').click();
  await expect.poll(() => l.posted.at(-1)).toEqual({ op: "retarget", pane: id, target: "review_requested" });
  await expect(rowsOf(page)).toHaveCount(2);
  await say(page, [MENTION]);
  await expect(page.locator("[data-inbox-empty]")).toHaveText("Nothing waiting · review requested");
});

test("Add a pane offers Inbox: one pane for the whole Inbox, whose ref is all (#1648)", async ({ page }) => {
  const l = await open(page);
  await say(page, [WEB_REVIEW, MENTION]);
  await addPane(page);
  const sheet = page.locator("[data-add-pane-sheet]");
  await expect(sheet.locator('[data-open-anything-kind="inbox"]')).toContainText("Inbox");
  await sheet.locator('[data-open-anything-row="inbox"] .k-row-line').click();
  await expect.poll(() => l.posted.at(-1)).toMatchObject({ op: "show", pane: { kind: "inbox", ref: "all", title: "Inbox" } });
  await expect(rowsOf(page)).toHaveCount(2);
});

test("With Needs you and an Inbox pane on the Overview, one j moves only one list (#1648)", async ({ page }) => {
  const l = await open(page);
  await say(page, [ASK, WEB_REVIEW, MENTION]);
  await l.lead({ kind: "inbox", ref: "all", title: "Inbox" });
  await expect(rowsOf(page)).toHaveCount(3);
  await expect(page.locator("[data-needs-list] [data-need-item]")).toHaveCount(2);
  await page.locator("body").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("j");
  await expect(page.locator("[data-needs-list] [data-selected]")).toHaveCount(1);
  await expect(page.locator("[data-inbox-pane] [data-selected]")).toHaveCount(0);
});

/** A new shell on the suite's daemon, shown by the chief of staff (`intent`): its pane there, and where the layout has it. */
async function shellShown(page: Page, l: FakeLayouts, intent?: "beside" | "for_you"): Promise<{ pane: number; shown: { pane: string; tab: string } }> {
  const pane = await page.evaluate(async () => (await (await fetch("/api/run", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" })).json()).pane as number);
  return { pane, shown: await l.lead({ kind: "terminal", ref: `%${pane}`, title: "dust shell", machine: "m_suite" }, intent) };
}
const onDaemon = async (page: Page) => ((await (await page.request.get("/api/panes")).json()) as { id: number }[]).map((p) => p.id);
const suiteMachine = (page: Page) => page.addInitScript(() => void ((window as unknown as { __machines: unknown }).__machines = [{ machine: "m_suite", name: "dust" }]));

test("a terminal's shell exiting closes its pane in the Overview, as on Machines (Arugula #1863)", async ({ page }) => {
  await suiteMachine(page);
  const l = await open(page);
  const { shown } = await shellShown(page, l);
  const term = page.locator(`[data-layout-pane="${shown.pane}"] [data-live-slot] .xterm`);
  await expect(term).toBeVisible();
  await term.click();
  await page.keyboard.type("exit\n");
  await expect.poll(() => l.posted).toContainEqual({ op: "close", pane: shown.pane });
  await expect(page.locator(`[data-layout-pane="${shown.pane}"]`)).toHaveCount(0);
});

test("closing the pane of a shell the Overview started ends the shell, as on Machines (Arugula #1863)", async ({ page }) => {
  await suiteMachine(page);
  const l = await open(page);
  await addPane(page);
  const sheet = page.locator("[data-add-pane-sheet]");
  await sheet.locator('[data-open-anything-row="new:m_suite"] .k-row-line').click();
  await expect.poll(() => l.layout.tabs[0]!.panes.find((p) => p.kind === "terminal")).toBeTruthy();
  const p = l.layout.tabs[0]!.panes.find((x) => x.kind === "terminal")!;
  const shell = Number(p.ref.slice(1));
  await expect.poll(() => onDaemon(page)).toContain(shell);
  const frame = page.locator(`[data-layout-pane="${p.id}"]`);
  await frame.hover();
  await frame.locator("[data-pane-close]").click();
  await expect.poll(() => l.posted).toContainEqual({ op: "close", pane: p.id });
  await expect.poll(() => onDaemon(page)).not.toContain(shell);
});

test("Add a pane on the Overview offers no tab of its own: there are no tabs to show it in (Arugula #2475)", async ({ page }) => {
  await open(page);
  await addPane(page);
  const sheet = page.locator("[data-add-pane-sheet]");
  await expect(sheet.getByRole("radio", { name: /^Right of/ })).toBeVisible();
  await expect(sheet.getByRole("radio", { name: "A tab of its own" })).toHaveCount(0);
});
