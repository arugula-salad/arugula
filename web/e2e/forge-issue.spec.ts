// M37: an issue as a block, against a fake Forgejo served here (Codeberg's
// recorded #14556, moved onto this repo and changed as each test needs),
// the stand-in `tea` the config puts on the daemon's PATH (this spec
// writes its logins), and the stand-in Claude Code (the config's fake ACP
// agent). Nothing here reaches a real forge or a real agent.
//
// Opened from a pane's menu ("Open issue…"), the block shows the issue,
// what waits on you (it was given to you) and the PRs that refer to it. An
// agent's new issue is a draft on its own block, edited and sent (or
// dropped) there. *Agent on this* makes a branch and worktree from main in a clone,
// starts the agent there with the issue as its prompt, puts the two in a
// tab of their own, and when the fake lists a PR from that branch, its PR
// block joins them.

import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer, type Server, type ServerResponse } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { menu, paneEl, panes, reset } from "./helpers";
import { listen } from "./ports";

const TOKEN = "e2e-forge-token";
const REPO = "jhgaylor/illogical";
const N = 14556;
const fixture = (dir: string, f: string) =>
  JSON.parse(readFileSync(new URL(`../../crates/daemon/tests/fixtures/forgejo/${dir}/${f}`, import.meta.url), "utf8"));

let origin = "";
let server: Server;
let dir = "";
let issues: Record<number, Record<string, any>> = {};
let timelines: Record<number, Record<string, unknown>[]> = {};
let pulls: Record<string, any>[] = [];
const writes: { route: string; body: any; auth: string }[] = [];

function json(res: ServerResponse, status: number, v: unknown, headers: Record<string, string> = {}) {
  res.writeHead(status, { "content-type": "application/json", ...headers }).end(JSON.stringify(v));
}

/** #14556 on this repo: open, given to jhgaylor by sam, a linked PR. */
function fresh() {
  const it = fixture("codeberg-forgejo-14556", "item.json");
  Object.assign(it, { title: "Add a frobnicator to the CLI", body: "The CLI needs a `frobnicate` command.", html_url: `${origin}/${REPO}/issues/${N}`, assignees: [{ login: "jhgaylor" }] });
  issues = { [N]: it };
  const tl = (fixture("codeberg-forgejo-14556", "timeline.json") as Record<string, any>[]).filter((e) => e.type !== "comment");
  for (const e of tl) if (e.type === "assignees") Object.assign(e, { user: { login: "sam" }, assignee: { login: "jhgaylor" } });
  timelines = { [N]: tl };
  pulls = [];
  writes.length = 0;
}

const git = (cwd: string, ...args: string[]) => execFileSync("git", args, { cwd, encoding: "utf8" }).trim();

test.describe.configure({ mode: "serial" });

test.beforeAll(async () => {
  server = createServer((req, res) => {
    const u = new URL(req.url!, "http://forge");
    if (req.headers.authorization !== `token ${TOKEN}`) return json(res, 401, { message: "token is required" });
    const p = u.pathname.replace(`/api/v1/repos/${REPO}`, "");
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      let m: RegExpMatchArray | null;
      if (req.method === "GET") {
        if (u.pathname === "/api/v1/user") return json(res, 200, { id: 1, login: "jhgaylor" });
        if (u.pathname === "/api/v1/user/teams") return json(res, 200, []);
        if (p === "") return json(res, 200, { full_name: REPO, default_branch: "main", ssh_url: `ssh://git@git.example/${REPO}.git` });
        if ((m = p.match(/^\/issues\/(\d+)$/))) return issues[+m[1]] ? json(res, 200, issues[+m[1]]) : json(res, 404, { message: "no issue" });
        if ((m = p.match(/^\/issues\/(\d+)\/timeline$/))) {
          const tl = timelines[+m[1]] ?? [];
          return json(res, 200, tl, { "x-total-count": String(tl.length) });
        }
        if (p === "/pulls") return json(res, 200, pulls);
        if ((m = p.match(/^\/pulls\/(\d+)$/))) {
          const pr = pulls.find((x) => x.number === +m![1]);
          return pr ? json(res, 200, pr) : json(res, 404, { message: "no pull" });
        }
        if (p.match(/^\/pulls\/\d+\/reviews$/)) return json(res, 200, []);
        if (p.startsWith("/commits/") && p.endsWith("/status")) return json(res, 200, { state: "pending", total_count: 0, statuses: [] });
        return json(res, 404, { message: "not here" });
      }
      const b = JSON.parse(body || "{}");
      writes.push({ route: p, body: b, auth: req.headers.authorization! });
      if (p === "/issues") {
        const n = 15000 + writes.length;
        const it = { ...fixture("codeberg-forgejo-14556", "item.json"), number: n, title: b.title, body: b.body, assignees: [], labels: [], comments: 0, html_url: `${origin}/${REPO}/issues/${n}` };
        it.user = { login: "jhgaylor" };
        issues[n] = it;
        return json(res, 201, { number: n, html_url: it.html_url });
      }
      json(res, 404, { message: "not here" });
    });
  });
  origin = `http://127.0.0.1:${await listen(server)}`;
  const tea = process.env.ARUGULA_E2E_TEA_DIR!;
  writeFileSync(join(tea, "logins.json"), JSON.stringify([{ name: "e2e", url: origin, ssh_host: "", user: "jhgaylor", default: "false" }]));
  // main on a remote, and the person's clone of it.
  dir = mkdtempSync(join(tmpdir(), "ilg-e2e-issue-"));
  const work = join(dir, "work");
  execFileSync("git", ["init", "-q", "-b", "main", work]);
  git(work, "config", "user.email", "t@example.com");
  git(work, "config", "user.name", "t");
  writeFileSync(join(work, "a.txt"), "one\n");
  git(work, "add", ".");
  git(work, "commit", "-qm", "base");
  git(dir, "clone", "-q", "--bare", work, join(dir, "remote.git"));
  git(dir, "clone", "-q", join(dir, "remote.git"), join(dir, "clone"));
});

test.afterAll(() => {
  server.close();
  writeFileSync(join(process.env.ARUGULA_E2E_TEA_DIR!, "logins.json"), "[]");
  if (dir) rmSync(dir, { recursive: true, force: true });
});

const info = (page: Page, id: number) => page.evaluate((b) => window.__arugula.client.state!.panes.find((p) => p.id === b) ?? null, id);
const tabOf = (page: Page, id: number) => page.evaluate((b) => window.__arugula.client.tabOfPane(b)?.id ?? null, id);

test("an issue opens from the menu, given to you; an agent's new issue is a draft sent from its block", async ({ page }) => {
  fresh();
  await reset(page);
  const term = (await panes(page))[0];
  await menu(page, paneEl(page, term), "Open issue…");
  await page.locator(".prompt input").fill(`${origin}/${REPO}/issues/${N}`);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await panes(page)).length).toBe(2);
  const block = await page.evaluate(() => window.__arugula.client.state!.panes.find((p) => p.type === "forge")!.id);
  const el = page.locator(`[data-forge-block="${block}"]`);
  await expect(el).toHaveAttribute("data-forge-kind", "issue");
  await expect(el.locator("[data-item-head]")).toContainText(`#${N}Add a frobnicator to the CLI`);
  await expect(el.locator("[data-item-pill]")).toHaveText("Open");
  // The words the old block put around it are gone: no sentence under the
  // header, no heading over a single item, no polls line, no description line.
  await expect(el.locator("[data-item-next]")).toHaveCount(0);
  for (const gone of ["opened by", "assigned to nobody", "Waiting on you", "No agent on it", "polls", "Pull requests ("])
    await expect(el).not.toContainText(gone);
  await expect(el.locator("h4")).toHaveCount(0);
  await expect(el.locator("[data-item-facts]")).toBeVisible();
  // Looking at it, what's there is seen; then sam gives it to you.
  await expect(el.locator('[data-item-next]')).toHaveCount(0);
  timelines[N].push({ id: 99001, type: "assignees", created_at: "2099-01-01T00:00:00Z", user: { login: "sam" }, assignee: { login: "jhgaylor" }, removed_assignee: false });
  issues[N].updated_at = "2026-10-03T05:00:00Z";
  await expect(el.locator('[data-item-next="warn"]')).toContainText("assigned to you by sam");
  await expect.poll(async () => (await info(page, block))?.reason?.kind).toBe("input");
  await expect(el.locator('[data-linked="14571"]')).toContainText("enh: add org members");
  // A ForgeRef (Arugula #1629): the PR's mark, its id in mono, the whole of it the link.
  const ref = el.locator('[data-linked="14571"] a.k-ref');
  await expect(ref.locator("[data-pr]")).toBeVisible();
  await expect(ref.locator(".k-ref-id.m-id")).toHaveText("#14571");
  // Closed, it waits on no one: no strip, and the description going leaves
  // no line saying so.
  issues[N].state = "closed";
  issues[N].body = "";
  issues[N].updated_at = "2026-10-03T06:00:00Z";
  await expect(el.locator("[data-item-pill]")).toHaveText("Closed");
  await expect(el.locator("[data-item-next]")).toHaveCount(0);
  await expect(el.locator("[data-item-body]")).toHaveCount(0);
  await expect(el).not.toContainText("No description");
  await expect(el.locator("[data-agent-on]")).toHaveCount(0);
  await expect(el.getByRole("button", { name: "Comment" })).toHaveCount(0);
  issues[N].state = "open";
  issues[N].body = "The CLI needs a `frobnicate` command.";
  issues[N].updated_at = "2026-10-03T07:00:00Z";
  await expect(el.locator("[data-item-pill]")).toHaveText("Open");
  await expect(el.locator("[data-item-next]")).toContainText("assigned to you by sam");
  // Opened from a link with no clone of ours: the owner still gets the button.
  await expect(el.locator("[data-agent-on]")).toBeVisible();
  // No agent yet: no Agents tab.
  await expect(el.locator('[data-item-tab="agents"]')).toHaveCount(0);

  // An agent's new issue: a draft on a block of its own, its text shown once
  // (as Markdown), with the actions on the block rather than a card over it.
  // It names Forgejo: a reference that names no forge is GitHub's (#1009).
  const draftNew = (title: string) =>
    page.evaluate(
      ([repo, t, title]) =>
        window.__arugula.client
          .request("POST", "/api/blocks", { type: "forge", config: { issue: "new", provider: "forgejo", repo, title, body: "Memory grows.\n\n- **per frob**", agent: true }, split: t, local: true })
          .then((r) => r.json<{ block: number }>()),
      [REPO, term, title] as const,
    );
  const r = await draftNew("Frobs leak");
  const draft = page.locator(`[data-forge-block="${r.block}"]`);
  await expect(draft).toHaveAttribute("data-forge-new", "waiting");
  await expect(draft.locator(".forge-new-title")).toHaveText("Frobs leak");
  await expect(draft.locator(".forge-new-text li strong")).toHaveText("per frob");
  // On the kit (Arugula #1629): an issue's mark and Draft in the head, kit buttons, and axe finds nothing.
  await expect(draft.locator("[data-item-pill]")).toHaveText("Draft");
  await expect(draft.locator('[data-kit="button"][data-new-send]')).toBeVisible();
  const axe = async () => (await new AxeBuilder({ page }).include(`[data-forge-block="${r.block}"]`).withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"]).analyze()).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`);
  expect(await axe()).toEqual([]);
  await expect.poll(async () => (await info(page, r.block))?.ask?.id).toBe("new");
  await expect(page.locator('.pane-ask [data-ask="new"]')).toHaveCount(0);
  expect(writes).toEqual([]);
  // Edited in place and sent.
  await draft.locator("[data-new-edit]").click();
  await draft.getByRole("tab", { name: "Preview" }).click();
  await expect(draft.locator(".forge-new-edit li strong")).toHaveText("per frob");
  await draft.getByRole("tab", { name: "Write" }).click();
  expect(await axe()).toEqual([]);
  await draft.locator("[data-new-title]").fill("Frobs leak memory");
  await draft.locator("[data-new-send]").click();
  await expect.poll(() => writes.length).toBe(1);
  expect(writes[0]).toEqual({ route: "/issues", body: { title: "Frobs leak memory", body: "Memory grows.\n\n- **per frob**" }, auth: `token ${TOKEN}` });
  // The block is the issue now.
  await expect(draft).toHaveAttribute("data-forge-kind", "issue");
  await expect(draft.locator("[data-item-head]")).toContainText("Frobs leak memory");
  // Another, dropped from the block: nothing goes.
  const other = page.locator(`[data-forge-block="${(await draftNew("Nope")).block}"]`);
  await other.locator("[data-new-drop]").click();
  await expect(other).toHaveAttribute("data-forge-new", "dropped");
  await expect(other.locator("[data-new-dropped]")).toContainText("Discarded by");
  expect(writes.length).toBe(1);
});

test("Agent on this: the issue and its agent in a tab, on a branch of their own, and its PR joins them", async ({ page }) => {
  fresh();
  await reset(page);
  const clone = join(dir, "clone");
  const block = (await page.evaluate(
    ([repo, n, clone, api]) =>
      window.__arugula.client.openBlock({ type: "forge", config: { repo, number: n, kind: "issue", dir: clone, api, login: "e2e" }, local: true }),
    [REPO, N, clone, `${origin}/api/v1`] as const,
  ))!;
  const el = page.locator(`[data-forge-block="${block}"]`);
  await expect(el.locator("[data-item-pill]")).toHaveText("Open");
  await el.locator("[data-agent-on]").click();
  // The agent is the Agents tab's; Agent on this is gone from the footer.
  await el.locator('[data-item-tab="agents"]').click();

  const branch = "i14556-add-a-frobnicator-to-the";
  await expect(el.locator("[data-agent-link]")).toContainText(branch);
  const agent = await page.evaluate(() => window.__arugula.client.state!.panes.find((p) => p.type === "agent")?.id ?? null);
  expect(agent).not.toBeNull();
  // One tab, named for the issue.
  expect(await tabOf(page, agent!)).toBe(await tabOf(page, block));
  await expect
    .poll(() => page.evaluate((b) => window.__arugula.client.tabOfPane(b)?.name ?? null, block))
    .toBe(`#${N}`);
  // The worktree, on its branch from main, and the agent there with the issue.
  const wt = join(clone, ".arugula/worktrees", branch);
  expect(existsSync(join(wt, ".git"))).toBe(true);
  expect(git(wt, "rev-parse", "--abbrev-ref", "HEAD")).toBe(branch);
  await expect
    .poll(() =>
      page.evaluate(
        (a) =>
          window.__arugula.client
            .request("GET", `/api/blocks/${a}`)
            .then((r) => r.json<{ state: { entries: { type: string; text?: string }[] } }>())
            .then((v) => v.state.entries.find((e) => e.type === "user")?.text ?? ""),
        agent!,
      ),
    )
    .toContain(`<issue-text>\nTitle: Add a frobnicator to the CLI`);
  await expect(el.locator("[data-agent-pr-waiting]")).toBeVisible();

  // The agent's PR appears on the forge: its block joins the tab.
  const pr = fixture("forgejo-illogical-84", "item.json");
  Object.assign(pr, { number: 91, state: "open", merged: false, merged_at: null, html_url: `${origin}/${REPO}/pulls/91`, title: "Add a frobnicator" });
  pr.head.ref = branch;
  pr.head.repo.full_name = REPO;
  pulls = [pr];
  await expect(el.locator('[data-agent-pr="91"]')).toBeVisible({ timeout: 15_000 });
  const prBlock = await page.evaluate(
    (b) => window.__arugula.client.state!.panes.find((p) => p.type === "forge" && p.id !== b)?.id ?? null,
    block,
  );
  expect(prBlock).not.toBeNull();
  expect(await tabOf(page, prBlock!)).toBe(await tabOf(page, block));
  await expect(page.locator(`[data-forge-block="${prBlock}"] [data-item-head] .item-number`)).toHaveText("#91");
  await expect(el.locator("[data-agent-on]")).toHaveCount(0);
  expect(writes).toEqual([]);
});
