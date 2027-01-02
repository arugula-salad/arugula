// The Overview's Needs you (Lift 4, #1480), this project's slice of the
// Inbox, as kit NeedRows, the canvas's first panel (Arugula #2475): a row expands in place and
// answers there (a pane's permission or gate on its machine, an approval and a
// to-do through the Inbox), then shows a receipt for a few seconds and leaves (#1827); a teammate's asks fold
// into "N asks for Jo"; To do follows the asks, its how in a well and a note;
// alerts aren't here; the keys j k e y x D n ↵ move, expand, answer and
// open; the panel stays the chief of staff's alone. A question
// with options takes your own words too, through "Something else…" (#2048).
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { devices, expect, test, type Page } from "@playwright/test";
import { asking as asks, board, cli, launch, ME, overview, ovView, P, paneItem, say } from "./overview-fixture";

test.use({ permissions: ["local-network-access"] });

const fixtures = fileURLToPath(new URL("../../crates/daemon/tests/fixtures/", import.meta.url));
const needs = (page: Page) => page.locator("[data-needs-list]");
const row = (page: Page, id: string) => page.locator(`[data-need-item="${id}"]`);
const posted = (page: Page) => page.evaluate(() => (window as unknown as { __inboxPosted?: unknown[] }).__inboxPosted ?? []);

/** An Inbox item of the project's, the reader's unless `who` (an account) says whose. */
const item = (id: string, kind: string, title: string, more: Record<string, unknown> = {}) => ({
  id,
  kind,
  group: "decide",
  counts: !more.for || more.for === "acct_a",
  title,
  from: { name: "Chief of staff · Arugula" },
  subject: { type: "proposal", id, url: `/p/${P}/chat`, project: P },
  since: Date.now() - 7 * 60_000,
  ...more,
});
const APPROVAL = item("prp_start", "approval", "Start a worker on #12 on geek?", { lines: ["Repo: acme/app", "Why: the release waits on it."], answer: { via: "card", options: ["Start", "Not now"] } });
const TODO = item("prp_todo", "todo", "Swap the filament spool, then Done", { subject: { type: "proposal", id: "prp_todo", url: `/p/${P}/chat`, project: P, room: "room_staff", seq: 7 }, lines: ["Why: the printer stopped.", "1. Open the lid\n2. Swap the spool"], answer: { via: "todo", options: ["Done", "Can't"] }, since: Date.now() - 60_000 });
const ALERT = item("run_1:run_failed", "run_failed", "CI failed on main", { subject: { type: "run", id: "run_1", url: "/", project: P } });

/** A board's ask on #12 for the reader (Arugula #1580): the Inbox's item, and the row its board reads with it, which has its why and recommendation. */
const QUESTION = "Bring Steps back as a Lanes | Steps switch?";
// A board id as the platform makes them, so its address takes a slug.
const B = `brd_${"1580".padStart(32, "0")}`;
const BOARD_ASK = item("ask_1580", "board_ask", QUESTION, { from: { account: "acct_b" }, subject: { type: "board_row", id: "row_b", url: `/p/${P}/board/${B}/card/row_b`, project: P, board: B }, answer: { via: "board_answer", options: ["Lanes only", "A Lanes | Steps switch"] } });
const asking = () => {
  const l = launch();
  const v = { ...l, board: { ...l.board, id: B, title: "Design lift" } };
  const ask = { id: BOARD_ASK.id, who: "acct_a", who_name: "Sam", question: QUESTION, why: "Steps put open rows in order by what they wait on.", options: ["Lanes only", "A Lanes | Steps switch"], recommend: "A Lanes | Steps switch", asked_by: "claude@dust", raised: false, mine: true, can_answer: true, created_at: Date.now() - 7 * 60_000 };
  return { ...v, zones: v.zones.map((z) => ({ ...z, rows: z.rows.map((r) => (r.id === "row_b" ? { ...r, ask } : r)) })) };
};

/** A board's ask answers in place, as its board's card does, and Open lands on its row on the board with the ask open in its Needs you (#1580). */
async function boardAsk(page: Page, shot: (name: string) => string) {
  // The system's light or dark, for the screenshots.
  await page.addInitScript(() => localStorage.setItem("arugula-appearance", JSON.stringify({ palette: "system" })));
  await overview(page);
  await ovView(page, "Needs you");
  const answers: unknown[] = [];
  await page.route(`**/api/projects/${P}/boards`, (r) => r.fulfill({ json: { project: P, boards: [board(B, "Design lift")] } }));
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: asking() }));
  await page.route(`**/api/boards/${B}/asks/${BOARD_ASK.id}/answer`, (r) => (answers.push(r.request().postDataJSON()), r.fulfill({ json: asking() })));
  await say(page, [BOARD_ASK]);
  const r = row(page, BOARD_ASK.id);
  await expect(r).toHaveAttribute("data-need", "ask");
  await expect(r).toContainText("#12");
  await r.locator("button[aria-expanded]").first().click();
  // Its why and its options, the recommended one first (y) and marked.
  await expect(r).toContainText("Steps put open rows in order by what they wait on.");
  await expect(r.locator("[data-answer] .k-need-option")).toHaveText(["A Lanes | Steps switch", "Lanes only"]);
  await expect(r.locator("[data-answer]").first().locator(".k-need-rec")).toHaveText("recommended");
  await expect(r.locator("[data-answer] .k-need-rec")).toHaveCount(1);
  for (const scheme of ["dark", "light"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.screenshot({ path: shot(`board-ask-${scheme}.png`) });
  }
  // Open: the board, its row named, the ask open in its Needs you. The
  // board reads `#row=` as it opens and its filter then takes the hash
  // (boards/view.tsx), so the row is checked where Open went, not after.
  await page.evaluate(() => {
    const w = window as unknown as { __pushed: string[] };
    w.__pushed = [];
    const push = history.pushState.bind(history);
    history.pushState = (s, t, u) => (w.__pushed.push(String(u)), push(s, t, u));
  });
  await r.getByRole("button", { name: /^Open/ }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __pushed: string[] }).__pushed.at(-1))).toMatch(new RegExp(`/p/${P}[^/]*/boards/${B}[^/#]*#row=row_b$`));
  await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/boards/${B}[^/#]*(#.*)?$`));
  const there = page.locator(`[data-needs-list] [data-need-item="${BOARD_ASK.id}"]`);
  await expect(there).toContainText(QUESTION);
  await expect(there.getByRole("button", { name: /recommended/ })).toBeInViewport();
  await expect(page.locator("[data-board-drawer]")).toHaveCount(0);
  for (const scheme of ["dark", "light"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.screenshot({ path: shot(`board-ask-opened-${scheme}.png`) });
  }
  // Back on the Overview, answered in place, through the board's own route.
  await page.goBack();
  await expect(page.locator("[data-overview]")).toBeVisible();
  await ovView(page, "Needs you");
  await say(page, [BOARD_ASK]);
  await row(page, BOARD_ASK.id).locator("button[aria-expanded]").first().click();
  await row(page, BOARD_ASK.id).getByRole("button", { name: /recommended/ }).click();
  await expect.poll(() => answers).toEqual([{ option: "A Lanes | Steps switch", text: null }]);
  await expect(row(page, BOARD_ASK.id)).toContainText("A Lanes | Steps switch by you");
}

/** A Claude Code permission in the suite daemon's terminal (its hook), and the Inbox's item for it. */
async function permission(page: Page, term: number): Promise<string> {
  const dir = mkdtempSync(join(tmpdir(), "arugula-e2e-1480-"));
  const read = (n: string) => JSON.parse(readFileSync(join(fixtures, n), "utf8"));
  writeFileSync(join(dir, "pre.json"), JSON.stringify({ ...read("s18-hook-pretooluse-bash.json"), tool_name: "Bash", tool_input: { command: "npm test" }, tool_use_id: "toolu_1480" }));
  writeFileSync(join(dir, "perm.json"), JSON.stringify({ ...read("s18-hook-permission.json"), tool_name: "Bash", tool_input: { command: "npm test" } }));
  await page.evaluate(
    ({ term, line }) => fetch(`/api/panes/${term}/send`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: line, enter: true }) }),
    { term, line: `${cli} hook < ${dir}/pre.json; ${cli} hook < ${dir}/perm.json; echo hook-done-$((6*7))` },
  );
  // Its ask reaches the fleet before the Inbox lists it.
  await expect
    .poll(() => page.evaluate((t) => !!(window as unknown as { __app: { fleet: { panes: { id: number; info: { ask?: unknown } }[] } } }).__app.fleet.panes.find((p) => p.id === t)?.info.ask, term), { timeout: 15_000 })
    .toBe(true);
  return dir;
}

test.describe("on a computer", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("a pane's permission expands in place and is allowed in the row, on its machine; it shows a receipt", async ({ page }, info) => {
    const { term } = await overview(page);
    const dir = await permission(page, term);
    try {
      const host = await page.evaluate((t) => (window as unknown as { __app: { fleet: { panes: { id: number; host: string }[] } } }).__app.fleet.panes.find((p) => p.id === t)!.host, term);
      const it = { ...paneItem(host, term), kind: "permission", title: "Allow Bash: npm test" };
      await say(page, [it]);
      const r = row(page, it.id);
      await expect(r).toBeVisible();
      await expect(r).toHaveAttribute("data-need", "permission");
      await expect(r.locator("button[aria-expanded]").first()).toHaveAttribute("aria-expanded", "false");
      await expect(needs(page).locator("[data-needs-count]")).toHaveText("1");
      // It says whom it asks, in the needs colour, and where it is: no amber fill.
      await expect(r).toContainText("asks you");
      // Expanded: the command in a well, Allow and Deny with their keys.
      await r.locator("button[aria-expanded]").first().click();
      await expect(r.locator("[data-kit=well] pre")).toContainText("npm test");
      const allow = r.getByRole("button", { name: /^Allow/ });
      await expect(allow).toHaveAttribute("aria-keyshortcuts", "a");
      await page.screenshot({ path: info.outputPath("overview-needs-permission.png") });
      await allow.click();
      // Answered on its machine: the hook returned and the shell went on.
      await expect.poll(() => page.evaluate(async (p) => (await fetch(`/api/panes/${p}/capture?format=text`)).text(), term), { timeout: 15_000 }).toContain("hook-done-42");
      // A receipt where it was for a few seconds, though the Inbox drops it.
      await say(page, []);
      await expect(r).toContainText(/Allow by you/);
      await expect(r.getByRole("button", { name: /^Allow/ })).toHaveCount(0);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  test("an invite to a team is in Needs you, counted, and Decline drops it (Arugula #1830)", async ({ page }) => {
    const answered: string[] = [];
    let invited = [{ id: "inv_pluto", team: "tm_9", name: "Pluto", role: "editor", by_name: "Jo", expires: Date.now() + 6 * 86_400_000 }];
    await page.route("**/api/teams", (r) => r.fulfill({ json: { teams: [], asked: [], invited } }));
    await page.route("**/api/me/team-invites/**", (r) => {
      answered.push(new URL(r.request().url()).pathname);
      invited = [];
      return r.fulfill({ json: {} });
    });
    await overview(page);
    await say(page, []);
    const r = needs(page).locator('[data-need-team-invite="inv_pluto"]');
    await expect(r).toContainText("Join Pluto");
    await expect(needs(page).locator("[data-needs-count]")).toHaveText("1");
    await expect(needs(page).locator("[data-needs-none]")).toHaveCount(0);
    await r.locator("button[aria-expanded]").first().click();
    await expect(r).toContainText("Jo invited you to Pluto as an editor.");
    await r.getByRole("button", { name: /^Decline/ }).click();
    await expect.poll(() => answered).toEqual(["/api/me/team-invites/inv_pluto/decline"]);
    await expect(r).toHaveCount(0);
    await expect(needs(page).locator("[data-needs-none]")).toBeVisible();
  });

  test("a pane's several questions are answered in its row with its own form, on its machine (Arugula #1654)", async ({ page }) => {
    const { term } = await overview(page);
    // Claude Code's AskUserQuestion (three questions, one of several answers) through its hook, which prints what it was told.
    const input = fileURLToPath(new URL("s13-hook-ask.json", `file://${fixtures}`));
    await page.evaluate(
      ({ term, line }) => fetch(`/api/panes/${term}/send`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: line, enter: true }) }),
      { term, line: `out=$(${cli} ask < ${input}); echo "asked-$((6*7))"; echo "$out" | grep -o '"Which [a-z ]*?":"[^"]*"'` },
    );
    await expect
      .poll(() => page.evaluate((t) => !!(window as unknown as { __app: { fleet: { panes: { id: number; info: { ask?: unknown } }[] } } }).__app.fleet.panes.find((p) => p.id === t)?.info.ask, term), { timeout: 15_000 })
      .toBe(true);
    const host = await page.evaluate((t) => (window as unknown as { __app: { fleet: { panes: { id: number; host: string }[] } } }).__app.fleet.panes.find((p) => p.id === t)!.host, term);
    const it = { ...paneItem(host, term), title: "Which colour do you prefer?" };
    await say(page, [it]);
    const r = row(page, it.id);
    await r.locator("button[aria-expanded]").first().click();
    // The pane's own form: every question, and Open beside Submit.
    const form = r.getByRole("dialog", { name: "Which colour do you prefer?" });
    await expect(form.locator("[data-question]")).toHaveCount(3);
    await expect(r.getByRole("button", { name: /^Open its pane/ })).toBeVisible();
    await form.locator('[data-question="0"]').getByText("Blue", { exact: true }).click();
    await form.locator('[data-question="1"]').getByText("Apple", { exact: true }).click();
    await form.locator('[data-question="1"]').getByText("Plum", { exact: true }).click();
    await form.locator('[data-question="2"]').getByText("Cat", { exact: true }).click();
    await form.locator("[data-ask-submit]").click();
    // Answered on its machine: the hook was told each answer.
    const said = () => page.evaluate(async (p) => (await fetch(`/api/panes/${p}/capture?format=text`)).text(), term);
    await expect.poll(said, { timeout: 15_000 }).toContain("asked-42");
    expect(await said()).toContain('"Which colour do you prefer?":"Blue"');
    await say(page, []);
    await expect(r).toContainText(/answered by you/);
  });

  test("a pane's one question takes your own words: Something else… sends them as its Other, the agent is told them, and the row clears (Arugula #2048)", async ({ page }) => {
    const { term } = await overview(page);
    // Claude Code's AskUserQuestion with one question through its hook, which prints what it was told.
    const dir = mkdtempSync(join(tmpdir(), "arugula-e2e-2048-"));
    try {
      const hook = JSON.parse(readFileSync(join(fixtures, "s13-hook-ask.json"), "utf8"));
      writeFileSync(join(dir, "ask.json"), JSON.stringify({ ...hook, tool_input: { questions: hook.tool_input.questions.slice(0, 1) } }));
      await page.evaluate(
        ({ term, line }) => fetch(`/api/panes/${term}/send`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: line, enter: true }) }),
        { term, line: `out=$(${cli} ask < ${dir}/ask.json); echo "asked-$((6*7))"; echo "$out" | grep -o '"Which [a-z ]*?":"[^"]*"'` },
      );
      await expect
        .poll(() => page.evaluate((t) => !!(window as unknown as { __app: { fleet: { panes: { id: number; info: { ask?: unknown } }[] } } }).__app.fleet.panes.find((p) => p.id === t)?.info.ask, term), { timeout: 15_000 })
        .toBe(true);
      const host = await page.evaluate((t) => (window as unknown as { __app: { fleet: { panes: { id: number; host: string }[] } } }).__app.fleet.panes.find((p) => p.id === t)!.host, term);
      const it = { ...paneItem(host, term), title: "Which colour do you prefer?" };
      await say(page, [it]);
      const r = row(page, it.id);
      await r.locator("button[aria-expanded]").first().click();
      // Its options, and Something else… after them; no box until it's pressed.
      await expect(r.locator("[data-answer] .k-need-option")).toHaveText(["Red", "Blue"]);
      await expect(r.locator("[data-need-typed]")).toHaveCount(0);
      await r.getByRole("button", { name: "Something else…" }).click();
      const box = r.locator("[data-need-typed]");
      await expect(box).toBeFocused();
      await expect(r.locator("[data-need-send]")).toBeDisabled();
      // Typed in the row, `a` is a word, not an answer.
      await box.pressSequentially("a teal");
      await expect(box).toHaveValue("a teal");
      await box.press("Enter");
      // Answered on its machine: the hook was told the words as the answer.
      const said = () => page.evaluate(async (p) => (await fetch(`/api/panes/${p}/capture?format=text`)).text(), term);
      await expect.poll(said, { timeout: 15_000 }).toContain("asked-42");
      expect(await said()).toContain('"Which colour do you prefer?":"a teal"');
      await expect.poll(() => page.evaluate((t) => (window as unknown as { __app: { fleet: { panes: { id: number; info: { ask?: unknown } }[] } } }).__app.fleet.panes.find((p) => p.id === t)?.info.ask ?? null, term)).toBeNull();
      await say(page, []);
      await expect(r).toContainText("a teal by you");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  test("an approval answers through the Inbox with its option; a teammate's asks fold under one line and are neutral; alerts aren't here", async ({ page }) => {
    await overview(page);
    await say(page, [APPROVAL, item("prp_jo1", "approval", "Close the stale sessions?", { for: "acct_b" }), item("prp_jo2", "approval", "Start a lead on Later?", { for: "acct_b" }), ALERT]);
    const r = row(page, APPROVAL.id);
    await expect(r).toHaveAttribute("data-need", "approval");
    await expect(needs(page).locator("[data-needs-count]")).toHaveText("1");
    await expect(r.locator("button[aria-expanded]").first()).toContainText("chief of staff");
    // The alert is the board's and Running's, not here.
    await expect(row(page, ALERT.id)).toHaveCount(0);
    // Jo's two, folded into one line until it's opened; theirs say "asks Jo" and have no answers.
    const fold = page.locator('[data-needs-for="acct_b"]');
    await expect(fold.locator("button[aria-expanded]").first().first()).toHaveText(/2 asks for Jo/);
    await expect(row(page, "prp_jo1")).toHaveCount(0);
    await fold.locator("button[aria-expanded]").first().first().click();
    await expect(row(page, "prp_jo1")).toBeVisible();
    await row(page, "prp_jo1").locator("button[aria-expanded]").first().click();
    await expect(row(page, "prp_jo1")).toContainText("asks Jo");
    await expect(row(page, "prp_jo1").locator("[data-answer]")).toHaveCount(0);
    // Mine: its why and its terms in the panel labelled why, then Start (a) and Not now (x); Start goes to the Inbox as its choice.
    await r.locator("button[aria-expanded]").first().click();
    await expect(r.locator("[data-need-why]")).toHaveText(/^why\s*the release waits on it\.\s*Repo: acme\/app$/);
    await expect(r.locator("[data-need-line]")).toHaveText(["Repo: acme/app"]);
    await r.getByRole("button", { name: /^Start/ }).click();
    await expect.poll(() => posted(page)).toEqual([{ id: APPROVAL.id, choice: "Start" }]);
    await expect(r).toContainText(/Start by you/);
  });

  test("one inbox event, with the Overview and Needs you both shown, reads the project's Inbox once (Arugula #2110)", async ({ page }) => {
    await overview(page);
    await expect(needs(page)).toBeVisible();
    // The reads from here on, once the page's first ones are in.
    await expect(needs(page).locator("[data-needs-count]")).toHaveCount(1);
    await page.evaluate(() => void ((window as unknown as { __inboxReads: string[] }).__inboxReads = []));
    await say(page, [APPROVAL]);
    await expect(row(page, APPROVAL.id)).toBeVisible();
    // A second read would follow the first at once (#2110's was marked stale): give it time to come.
    await page.waitForTimeout(1_000);
    expect(await page.evaluate(() => (window as unknown as { __inboxReads: string[] }).__inboxReads)).toEqual([P]);
  });

  test("an answered ask shows its ✓ for a few seconds, then leaves on its own, with no reload; one answered elsewhere leaves too (Arugula #1827)", async ({ page }) => {
    await overview(page);
    const other = item("prp_other", "approval", "Close the stale sessions?", { answer: { via: "card", options: ["Close", "Not now"] } });
    await say(page, [APPROVAL, other]);
    const r = row(page, APPROVAL.id);
    await r.locator("button[aria-expanded]").first().click();
    await r.getByRole("button", { name: /^Start/ }).click();
    await expect.poll(() => posted(page)).toEqual([{ id: APPROVAL.id, choice: "Start" }]);
    await expect(r).toContainText(/Start by you/);
    // Gone within about 5 s, though the Inbox still lists it.
    await expect(r).toHaveCount(0, { timeout: 5_000 });
    await expect(row(page, other.id)).toBeVisible();
    // Answered on another device, or withdrawn by its agent: the Inbox drops it, and so does the list.
    await say(page, []);
    await expect(row(page, other.id)).toHaveCount(0, { timeout: 5_000 });
  });

  test("one count for asks, to-dos and the reviews asked of you; reviews are their own group, between the asks and To do, each with Review and On GitHub (Arugula #1654, #1789)", async ({ page }) => {
    await overview(page);
    const REVIEW = item("fi_7:review_requested", "review_request", "acme/app#7 Fix the installer", { group: "named", subject: { type: "pr", id: "fi_7", url: "https://github.com/acme/app/pull/7", project: P, pr_state: "open", checks: "passed" } });
    await say(page, [APPROVAL, TODO, REVIEW]);
    await expect(needs(page).locator("[data-needs-count]")).toHaveText("3");
    await expect(page.locator("[data-needs-todo]")).toContainText("To do");
    // Its own group, once, between the asks and To do.
    const heads = needs(page).locator("[data-needs-reviews] h3, [data-needs-todo] h3");
    await expect(heads).toHaveText(["Needs your review", "To do"]);
    await expect(needs(page).locator(`[data-need-item="${REVIEW.id}"]`)).toHaveCount(1);
    const groups = await needs(page).locator("[data-need-item]").evaluateAll((els) => els.map((e) => e.getAttribute("data-need-item")));
    expect(groups).toEqual([APPROVAL.id, REVIEW.id, TODO.id]);
    const r = row(page, REVIEW.id);
    await expect(r).toHaveAttribute("data-need", "review");
    await expect(r.locator('[data-inbox-pr="open"]')).toBeVisible();
    await r.locator("button[aria-expanded]").first().click();
    await expect(r.locator(`[data-need-github="${REVIEW.id}"]`)).toHaveAttribute("href", "https://github.com/acme/app/pull/7");
    // Review opens it here, as a PR block on your machine (R1), not on GitHub:
    // a pane of the Overview's, which stays where it is (Arugula #2368).
    const at = page.url();
    await r.locator(`[data-need-review="${REVIEW.id}"]`).click();
    const review = page.locator('[data-layout-pane][data-pane-kind="block"]', { has: page.locator(".k-pane-title", { hasText: "Review acme/app#7" }) });
    await expect(review).toBeVisible();
    await expect(review).toHaveAttribute("data-pane-focused", "");
    expect(page.url()).toBe(at);
  });

  test("every row has Open to its source, answered here or not: an approval's staff room at its card, a prompt's agent on its machine (Arugula #1654)", async ({ page }) => {
    await overview(page);
    const CARD = item("prp_card", "approval", "Close the stale sessions?", { subject: { type: "proposal", id: "prp_card", url: `/p/${P}/chat`, project: P, room: "room_staff", seq: 9 }, answer: { via: "card", options: ["Close", "Not now"] } });
    const PROMPT = paneItem("geek", 4);
    await say(page, [CARD, PROMPT]);
    const opened = async (id: string) => {
      await page.evaluate(() => {
        const w = window as unknown as { __pushed: string[] };
        w.__pushed = [];
        const push = history.pushState.bind(history);
        history.pushState = (s, t, u) => (w.__pushed.push(String(u)), push(s, t, u));
      });
      await row(page, id).locator("button[aria-expanded]").first().click();
      // Answered here, and still Open.
      await row(page, id).getByRole("button", { name: /^Open/ }).click();
      return page.evaluate(() => (window as unknown as { __pushed: string[] }).__pushed.at(-1));
    };
    await expect(row(page, CARD.id).locator("button[aria-expanded]").first()).toBeVisible();
    expect(await opened(CARD.id)).toMatch(/\/chat\/room_staff.*9/);
    await page.goBack();
    await say(page, [CARD, PROMPT]);
    expect(await opened(PROMPT.id)).toMatch(/machines\/geek.*4/);
  });

  test("a pane waiting at a gate offers Approve and Expire in its row, answered on its machine with the gate's key (#1546)", async ({ page }) => {
    await overview(page);
    const gate = { member: "delivery", op: "release", gate: "approve-release", env: "local", approvals: 0, needed: 1, source: { kind: "chant" } };
    await page.evaluate(
      ({ P, gate }) => {
        const fleet = (window as unknown as { __app: { fleet: { inject(p: unknown[]): void; request: unknown } } }).__app.fleet;
        // What it answers goes to its machine: kept here to look at.
        (window as unknown as { __acts: unknown[] }).__acts = [];
        fleet.request = async (_host: string, _method: string, path: string, body: unknown) => {
          if (path === "/api/attention/act") (window as unknown as { __acts: unknown[] }).__acts.push(body);
          return new Response("{}", { headers: { "content-type": "application/json" } });
        };
        fleet.inject([
          {
            key: "m_gate:5",
            host: "m_gate",
            id: 5,
            session: { id: 1, name: "main" },
            stale: false,
            person: { id: "me", name: "me", kind: "me" },
            driver: null,
            watchers: [],
            unread: 0,
            mention: false,
            info: {
              id: 5,
              title: "workspace",
              type: "workspace",
              attention: "needs_input",
              session_project: { id: P, name: "Arugula" },
              activity: { bps: 0, last_ms: Date.now() },
              reason: { kind: "gate", since_ms: 1000, headline: "delivery: release waits at gate approve-release", bundle: `gate:${P}`, gate, actions: ["allow", "expire"] },
            },
          },
        ]);
      },
      { P, gate },
    );
    const it = { ...paneItem("m_gate", 5), kind: "approval", title: "delivery: release waits at gate approve-release" };
    await say(page, [it]);
    const r = row(page, it.id);
    await r.locator("button[aria-expanded]").first().click();
    const approve = r.getByRole("button", { name: /^Approve/ });
    const expire = r.getByRole("button", { name: /^Expire/ });
    await expect(approve).toBeVisible();
    await expect(expire).toBeVisible();
    await expire.click();
    await expect.poll(() => page.evaluate(() => (window as unknown as { __acts: unknown[] }).__acts)).toEqual([{ action: "expire", pane: 5, id: "delivery/release/approve-release" }]);
    await expect(r).toContainText(/Expire by you/);
  });

  test("an agent block's permission, which its reason carries, is allowed in its row on its machine with the ask's id (Arugula #1737)", async ({ page }) => {
    await overview(page);
    await page.evaluate(
      ({ P }) => {
        const fleet = (window as unknown as { __app: { fleet: { inject(p: unknown[]): void; request: unknown } } }).__app.fleet;
        (window as unknown as { __acts: unknown[] }).__acts = [];
        fleet.request = async (_host: string, _method: string, path: string, body: unknown) => {
          if (path === "/api/attention/act") (window as unknown as { __acts: unknown[] }).__acts.push(body);
          return new Response("{}", { headers: { "content-type": "application/json" } });
        };
        // No hook draws it as a terminal's ask (no `info.ask`): the block's approval is in its reason.
        fleet.inject([
          {
            key: "m_agent:6",
            host: "m_agent",
            id: 6,
            session: { id: 1, name: "orders-total" },
            stale: false,
            person: { id: "me", name: "me", kind: "me" },
            driver: null,
            watchers: [],
            unread: 0,
            mention: false,
            info: {
              id: 6,
              title: "Orders total column",
              type: "agent",
              attention: "needs_input",
              session_project: { id: P, name: "Arugula" },
              activity: { bps: 0, last_ms: Date.now() },
              reason: { kind: "ask", since_ms: 1000, headline: "npm run db:migrate", ask: { id: "perm-7", what: "approve", agent: "claude" }, actions: ["allow", "deny"] },
            },
          },
        ]);
      },
      { P },
    );
    const it = { ...paneItem("m_agent", 6), kind: "permission", title: "Your agent waits for a permission" };
    await say(page, [it]);
    const r = row(page, it.id);
    await r.locator("button[aria-expanded]").first().click();
    await expect(r.getByRole("button", { name: /^Deny/ })).toBeVisible();
    await r.getByRole("button", { name: /^Allow/ }).click();
    await expect.poll(() => page.evaluate(() => (window as unknown as { __acts: unknown[] }).__acts)).toEqual([{ action: "allow", pane: 6, id: "perm-7" }]);
    await expect(r).toContainText(/Allow by you/);
  });

  test("a pane's ask this page only watches offers no answer and says why: remote input off on its machine, with what turns it on (Arugula #1860)", async ({ page }) => {
    await overview(page);
    await asks(page, [
      { host: "m_off", person: ME, ask: "npm test", watch: true },
      { host: "m_watch", person: ME, ask: "npm run lint", watch: true },
      { host: "m_mine", person: ME, ask: "npm run build" },
    ]);
    // m_off's machine says its remote input is off (`/api/host`'s features); m_watch's says nothing.
    await page.evaluate(() => {
      const fleet = (window as unknown as { __app: { fleet: { clientOf(h: string): unknown; request: unknown } } }).__app.fleet;
      const clientOf = fleet.clientOf.bind(fleet);
      fleet.clientOf = (h: string) => (h === "m_off" ? { features: { remote_input: false } } : clientOf(h));
      (window as unknown as { __acts: unknown[] }).__acts = [];
      fleet.request = async (_host: string, _method: string, path: string, body: unknown) => {
        if (path === "/api/attention/act") (window as unknown as { __acts: unknown[] }).__acts.push(body);
        return new Response("{}", { headers: { "content-type": "application/json" } });
      };
    });
    const items = [paneItem("m_off", 1), paneItem("m_watch", 2), paneItem("m_mine", 3)].map((i) => ({ ...i, kind: "permission", title: `Allow Bash on ${i.subject.machine}` }));
    await say(page, items);
    const [off, watch, mine] = items.map((i) => row(page, i.id));
    await off!.locator("button[aria-expanded]").first().click();
    await expect(off!.locator("[data-need-held]")).toHaveText("Remote input is off on m_off; arugulad sharing remote-input on there turns it on");
    await expect(off!.locator("[data-need-held] code")).toHaveText("arugulad sharing remote-input on");
    await expect(off!.getByRole("button", { name: /^(Allow|Deny)/ })).toHaveCount(0);
    // Its key answers nothing.
    await off!.locator("button[aria-expanded]").first().focus();
    await page.keyboard.press("a");
    await watch!.locator("button[aria-expanded]").first().click();
    await expect(watch!.locator("[data-need-held]")).toHaveText("You're watching this session, so you can't answer it here");
    await expect(watch!.getByRole("button", { name: /^(Allow|Deny)/ })).toHaveCount(0);
    // A pane it may steer still answers in its row.
    await mine!.locator("button[aria-expanded]").first().click();
    await expect(mine!.locator("[data-need-held]")).toHaveCount(0);
    await mine!.getByRole("button", { name: /^Allow/ }).click();
    await expect.poll(() => page.evaluate(() => (window as unknown as { __acts: { pane: number }[] }).__acts.map((a) => a.pane))).toEqual([3]);
  });

  test("a deploy waiting for your approval is a Needs-you row, and Open goes to its page, where the passkey approves it (Lift 7)", async ({ page }) => {
    await overview(page);
    const dep = `dep_${"0a".repeat(16)}`;
    const d = item(dep, "deploy_approval", "Deploy acme/app@0123abc to production", { from: { name: "Sam" }, subject: { type: "deploy", id: dep, url: `/deploys/${dep}`, project: P } });
    await say(page, [d]);
    const r = row(page, dep);
    await expect(r).toHaveAttribute("data-need", "approval");
    await r.locator("button[aria-expanded]").first().click();
    // No Approve in the row: a deploy takes the owner's passkey, on its page.
    await expect(r.getByRole("button", { name: /^Approve/ })).toHaveCount(0);
    await r.getByRole("button", { name: /^Open/ }).click();
    await expect(page).toHaveURL(new RegExp(`/deploys/${dep}$`));
  });

  test("To do follows the asks: its why, its how in a well to copy, a note with no secrets, and Done (D) sends the note", async ({ page }) => {
    await overview(page);
    await say(page, [APPROVAL, TODO]);
    await expect(page.locator("[data-needs-todo]")).toContainText("To do");
    const r = row(page, TODO.id);
    await expect(r).toHaveAttribute("data-need", "todo");
    await expect(r.locator("button[aria-expanded]").first()).toContainText("waits on you");
    await r.locator("button[aria-expanded]").first().click();
    await expect(r.locator("[data-need-why]")).toContainText("the printer stopped.");
    await expect(r.locator("[data-kit=well] pre")).toHaveText("1. Open the lid\n2. Swap the spool");
    await expect(r.getByRole("textbox", { name: /Note/ })).toBeVisible();
    await expect(r).toContainText("no secrets");
    await r.getByRole("textbox", { name: /Note/ }).fill("swapped to PETG");
    // D from the page (not the field) presses Done with the note.
    await r.locator("button[aria-expanded]").first().focus();
    await page.keyboard.press("Shift+D");
    await expect.poll(() => posted(page)).toEqual([{ id: TODO.id, choice: "Done", note: "swapped to PETG" }]);
    await expect(r).toContainText(/Done by you .* · swapped to PETG/);
  });

  test("the keys: j and k move and open, n is the next ask (Arugula #2475), a answers, Enter opens it where it is (e is unbound, #1534)", async ({ page }) => {
    await overview(page);
    const second = item("prp_close", "approval", "Close two sessions?", { answer: { via: "card", options: ["Approve", "Deny"] }, since: Date.now() - 3 * 60_000 });
    await say(page, [APPROVAL, second, TODO]);
    await expect(row(page, APPROVAL.id)).toBeVisible();
    await page.locator("body").click({ position: { x: 5, y: 5 } });
    // j: the first row, open and selected.
    await page.keyboard.press("j");
    await expect(row(page, APPROVAL.id)).toHaveAttribute("data-selected", "true");
    await expect(row(page, APPROVAL.id).locator("button[aria-expanded]").first()).toHaveAttribute("aria-expanded", "true");
    // e does nothing by default; n is the next ask; j moves on, k back.
    await page.keyboard.press("e");
    await expect(row(page, APPROVAL.id)).toHaveAttribute("data-selected", "true");
    await page.keyboard.press("n");
    await expect(row(page, second.id)).toHaveAttribute("data-selected", "true");
    await page.keyboard.press("k");
    await expect(row(page, APPROVAL.id)).toHaveAttribute("data-selected", "true");
    await page.keyboard.press("j");
    await expect(row(page, second.id)).toHaveAttribute("data-selected", "true");
    await page.keyboard.press("k");
    await expect(row(page, APPROVAL.id)).toHaveAttribute("data-selected", "true");
    // a answers the selected row the first way; y no longer does.
    await page.keyboard.press("j");
    await page.keyboard.press("y");
    await page.keyboard.press("a");
    await expect.poll(() => posted(page)).toEqual([{ id: second.id, choice: "Approve" }]);
    // Enter opens the selected one where it lives: its chat.
    await page.locator("body").click({ position: { x: 5, y: 5 } });
    await page.keyboard.press("j");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(new RegExp(`/p/${P}[^/]*/chat`));
  });

  test("the keys are in ? under Needs you, and their chips in the footer", async ({ page }) => {
    await overview(page);
    const ids = await page.evaluate(() => (window as unknown as { __arugulaKeys: () => string[] }).__arugulaKeys());
    for (const id of ["needs-down", "needs-up", "needs-yes", "needs-no", "needs-done", "needs-open"]) expect(ids).toContain(id);
    for (const id of ["needs-expand", "needs-next"]) expect(ids).not.toContain(id);
  });

  test("a board's ask answers in place, its why and recommendation shown; Open lands on its row with the ask open (#1580)", async ({ page }, info) => {
    await boardAsk(page, (n) => info.outputPath(n));
  });

  test("a board's ask is answered on purpose: no default button, no stray `a` once you've looked away (#1593)", async ({ page }) => {
    await overview(page);
    const answers: unknown[] = [];
    await page.route(`**/api/projects/${P}/boards`, (r) => r.fulfill({ json: { project: P, boards: [board(B, "Design lift")] } }));
    await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: asking() }));
    await page.route(`**/api/boards/${B}/asks/${BOARD_ASK.id}/answer`, (r) => (answers.push(r.request().postDataJSON()), r.fulfill({ json: asking() })));
    await say(page, [BOARD_ASK]);
    const r = row(page, BOARD_ASK.id);
    const line = r.locator("button[aria-expanded]").first();
    await line.click();
    await expect(r).toContainText("Steps put open rows in order by what they wait on.");
    // Each option is a plain button: the recommended one says so, and isn't the default.
    await expect(r.locator("[data-answer]")).toHaveCount(2);
    await expect(r.locator("[data-answer].is-primary")).toHaveCount(0);
    // Left open while you read elsewhere, `a` (or `g`, a pause, then `a`) answers nothing.
    await page.locator("body").click({ position: { x: 5, y: 5 } });
    await page.keyboard.press("a");
    await page.keyboard.press("g");
    await page.waitForTimeout(1_600);
    await page.keyboard.press("a");
    await page.waitForTimeout(300);
    expect(answers).toEqual([]);
    await expect(line).toHaveAttribute("aria-expanded", "true");
    // Back in the row, on purpose, `a` is its first answer.
    await line.focus();
    await page.keyboard.press("a");
    await expect.poll(() => answers).toEqual([{ option: "A Lanes | Steps switch", text: null }]);
  });

  test("a board's ask takes your own words too: Something else… opens a box, Send answers with the text and the row clears (Arugula #2048)", async ({ page }) => {
    await overview(page);
    const answers: unknown[] = [];
    await page.route(`**/api/projects/${P}/boards`, (r) => r.fulfill({ json: { project: P, boards: [board(B, "Design lift")] } }));
    await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: asking() }));
    await page.route(`**/api/boards/${B}/asks/${BOARD_ASK.id}/answer`, (r) => (answers.push(r.request().postDataJSON()), r.fulfill({ json: asking() })));
    await say(page, [BOARD_ASK]);
    const r = row(page, BOARD_ASK.id);
    await r.locator("button[aria-expanded]").first().click();
    await expect(r.locator("[data-answer]")).toHaveCount(2);
    await r.getByRole("button", { name: "Something else…" }).click();
    await expect(r.getByRole("button", { name: "Something else…" })).toHaveCount(0);
    await r.locator("[data-need-typed]").fill("Lanes, with Steps behind a key");
    await r.locator("[data-need-send]").click();
    await expect.poll(() => answers).toEqual([{ option: null, text: "Lanes, with Steps behind a key" }]);
    await expect(r).toContainText("Lanes, with Steps behind a key by you");
  });

  test("a long why reads as Markdown in a narrow pane: no sideways scroll, its links short and clickable, scrolled past the cutoff (#1622, Arugula #2226)", async ({ page }) => {
    await overview(page);
    const doc = `https://app.arugula.io/p/${P}/docs/pdc_663b1f4216eaef556${"0".repeat(13)}`;
    const long = `https://example.com/${"a-very-long-path-segment/".repeat(4)}end?q=${"x".repeat(10)}`;
    const why = [`Doc: ${doc}`, "", `Three takes. See ${long} for the old one.`, "", "- **A**: the old gantt", "- **B**: step columns", "", "Lorem ipsum dolor sit amet. ".repeat(36)].join("\n");
    expect(long.length).toBeGreaterThanOrEqual(120);
    expect(why.length).toBeGreaterThanOrEqual(1_200);
    const options = ["A: the old gantt, rebuilt (+ C's unlinked strip), which keeps every arrow", "B: step columns of cards", "C: longest chain first, as tracks"];
    const view = () => {
      const v = asking();
      return { ...v, zones: v.zones.map((z) => ({ ...z, rows: z.rows.map((r) => (r.ask ? { ...r, ask: { ...r.ask, why, options, recommend: options[0] } } : r)) })) };
    };
    await page.route(`**/api/projects/${P}/boards`, (r) => r.fulfill({ json: { project: P, boards: [board(B, "Design lift")] } }));
    await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: view() }));
    await page.route(`**/api/projects/${P}/docs`, (r) => r.fulfill({ json: { project: P, writer: false, docs: [{ id: `pdc_663b1f4216eaef556${"0".repeat(13)}`, title: "Steps view: three takes" }] } }));
    await say(page, [{ ...BOARD_ASK, answer: { via: "board_answer", options } }]);
    await needs(page).evaluate((e) => ((e as HTMLElement).style.width = "420px"));
    const r = row(page, BOARD_ASK.id);
    await r.locator("button[aria-expanded]").first().click();
    const w = r.locator("[data-need-why]");
    // Markdown: paragraphs, a list, bold; the Doc's link says its title, the long one its host and its end.
    await expect(w.locator("li")).toHaveCount(2);
    await expect(w.locator("strong")).toHaveCount(2);
    await expect(w.getByRole("link", { name: "Steps view: three takes" })).toHaveAttribute("href", doc);
    await expect(w.getByRole("link", { name: "example.com/…/end" })).toHaveAttribute("href", long);
    // Whole up to the cutoff, then scrolled inside it (Arugula #2226).
    await expect(r.locator("[data-need-body]")).toHaveAttribute("data-long", "true");
    // Nothing scrolls sideways, and every option shows in the pane.
    for (const el of [needs(page), r]) expect(await el.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
    const pane = (await needs(page).boundingBox())!;
    for (const b of await r.locator("[data-answer]").all()) {
      const box = (await b.boundingBox())!;
      expect(box.x + box.width).toBeLessThanOrEqual(pane.x + pane.width);
    }
  });

  test("moving to a pane's ask leaves the chief of staff alone in the panel: the column is its own (Arugula #2475)", async ({ page }) => {
    const { term, agent } = await overview(page);
    const host = await page.evaluate((t) => (window as unknown as { __app: { fleet: { panes: { id: number; host: string }[] } } }).__app.fleet.panes.find((p) => p.id === t)!.host, term);
    // The agent's block on #12 asks (as the Inbox says).
    await say(page, [{ ...paneItem(host, agent), title: "Which colour?" }]);
    await row(page, `${host}.${agent}:1`).locator("button[aria-expanded]").first().click();
    await expect(row(page, `${host}.${agent}:1`).locator("button[aria-expanded]").first()).toHaveAttribute("aria-expanded", "true");
    await expect(page.locator('[data-kit=panel] [data-tab^="agent:"]')).toHaveCount(0);
    await expect(page.locator("[data-kit=panel] [data-tab]")).toHaveCount(1);
  });
});

/** A Needs you item's parts (Arugula #2226), on a long item and a short one:
 * closed, who it's from and a summary line under it, marked "more below" only
 * when there is more; open, the whole question, its why and description whole
 * up to the cutoff and scrolled inside past it, at most four answers under
 * them, and Open, saying where, on a line of its own. */
async function anatomy(page: Page, phone: boolean, shot: (name: string) => string) {
  await page.addInitScript(() => localStorage.setItem("arugula-appearance", JSON.stringify({ palette: "system" })));
  await overview(page);
  if (phone) await ovView(page, "Needs you");
  const why = [
    "The release train for 0.70.313 has three user-visible PRs. One of them changes how Needs you draws on the phone.",
    ...Array.from({ length: 8 }, (_, i) => `Paragraph ${i + 1}: ${"what changes, what it risks and what waits on it. ".repeat(3)}`),
  ].join("\n\n");
  const options = ["Ship it alone today", "Ride Monday's train", "Hold for QA", "Drop it from 0.70", "A fifth, past the cap"];
  const question = "Ship #3561 (Needs you anatomy) on its own train today, or ride Monday's with the other two user-visible PRs and the release record?";
  const view = () => {
    const v = asking();
    return { ...v, zones: v.zones.map((z) => ({ ...z, rows: z.rows.map((r) => (r.ask ? { ...r, ask: { ...r.ask, question, why, options, recommend: options[0] } } : r)) })) };
  };
  await page.route(`**/api/projects/${P}/boards`, (r) => r.fulfill({ json: { project: P, boards: [board(B, "Design lift")] } }));
  await page.route(`**/api/boards/${B}`, (r) => r.fulfill({ json: view() }));
  const short = { ...TODO, id: "prp_short", lines: ["Why: the printer stopped."] };
  const next = { ...TODO, id: "prp_next", title: "Renew the domain", lines: ["Why: it lapses on Friday."] };
  await say(page, [{ ...BOARD_ASK, title: question, answer: { via: "board_answer", options } }, short, next]);
  const long = row(page, BOARD_ASK.id);
  const brief = row(page, short.id);
  // Closed: who it's from leads (its board and the agent that asked), not the question.
  await expect(long.locator("[data-row-title]")).toHaveText("Design lift · claude@dust");
  await expect(brief.locator("[data-row-title]")).toHaveText("Chief of staff · Arugula");
  await expect(long).not.toContainText(question);
  // Closed: the why's first sentence under it; more below only where there's more.
  await expect(long.locator("[data-row-sub]")).toHaveText(/^The release train for 0\.70\.313 has three user-visible PRs\.\s*more below$/);
  await expect(brief.locator("[data-row-sub]")).toHaveText("the printer stopped.");
  // The mark shows whole, inside the row, however long the sentence: the sentence is what's cut.
  const below = (await long.locator("[data-need-below]").boundingBox())!;
  const edge = (await long.boundingBox())!;
  expect(below.x + below.width).toBeLessThanOrEqual(edge.x + edge.width);
  // Once the rows have slid in (from 24px), not faded or moved mid-way: the metrics and the screenshots (Arugula #2393).
  await page.evaluate(() => Promise.all(document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity).map((a) => a.finished)));
  // Within a row its lines sit close; between rows there's clearly more (Arugula #2390):
  // the kind by the mark, a column down the list, and the summary under the kind, not the title.
  // Every box in one frame, and across from its row's own left edge, so a row still moving can't skew it (Arugula #2393).
  {
    const [l, b, n] = await page.evaluate(
      (ids) =>
        ids.map((id) => {
          const r = document.querySelector(`[data-need-item="${id}"]`)!;
          const edge = r.getBoundingClientRect();
          const at = (s: string) => {
            const e = r.querySelector(s);
            if (!e) return null;
            const b = e.getBoundingClientRect();
            return { left: b.left - edge.left, right: b.right - edge.left, top: b.top, bottom: b.bottom };
          };
          // The kind's words, not its box: a right-aligned kind's box is by the mark too.
          const words = document.createRange();
          const kind = r.querySelector(".k-row-kind");
          if (kind) words.selectNodeContents(kind);
          return { edge: { top: edge.top, bottom: edge.bottom }, title: at("[data-row-title]")!, sub: at("[data-row-sub] > span"), kind: at(".k-row-kind"), words: kind ? words.getBoundingClientRect().left - edge.left : null, mark: at(".k-row-line > .k-state") };
        }),
      [BOARD_ASK.id, short.id, next.id],
    );
    const { title, kind, mark, edge } = b;
    const sub = b.sub!;
    expect(sub.top - title.bottom).toBeLessThanOrEqual(4);
    expect(Math.max(n.edge.top - edge.bottom, edge.top - n.edge.bottom) + (title.top - edge.top)).toBeGreaterThanOrEqual(3 * Math.max(1, sub.top - title.bottom));
    expect(Math.abs(sub.left - (phone ? title.left : kind!.left))).toBeLessThanOrEqual(1);
    if (!phone) expect(b.words! - mark!.right).toBeLessThanOrEqual(12);
    // A wide pane, the kind on the title's line: a column down the list.
    if (kind!.top < title.bottom) expect(Math.abs(l.kind!.left - kind!.left)).toBeLessThanOrEqual(1);
  }
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.screenshot({ path: shot(`needs-anatomy-closed-${phone ? "phone" : "desktop"}-${scheme}.png`) });
  }
  // Open: the summary gives way to the why, whole up to the cutoff, then scrolled inside it.
  await long.locator("button[aria-expanded]").first().click();
  await expect(long.locator("[data-row-sub]")).toHaveCount(0);
  const body = long.locator("[data-need-body]");
  await expect(body).toHaveAttribute("data-long", "true");
  await expect(long.locator("[data-need-why]")).toContainText("Paragraph 8");
  // The question whole, on its own line under the mark and kind: nothing cut.
  const title = long.locator("[data-row-title]");
  await expect(title).toHaveText(question);
  expect(await title.evaluate((e) => e.scrollHeight <= e.clientHeight + 1)).toBe(true);
  expect((await title.boundingBox())!.y).toBeGreaterThan((await long.locator(".k-row-kind").boundingBox())!.y);
  const cut = await body.evaluate((e) => {
    const em = parseFloat(getComputedStyle(e).fontSize);
    return { height: e.clientHeight, scroll: e.scrollHeight, max: Math.min(18 * em, matchMedia("(max-width: 700px)").matches ? 0.4 * innerHeight : Infinity) };
  });
  expect(cut.height).toBeLessThanOrEqual(cut.max + 1);
  expect(cut.scroll).toBeGreaterThan(cut.height);
  // At most four answers, under the box, and Something else… after them.
  const answers = long.locator("[data-answer]");
  await expect(answers).toHaveText([/Ship it alone today/, /Ride Monday's train/, /Hold for QA/, /Drop it from 0\.70/]);
  const box = (await body.boundingBox())!;
  for (const a of await answers.all()) expect((await a.boundingBox())!.y).toBeGreaterThanOrEqual(box.y + box.height);
  // Open is a link, not an answer: no fill, saying where, on a footer line of its own under the answers, at its right.
  const open = long.locator("[data-need-open]");
  await expect(open).not.toHaveAttribute("data-answer");
  await expect(open).toHaveText(/^Open on its board/);
  expect(await open.evaluate((e) => getComputedStyle(e).backgroundColor)).toBe("rgba(0, 0, 0, 0)");
  const go = (await open.boundingBox())!;
  const other = (await long.locator("[data-need-other]").boundingBox())!;
  const foot = (await long.locator(".k-need-go").boundingBox())!;
  expect(go.y).toBeGreaterThanOrEqual(other.y + other.height);
  expect(Math.abs(go.x + go.width - (foot.x + foot.width))).toBeLessThanOrEqual(2);
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await long.screenshot({ path: shot(`needs-anatomy-long-${phone ? "phone" : "desktop"}-${scheme}.png`) });
  }
  // Scrolled to its end, the fade goes.
  await body.evaluate((e) => (e.scrollTop = e.scrollHeight));
  await expect(body).toHaveAttribute("data-end", "true");
  // The short one: whole, nothing to scroll.
  await brief.locator("button[aria-expanded]").first().click();
  const small = brief.locator("[data-need-body]");
  await expect(small).toContainText("the printer stopped.");
  await expect(small).not.toHaveAttribute("data-long");
  expect(await small.evaluate((e) => e.scrollHeight <= e.clientHeight)).toBe(true);
  await expect(brief.locator("[data-answer]")).toHaveCount(2);
  await expect(brief.locator("[data-need-open]")).toHaveText(/^Open in chat/);
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await brief.screenshot({ path: shot(`needs-anatomy-short-${phone ? "phone" : "desktop"}-${scheme}.png`) });
  }
}

test.describe("on a computer, its parts", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("a Needs you item's parts, long and short: a summary marked when there's more, the why open to the cutoff, four answers, Open apart (Arugula #2226)", async ({ page }, info) => {
    await anatomy(page, false, (n) => info.outputPath(n));
  });
});

test.describe("on a wide pane, its parts", () => {
  test.use({ viewport: { width: 1000, height: 900 } });

  test("a Needs you item's parts at full width: the kind by its mark, the summary under it, rows apart (Arugula #2226, #2390)", async ({ page }, info) => {
    await anatomy(page, false, (n) => info.outputPath(`wide-${n}`));
  });
});

test.describe("on a phone", () => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
  test.use({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch });

  test("a row fits the column, expanded, its answers in reach", async ({ page }, info) => {
    await overview(page);
    await ovView(page, "Needs you");
    await say(page, [{ ...APPROVAL, title: "Start a worker on #12 on geek, with a title that goes on and on and on and on and on?" }]);
    const r = row(page, APPROVAL.id);
    await r.locator("button[aria-expanded]").first().click();
    await expect(r.getByRole("button", { name: /^Start/ })).toBeVisible();
    expect(await needs(page).evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
    await page.screenshot({ path: info.outputPath("overview-needs-phone.png") });
  });

  test("a board's ask answers in place and Open lands on its row with the ask open (#1580)", async ({ page }, info) => {
    await boardAsk(page, (n) => info.outputPath(n));
  });

  test("a Needs you item's parts, long and short, on a phone: the cutoff stops at 40% of the screen (Arugula #2226)", async ({ page }, info) => {
    await anatomy(page, true, (n) => info.outputPath(n));
  });
});
