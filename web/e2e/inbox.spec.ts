// The Inbox (Lift 6d, Arugula #1486; v6 shot 7): every project's items,
// grouped by project, the one you're in first; a teammate's asks folded;
// each row answered in place; `↵` goes to an item's place in another
// project, and `esc` comes back. The rail's Inbox badge is the server's
// `count`, and each project's mark its `by_project`. Beside it, the agent
// panel peeks the asker of the row the keys are on (#1528). On the app
// frame's fixture page (app-frame-page.tsx), whose `/api/inbox` is the spec's.
import { expect, test, type Page } from "@playwright/test";
import type { InboxItem } from "../src/shared/proto.gen";
import { overview, paneItem, say } from "./overview-fixture";
import { away, openApp, P as ARUGULA, SITE } from "./stack-steps";

test.use({ permissions: ["local-network-access"], viewport: { width: 1440, height: 900 } });

const NOW = Date.now();
const item = (id: string, kind: string, group: string, title: string, subject: Partial<InboxItem["subject"]>, more: Partial<InboxItem> = {}): InboxItem =>
  ({ id, kind, group, counts: true, title, from: {}, subject: { type: "issue", id, url: "", ...subject }, since: NOW - 60_000, ...more }) as InboxItem;

/** Arugula: an approval you answer here, and Jo's ask; Site: a mention and a failed check (an alert, not counted); a DM in no project. */
const ITEMS: InboxItem[] = [
  item("prp_1", "approval", "decide", "Start a worker on #12?", { project: ARUGULA, url: `/p/${ARUGULA}/boards` }, { answer: { via: "card", options: ["Start", "Not now"] }, lines: ["Why: it's ready"] }),
  item("prp_2", "agent_ask", "decide", "Ship it on Friday?", { project: ARUGULA }, { for: "acct_b", counts: false }),
  item("iss_7:mentioned", "mention", "named", "#7 Copy for the launch", { project: SITE, url: `/p/${SITE}/boards` }, { from: { name: "Jo" } }),
  item("run_3:checks_failed", "checks_failed", "named", "pr-gate failed on your PR #71", { project: SITE, type: "pr", pr_state: "open", checks: "failed" }, { counts: false }),
  item("room:dm_1", "dm", "chat", "Jo", { type: "room", url: "/chat" }, { snippet: "lunch?" }),
];

async function openInbox(page: Page) {
  await page.addInitScript((items) => void ((window as unknown as { __inbox: unknown }).__inbox = items), ITEMS);
  await openApp(page, `/p/${ARUGULA}`);
  await page.locator("[data-rail] [data-open-inbox]").click();
  await expect(page).toHaveURL(/\/inbox$/);
  await expect(page.locator("[data-platform-inbox]")).toBeVisible();
}

const group = (page: Page, project: string) => page.locator(`[data-inbox-project="${project}"]`);
const row = (page: Page, id: string) => page.locator(`[data-need-item="${id}"]`);

test("every project's items, grouped by project: the one you're in first, a teammate's asks folded, no project last", async ({ page }) => {
  await openInbox(page);
  const order = await page.locator("[data-inbox-project]").evaluateAll((els) => els.map((e) => e.getAttribute("data-inbox-project")));
  expect(order[0]).toBe(ARUGULA);
  expect(order.at(-1)).toBe("none");
  expect(order).toEqual(expect.arrayContaining([SITE, "prj_aaaa0001"]));
  await expect(group(page, ARUGULA).locator("[data-need-item]")).toHaveCount(1);
  await expect(row(page, "prp_1")).toHaveAttribute("data-need", "approval");
  // Jo's ask is folded, and opens on a click.
  const fold = group(page, ARUGULA).locator("[data-inbox-for=acct_b]");
  await expect(fold).toContainText("1 ask for Jo ›");
  await expect(row(page, "prp_2")).toHaveCount(0);
  await fold.locator("button[aria-expanded]").click();
  await expect(row(page, "prp_2")).toBeVisible();
  // Site: what names you, then its alert, which isn't counted.
  await expect(group(page, SITE).locator("[data-need-item]")).toHaveCount(2);
  await expect(group(page, SITE).locator("[data-need-item]").first()).toHaveAttribute("data-need-item", "iss_7:mentioned");
  await expect(group(page, SITE).locator("[data-inbox-project-count]")).toHaveAttribute("data-inbox-project-count", "1");
  // A PR's row wears its GitHub mark with its checks (Arugula #1629).
  await expect(row(page, "run_3:checks_failed").locator('[data-inbox-pr="open"][data-checks="failed"]')).toBeVisible();
  // Its mark is as wide as any row's, so every title starts at one x (Arugula #1735).
  const starts = await Promise.all(["prp_1", "iss_7:mentioned", "run_3:checks_failed", "room:dm_1"].map(async (id) => Math.round((await row(page, id).locator("[data-row-title]").boundingBox())!.x)));
  expect(new Set(starts).size).toBe(1);
  await expect(group(page, "prj_aaaa0001")).toContainText("nothing for you");
  await expect(group(page, "none").locator(`[data-need-item="room:dm_1"]`)).toBeVisible();
});

test("the rail's badge is the server's count, and each project's mark its share", async ({ page }) => {
  await openInbox(page);
  const count = await page.locator("[data-platform-inbox]").getAttribute("data-inbox-count");
  // The approval, the mention and the DM: not Jo's ask, not the alert.
  expect(count).toBe("3");
  await expect(page.locator("[data-rail] [data-open-inbox] [data-count]")).toHaveText(count!);
  await expect(page.locator(`[data-rail] [data-project-mark="${ARUGULA}"] [data-count]`)).toHaveText("1");
  await expect(page.locator(`[data-rail] [data-project-mark="${SITE}"] [data-count]`)).toHaveText("1");
  // The stream says it changed: the badge follows the server, not the rows.
  await page.evaluate((items) => (window as unknown as { __inboxSay(i: unknown[]): void }).__inboxSay(items), ITEMS.slice(2));
  await expect(page.locator("[data-rail] [data-open-inbox] [data-count]")).toHaveText("2");
  await expect(page.locator(`[data-rail] [data-project-mark="${ARUGULA}"] [data-count]`)).toHaveCount(0);
});

test("in a project, its count is on the rail's Overview, not its mark; another's stays on its mark, and leaving moves it back (#1617)", async ({ page }) => {
  await openInbox(page);
  const overviewCount = page.locator("[data-rail] [data-open-overview] [data-count]");
  const markCount = (p: string) => page.locator(`[data-rail] [data-project-mark="${p}"] [data-count]`);
  // In no project: each on its mark.
  await expect(markCount(ARUGULA)).toHaveText("1");
  await expect(overviewCount).toHaveCount(0);
  await page.locator(`[data-rail] [data-project-mark="${ARUGULA}"]`).click();
  await expect(page.locator(`[data-rail] [data-project-mark="${ARUGULA}"]`)).toHaveAttribute("aria-current", "true");
  await expect(overviewCount).toHaveText("1");
  await expect(markCount(ARUGULA)).toHaveCount(0);
  await expect(markCount(SITE)).toHaveText("1");
  await page.locator("[data-rail] [data-open-inbox]").click();
  await expect(markCount(ARUGULA)).toHaveText("1");
  await expect(overviewCount).toHaveCount(0);
});

test("a row answers in place, and stays as its receipt", async ({ page }) => {
  await openInbox(page);
  await row(page, "prp_1").locator("button[aria-expanded]").first().click();
  await row(page, "prp_1").getByRole("button", { name: /^Start/ }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __inboxPosted?: unknown[] }).__inboxPosted)).toEqual([{ id: "prp_1", choice: "Start" }]);
  await expect(row(page, "prp_1")).toContainText("Start by you");
});

test("↵ goes to an item's place in another project, and esc comes back", async ({ page }) => {
  await openInbox(page);
  await away(page);
  // j to the mention: past Arugula's approval.
  await page.keyboard.press("j");
  await expect(row(page, "prp_1")).toHaveAttribute("data-selected", "true");
  await page.keyboard.press("j");
  await expect(row(page, "iss_7:mentioned")).toHaveAttribute("data-selected", "true");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(new RegExp(`/p/${SITE}[^/]*/boards`));
  await expect(page.locator(`[data-rail] [data-project-mark="${SITE}"]`)).toHaveAttribute("aria-current", "true");
  // Boards' filter takes the keys as it draws: the page's, then Escape.
  await away(page);
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL(/\/inbox$/);
  await expect(page.locator("[data-platform-inbox]")).toBeVisible();
});

test("moving through the rows peeks each asker in the panel beside it: an agent's session, then the chief of staff", async ({ page }) => {
  const { term, agent } = await overview(page);
  const host = await page.evaluate((t) => (window as unknown as { __app: { fleet: { panes: { id: number; host: string }[] } } }).__app.fleet.panes.find((p) => p.id === t)!.host, term);
  const chief = { ...ITEMS[0], id: "prp_cos", title: "Start a worker on #12?", from: { name: "Chief of staff · Arugula" }, since: NOW };
  // The agent's block on #12 asks, and so does the chief of staff.
  await say(page, [{ ...paneItem(host, agent), title: "Which colour?" }, chief]);
  await page.locator("[data-rail] [data-open-inbox]").click();
  await expect(row(page, `${host}.${agent}:1`)).toBeVisible();
  const panel = page.locator("[data-inbox-side] [data-kit=panel]");
  const strip = page.locator("[data-inbox-side] > [data-chief-strip]");
  // Nobody asked yet: the chief of staff fills the column, its strip on top, and has no tab (Arugula #2466).
  await expect(strip).toHaveAttribute("data-chief-strip", "fill");
  await expect(panel).toHaveAttribute("data-panel", "chief");
  await expect(panel.locator('[data-tab="chief"]')).toHaveCount(0);
  await away(page);
  await page.keyboard.press("j");
  await expect(panel.locator('[data-tab^="agent:"]')).toHaveAttribute("aria-selected", "true");
  await expect(panel.locator("[data-panel-terminal]")).toBeVisible({ timeout: 20_000 });
  await page.keyboard.press("j");
  await expect(row(page, "prp_cos")).toHaveAttribute("data-selected", "true");
  // Its own ask: its conversation opens in place, over the agent's tab, which stays.
  await expect(strip).toHaveAttribute("data-chief-strip", "open");
  await expect(panel).toHaveAttribute("data-panel", "chief");
  await expect(panel.locator('[data-tab^="agent:"]')).toHaveAttribute("aria-selected", "false");
  // Answered in the row, it's gone from the list once the server says so, and the panel stays.
  await row(page, "prp_cos").getByRole("button", { name: /^Start/ }).click();
  await expect(row(page, "prp_cos")).toContainText("Start by you");
  await expect(panel).toBeVisible();
});

test("your forge drafts are need rows (Arugula #1629): what and where, who wrote it; Send yours, Discard asks; a failed send says why in red", async ({ page }, info) => {
  const draft = (id: string, more: Record<string, unknown>) => ({ id, project: ARUGULA, repo: "arugula-salad/arugula", repo_id: 1, number: 71, item: "pr", item_title: "Rows show checks", kind: "comment", event: null, title: null, body: "Rebased on main.", state: "waiting", author: "acct_a", agent: "mcp:claude", machine: "m1", machine_name: "dust", created_at: NOW - 180_000, updated_at: NOW, sent_at: null, sent_url: null, error: null, ...more });
  await page.route("**/api/forge/drafts", (r) =>
    r.fulfill({ json: { drafts: [draft("fd_1", {}), draft("fd_2", { kind: "review", event: "APPROVE", body: "", state: "failed", error: 'Required status check "webkit" is failing' })] } }),
  );
  await openInbox(page);
  const list = page.locator('[data-inbox-group="draft"]');
  const one = list.locator('[data-draft="fd_1"]');
  await expect(one).toHaveAttribute("data-need", "draft");
  await expect(one.locator("[data-row-title]")).toHaveText("Comment on arugula-salad/arugula#71 Rows show checks");
  await expect(one).toContainText("claude on dust, for you");
  await one.locator(".k-row-line").click();
  await expect(one.locator("[data-need-line]")).toHaveText("Rebased on main.");
  await expect(one.locator("[data-draft-send]")).toHaveClass(/is-primary/);
  const failed = list.locator('[data-draft="fd_2"]');
  await failed.locator(".k-row-line").click();
  await expect(failed.locator("[data-draft-why]")).toHaveClass(/is-failed/);
  await expect(failed.locator("[data-draft-why]")).toContainText("webkit");
  await page.screenshot({ path: info.outputPath("inbox-drafts.png") });
  await failed.locator("[data-draft-discard]").click();
  await expect(page.getByText("Discard this draft?")).toBeVisible();
});

test("the Inbox says review requests sent to a team aren't listed yet (#1648)", async ({ page }, info) => {
  await openInbox(page);
  const note = page.locator("[data-platform-inbox] [data-inbox-team-note]");
  await expect(note).toHaveText("Review requests sent to a team aren't listed yet.");
  // In the card, inset as its rows are, not flush to the column (Arugula #1735).
  const card = page.locator("[data-platform-inbox] .inbox-list:has([data-inbox-team-note])");
  await expect(card).toHaveCount(1);
  const [c, n] = [(await card.boundingBox())!, (await note.boundingBox())!];
  expect(n.x).toBeGreaterThan(c.x + 4);
  expect(n.y + n.height).toBeLessThanOrEqual(c.y + c.height);
  await page.screenshot({ path: info.outputPath("inbox-place.png") });
});

test("the asks are the list beside it (Arugula #2467): grouped by project, a click opens one alone in the thing, and closing it shows them all", async ({ page }, info) => {
  await openInbox(page);
  const list = page.locator('[data-work-list="open"][data-work-list-of="inbox"]');
  await expect(list.locator("[data-work-group]").first()).toHaveAttribute("data-work-group", "Arugula");
  // Yours first in its project, then Jo's, saying whom it's for.
  await expect(list.locator('[data-work-row="prp_1"]')).toHaveAttribute("data-work-need", "true");
  await expect(list.locator('[data-work-row="prp_2"]')).toContainText("for Jo");
  await expect(list.locator('[data-work-row="room:dm_1"]')).toBeVisible();
  await list.locator('[data-work-row="iss_7:mentioned"] .k-row-line').click();
  await expect(page).toHaveURL(/\/inbox$/);
  await expect(row(page, "iss_7:mentioned")).toHaveAttribute("data-open", "true");
  await expect(row(page, "prp_1")).toBeHidden();
  await expect(group(page, ARUGULA)).toBeHidden();
  await expect(list.locator('[data-work-row="iss_7:mentioned"]')).toHaveClass(/is-selected/);
  await page.screenshot({ path: info.outputPath("inbox-list-open.png") });
  // A teammate's, from the list: its fold opens with it.
  await list.locator('[data-work-row="prp_2"] .k-row-line').click();
  await expect(row(page, "prp_2")).toBeVisible();
  await expect(row(page, "iss_7:mentioned")).toBeHidden();
  // Closed, all of them again.
  await row(page, "prp_2").locator("button[aria-expanded]").first().click();
  await expect(row(page, "prp_1")).toBeVisible();
  await expect(row(page, "iss_7:mentioned")).toBeVisible();
});

test("the zoom keys walk the asks (Arugula #2468): ↵ on a row opens it alone and folds the list, ] the next, n the next that wants you, Esc back to the list", async ({ page }) => {
  await openInbox(page);
  const frame = page.locator("[data-work-frame].inbox-page");
  const list = page.locator('[data-work-list-of="inbox"]');
  const keys = await list.locator("[data-work-row]").evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset.workRow!));
  const needs = await list.locator("[data-work-row][data-work-need]").evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset.workRow!));
  expect(keys.length).toBeGreaterThan(2);
  await list.locator(`[data-work-row="${keys[0]}"] > .k-row-line`).focus();
  await page.keyboard.press("j");
  await expect(list.locator(`[data-work-row="${keys[1]}"] > .k-row-line`)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(frame).toHaveAttribute("data-list", "folded");
  await expect(row(page, keys[1]!)).toHaveAttribute("data-open", "true");
  await expect(row(page, keys[0]!)).toBeHidden();
  await page.keyboard.press("]");
  await expect(row(page, keys[2]!)).toHaveAttribute("data-open", "true");
  await expect(frame).toHaveAttribute("data-list", "folded");
  await page.keyboard.press("[");
  await expect(row(page, keys[1]!)).toHaveAttribute("data-open", "true");
  // n: the next that wants you after the open one, round to the first.
  const next = needs.find((k) => keys.indexOf(k) > 1) ?? needs.find((k) => k !== keys[1]);
  if (next) {
    await page.keyboard.press("n");
    await expect(row(page, next)).toHaveAttribute("data-open", "true");
  }
  await page.locator("body").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("Escape");
  await expect(frame).toHaveAttribute("data-list", "open");
});
