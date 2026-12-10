// M38: a GitHub pull request as a block, against a fake GitHub served here
// (S23's recorded cli/cli#13788: three builds red, now by jhgaylor) and the
// stand-in `gh` the config puts on the daemon's PATH.
//
// The block shows the check runs and that they failed, with *Rerun checks*
// (GitHub can; Forgejo can't); clicking it posts `rerun-failed-jobs` for
// the red workflow run with gh's token, and the jobs queue again. Polls
// are conditional: the fake sees `If-None-Match` and answers 304. Nothing
// here reaches GitHub.

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { createHash } from "node:crypto";
import { createServer, type Server, type ServerResponse } from "node:http";
import { expect, test } from "@playwright/test";
import { example } from "./doc-examples";
import { reset } from "./helpers";
import { listen } from "./ports";

const TOKEN = "e2e-github-token";
const REPO = "cli/cli";
const N = 13788;
const fixture = (f: string) =>
  JSON.parse(readFileSync(new URL(`../../crates/daemon/tests/fixtures/github/github-cli-cli-13788/${f}`, import.meta.url), "utf8"));

let origin = "";
let server: Server;
let item: Record<string, any>;
let runs: Record<string, any>[] = [];
const writes: { route: string; auth: string; body?: any }[] = [];
let notModified = 0;
/** Arugula #1789: reviews a test adds to the fixture's. */
let moreReviews: Record<string, unknown>[] = [];
/** Arugula #1789: whether the base branch has a merge queue. */
let queueOn = false;
/** Arugula #1789: what GraphQL says stands before the merge, when a test sets it. */
let gate: Record<string, unknown> | null = null;

function answer(res: ServerResponse, inm: string | undefined, v: unknown) {
  const body = JSON.stringify(v);
  const etag = `"${createHash("sha1").update(body).digest("hex")}"`;
  const h = { etag, "x-ratelimit-limit": "5000", "x-ratelimit-remaining": "4900", "x-ratelimit-resource": "core" };
  if (inm === etag) {
    notModified += 1;
    return res.writeHead(304, h).end();
  }
  res.writeHead(200, { "content-type": "application/json", ...h }).end(body);
}

test.beforeAll(async () => {
  item = fixture("item.json");
  item.user.login = "jhgaylor";
  item.requested_reviewers = [];
  runs = fixture("check_runs.json").check_runs;
  server = createServer((req, res) => {
    const u = new URL(req.url!, "http://github");
    if (req.headers.authorization !== `Bearer ${TOKEN}`) return res.writeHead(401).end('{"message":"Bad credentials"}');
    const inm = req.headers["if-none-match"] as string | undefined;
    const p = u.pathname.replace(`/repos/${REPO}`, "");
    let sent = "";
    req.on("data", (c) => (sent += c));
    req.on("end", () => {
      // Each poll of an open PR asks whether it's in a merge queue (#878): no queue here. Not a write.
      if (req.method === "POST" && u.pathname === "/graphql" && gate && sent.includes("mergeStateStatus")) {
        return res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ data: gate }));
      }
      if (req.method === "POST" && u.pathname === "/graphql") {
        const pullRequest = { id: "PR_node", isInMergeQueue: false, isMergeQueueEnabled: queueOn };
        return res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ data: { repository: { pullRequest } } }));
      }
      // Arugula #1789: a reply in a review thread.
      if (req.method === "POST" && p === `/pulls/${N}/comments/71/replies`) {
        writes.push({ route: p, auth: req.headers.authorization!, body: JSON.parse(sent) });
        return res.writeHead(201, { "content-type": "application/json" }).end(JSON.stringify({ id: 80, html_url: `https://github.com/${REPO}/pull/${N}#discussion_r80` }));
      }
      // #1800: a review, with its line comments.
      if (req.method === "POST" && p === `/pulls/${N}/reviews`) {
        writes.push({ route: p, auth: req.headers.authorization!, body: JSON.parse(sent) });
        return res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ id: 1, html_url: `https://github.com/${REPO}/pull/${N}#pullrequestreview-1` }));
      }
      if (req.method === "POST") {
        writes.push({ route: p, auth: req.headers.authorization! });
        for (const c of runs) if (c.conclusion === "failure") Object.assign(c, { status: "queued", conclusion: null });
        return res.writeHead(201).end();
      }
      if (u.pathname === "/user") return answer(res, inm, { login: "jhgaylor" });
      if (u.pathname === "/user/teams") return answer(res, inm, []);
      // Squash only, as GitHub tells a login that can push (UI audit #196).
      if (p === "") return answer(res, inm, { full_name: REPO, allow_merge_commit: false, allow_squash_merge: true, allow_rebase_merge: false });
      if (p === `/pulls/${N}`) return answer(res, inm, item);
      if (p.endsWith("/check-runs")) return answer(res, inm, { total_count: runs.length, check_runs: runs });
      if (p.endsWith("/status")) return answer(res, inm, { state: "pending", total_count: 0, statuses: [] });
      if (p === `/pulls/${N}/reviews`) return answer(res, inm, [...fixture("reviews.json"), ...moreReviews]);
      // Arugula #1789: what changed since a review.
      if (p.startsWith("/compare/"))
        return answer(res, inm, { files: [{ filename: "internal/url.go", sha: "blob1", status: "modified", additions: 1, deletions: 0, changes: 1, patch: "@@ -11,1 +11,2 @@\n \treturn u.EscapedPath()\n+\t// since your review" }] });
      // Arugula #1789: the threads already on it, one on a line a later push changed.
      if (p === `/pulls/${N}/comments`)
        return answer(res, inm, [
          { id: 71, path: "internal/url.go", line: 11, side: "RIGHT", user: { login: "mislav" }, body: "Why the escaped path?", created_at: "2026-10-03T01:00:00Z", html_url: "" },
          { id: 72, path: "internal/url.go", line: 11, side: "RIGHT", user: { login: "jhgaylor" }, body: "Spaces in names.", in_reply_to_id: 71, created_at: "2026-10-03T01:05:00Z", html_url: "" },
          { id: 73, path: "internal/url.go", line: null, side: "RIGHT", user: { login: "mislav" }, body: "Gone now.", created_at: "2026-10-02T01:00:00Z", html_url: "" },
        ]);
      if (p === `/pulls/${N}/files`) return answer(res, inm, [{ filename: "internal/url.go", sha: "blob1", status: "modified", additions: 1, deletions: 1, changes: 2, patch: "@@ -10,3 +10,3 @@ func DisplayURL(u string) string {\n \tp := u.Path\n-\treturn p\n+\treturn u.EscapedPath()\n }" }, { filename: "README.md", sha: "blob2", status: "modified", additions: 1, deletions: 0, changes: 1, patch: "@@ -1,1 +1,2 @@\n # cli\n+Paths are escaped." }]);
      if (p === `/issues/${N}/timeline`) return answer(res, inm, fixture("timeline.json"));
      res.writeHead(404).end('{"message":"Not Found"}');
    });
  });
  origin = `http://127.0.0.1:${await listen(server)}`;
  // The stand-in gh has a login for it (and no other host).
  writeFileSync(join(process.env.ARUGULA_E2E_TEA_DIR!, "gh-hosts"), `${origin.replace("http://", "")}\n`);
});

test.afterAll(() => {
  server.close();
  writeFileSync(join(process.env.ARUGULA_E2E_TEA_DIR!, "gh-hosts"), "");
});

test("red check runs on your GitHub PR rerun from the block", async ({ page }) => {
  await reset(page);
  const block = await page.evaluate(
    ([api, repo, number]) =>
      window.__arugula.client
        .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
        .then((r) => r.json<{ block: number }>())
        .then((r) => r.block),
    [origin, REPO, N] as const,
  );
  const el = page.locator(`[data-forge-block="${block}"]`);
  await expect(el.locator("[data-item-head] .item-number")).toHaveText(`#${N}`);
  await expect(el.locator("[data-item-head] .item-title")).toHaveText("fix: preserve percent-encoded path in DisplayURL");
  await expect(el.locator("[data-check]")).toHaveCount(11);
  // #408: one red strip, with its buttons; the sentences are tooltips and icons.
  const strip = el.locator("[data-item-next]");
  await expect(strip).toHaveAttribute("data-item-next", "danger");
  await expect(strip).toContainText("build (ubuntu-latest) and 2 more failed");
  await expect(el.locator('[data-item-tab="checks"]')).toHaveAttribute("data-tone", "danger");
  await expect(el.locator('[data-item-fact="checks"] .item-danger')).toHaveText("3");
  for (const gone of ["Waiting on you", "wants to merge", "checks failed", "polls", "no reviews"]) await expect(el).not.toContainText(gone);
  // Who you act as, and how it's read, are the source icon's tooltip.
  // M172: the reader's, not a pin (forge-pin.spec.ts): it says how it polls.
  const source = el.locator("[data-item-source]");
  await expect(source).toHaveAttribute("title", /as jhgaylor \(gh on /);
  await expect(source).toHaveAttribute("title", /polls/);
  await expect(source).not.toHaveAttribute("title", /Arugula cloud/);
  // On the rail too, with a rerun.
  await expect
    .poll(() => page.evaluate((b) => window.__arugula.client.info(b)?.reason?.actions ?? [], block))
    .toEqual(["rerun", "dismiss"]);
  // Polls are conditional: unchanged, they're 304s.
  await expect.poll(() => notModified).toBeGreaterThan(3);

  await el.locator("[data-rerun]").click();
  await expect.poll(() => writes.length).toBe(1);
  expect(writes[0]).toEqual({ route: "/actions/runs/28656994029/rerun-failed-jobs", auth: `Bearer ${TOKEN}` });
  // The jobs queue again: no longer failed.
  await expect(el.locator("[data-item-next]")).toHaveCount(0);
  await expect(el.locator('[data-check="queued"]')).toHaveCount(3);

  // #379, Arugula #1629: a queued check says so with its mark and word, and
  // is never amber (amber is what waits on you) nor the accent (working).
  const queued = el.locator('[data-check="queued"]');
  await expect(queued.locator('[data-state="idle"]')).toHaveCount(3);
  await expect(queued.first()).toContainText("queued");
});

// #964: a Doc draws a chart fence and shows an svg one; a forge's body is
// written by anyone who can open a PR, so there they stay code.
test("a chart or svg fence in a PR's description is code, not a chart or a picture", async ({ page }) => {
  const was = item.body;
  item.body = `${example("bar-chart.md")}\n${example("drawing.md")}`;
  try {
    await reset(page);
    const block = await page.evaluate(
      ([api, repo, number]) =>
        window.__arugula.client
          .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
          .then((r) => r.json<{ block: number }>())
          .then((r) => r.block),
      [origin, REPO, N] as const,
    );
    const body = page.locator(`[data-forge-block="${block}"] .forge-desc`);
    await expect(body.locator("pre")).toHaveCount(2);
    await expect(body.locator("pre").first()).toContainText('"type": "bar"');
    await expect(body.locator("pre").nth(1)).toContainText('<svg xmlns="http://www.w3.org/2000/svg"');
    await expect(body.locator("svg, img, .chart-box")).toHaveCount(0);
  } finally {
    item.body = was;
  }
});

// UI audit #196, kept through #408: Merge… offers only the methods the
// repository allows, and a squash-only repository offers Squash alone.
test("a squash-only repository's Merge… offers only Squash", async ({ page }) => {
  await reset(page);
  const block = await page.evaluate(
    ([api, repo, number]) =>
      window.__arugula.client
        .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
        .then((r) => r.json<{ block: number }>())
        .then((r) => r.block),
    [origin, REPO, N] as const,
  );
  const el = page.locator(`[data-forge-block="${block}"]`);
  await el.locator("[data-item-foot]").getByRole("button", { name: "Merge…", exact: true }).click();
  const choices = page.locator("[data-merge-sheet] [role=radio]");
  await expect(choices).toHaveText(["Squash"]);
  // Arugula #1789: and says what Merge will do.
  await expect(page.locator("[data-merge-says]")).toHaveText("Merges into trunk now (squash).");
});

// Arugula #1789: on a branch with a merge queue, the sheet says Merge joins
// it, and offers no method: the queue merges it its own way.
test("on a branch with a merge queue, Merge… says it joins the queue", async ({ page }) => {
  await reset(page);
  queueOn = true;
  try {
    const block = await page.evaluate(
      ([api, repo, number]) =>
        window.__arugula.client
          .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
          .then((r) => r.json<{ block: number }>())
          .then((r) => r.block),
      [origin, REPO, N] as const,
    );
    const el = page.locator(`[data-forge-block="${block}"]`);
    await expect.poll(() => page.evaluate((b) => window.__arugula.client.request("POST", `/api/blocks/${b}/call/state`, {}).then((r) => r.json<{ merge_queue?: boolean }>()).then((v) => v.merge_queue), block)).toBe(true);
    await el.locator("[data-item-foot]").getByRole("button", { name: "Merge…", exact: true }).click();
    await expect(page.locator("[data-merge-says]")).toHaveText("Joins trunk's merge queue: it merges when its group passes, by the queue's own method.");
    await expect(page.locator("[data-merge-sheet] [role=radio]")).toHaveCount(0);
    await expect(page.locator("[data-merge-confirm]")).toContainText("Add to the merge queue");
  } finally {
    queueOn = false;
  }
});

// Arugula #1789: the review threads already on a PR show under their
// lines on its Files, and Reply goes out at once, as the person.
test("a PR's review threads show under their lines, and Reply sends yours", async ({ page }) => {
  await reset(page);
  const block = await page.evaluate(
    ([api, repo, number]) =>
      window.__arugula.client
        .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
        .then((r) => r.json<{ block: number }>())
        .then((r) => r.block),
    [origin, REPO, N] as const,
  );
  const el = page.locator(`[data-forge-block="${block}"]`);
  await el.locator('[data-item-tab="files"]').click();
  const file = el.locator('[data-file="internal/url.go"]');
  await expect(file.locator("[data-file-threads]")).toHaveText("2 threads");
  const t = file.locator('[data-thread="71"]');
  await expect(t.locator("[data-thread-comment]")).toHaveCount(2);
  await expect(t.locator('[data-thread-comment="71"]')).toContainText("Why the escaped path?");
  await expect(t.locator('[data-thread-comment="72"]')).toContainText("jhgaylor");
  await expect(file.locator('[data-file-outdated] [data-thread="73"]')).toContainText("Gone now.");
  const before = writes.length;
  await t.locator('[data-reply="71"]').click();
  await t.locator("[data-reply-text]").fill("Fixed in the next push.");
  await t.locator("[data-reply-send]").click();
  await expect.poll(() => writes.length).toBe(before + 1);
  expect(writes.at(-1)).toEqual({ route: `/pulls/${N}/comments/71/replies`, auth: `Bearer ${TOKEN}`, body: { body: "Fixed in the next push." } });
  await expect(t.locator("[data-reply-box]")).toHaveCount(0);
});

// Arugula #1789: a PR's Files by directory; a directory folds.
test("a PR's Files are grouped by directory, each folding", async ({ page }) => {
  await reset(page);
  const block = await page.evaluate(
    ([api, repo, number]) =>
      window.__arugula.client
        .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
        .then((r) => r.json<{ block: number }>())
        .then((r) => r.block),
    [origin, REPO, N] as const,
  );
  const el = page.locator(`[data-forge-block="${block}"]`);
  await el.locator('[data-item-tab="files"]').click();
  await expect(el.locator("[data-dir]")).toHaveCount(2);
  await expect(el.locator("[data-dir-head]").first()).toContainText("(top level)");
  const dir = el.locator('[data-dir="internal"]');
  await expect(dir.locator("[data-dir-head]")).toContainText("internal/");
  await expect(dir.locator('[data-file="internal/url.go"]')).toBeVisible();
  await dir.locator("[data-dir-head]").click();
  await expect(dir.locator("[data-dir-head]")).toHaveAttribute("aria-expanded", "false");
  await expect(dir.locator("[data-file]")).toHaveCount(0);
  await expect(el.locator('[data-file="README.md"]')).toBeVisible();
});

// Arugula #1789: a PR opened to review it (a board's or the Overview's
// Review) leads with its Files; opened otherwise, with its checks.
test("a PR opened to review leads with its Files", async ({ page }) => {
  await reset(page);
  const open = (review: boolean) =>
    page.evaluate(
      ([api, repo, number, review]) =>
        window.__arugula.client
          .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number, review }, local: true })
          .then((r) => r.json<{ block: number }>())
          .then((r) => r.block),
      [origin, REPO, N, review] as const,
    );
  const reviewing = page.locator(`[data-forge-block="${await open(true)}"]`);
  await expect(reviewing.locator("[data-item-panel]")).toHaveAttribute("data-item-panel", "files");
  await expect(reviewing.locator('[data-file="internal/url.go"]')).toBeVisible();
  const plain = page.locator(`[data-forge-block="${await open(false)}"]`);
  await expect(plain.locator("[data-item-panel]")).toHaveAttribute("data-item-panel", "checks");
});

// Arugula #1789: a blocked PR says why, from GitHub's GraphQL: the
// approvals its rules need, the code owners asked, and whether yours counts.
test("a blocked PR says what its reviews need and whether your approval counts", async ({ page }) => {
  await reset(page);
  const saved = { runs: structuredClone(runs), state: item.mergeable_state, mergeable: item.mergeable };
  try {
    for (const c of runs) Object.assign(c, { status: "completed", conclusion: "success" });
    Object.assign(item, { mergeable_state: "blocked", mergeable: true });
    gate = {
      viewer: { login: "jhgaylor" },
      repository: {
        viewerPermission: "WRITE",
        pullRequest: {
          reviewDecision: "REVIEW_REQUIRED",
          mergeStateStatus: "BLOCKED",
          author: { login: "mislav" },
          baseRef: { branchProtectionRule: null, rules: { nodes: [{ type: "PULL_REQUEST", parameters: { requiredApprovingReviewCount: 2, requireCodeOwnerReview: true } }] } },
          reviewRequests: { nodes: [{ asCodeOwner: true, requestedReviewer: { combinedSlug: "cli/core" } }] },
          latestOpinionatedReviews: { nodes: [] },
        },
      },
    };
    const block = await page.evaluate(
      ([api, repo, number]) =>
        window.__arugula.client
          .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
          .then((r) => r.json<{ block: number }>())
          .then((r) => r.block),
      [origin, REPO, N] as const,
    );
    const el = page.locator(`[data-forge-block="${block}"]`);
    const why = "Needs 2 approvals, one from @cli/core; yours counts toward the number, not as a code owner's";
    await expect(el.locator("[data-item-next] .item-next-text")).toHaveText(why, { timeout: 15_000 });
    await expect(el.locator('[data-item-fact="mergeable"]')).toHaveAttribute("title", `Blocked: ${why}`);
  } finally {
    gate = null;
    runs.splice(0, runs.length, ...saved.runs);
    Object.assign(item, { mergeable_state: saved.state, mergeable: saved.mergeable });
  }
});

// Arugula #1789: a file marked viewed folds, says so, and is counted; the
// mark is the block's, so it's there after the tab is read again.
test("a PR's file marked viewed folds and is counted, and can be unmarked", async ({ page }) => {
  await reset(page);
  const block = await page.evaluate(
    ([api, repo, number]) =>
      window.__arugula.client
        .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
        .then((r) => r.json<{ block: number }>())
        .then((r) => r.block),
    [origin, REPO, N] as const,
  );
  const el = page.locator(`[data-forge-block="${block}"]`);
  await el.locator('[data-item-tab="files"]').click();
  const file = el.locator('[data-file="internal/url.go"]');
  await expect(file.locator(".dl").first()).toBeVisible();
  await file.locator('[data-file-view="on"]').click();
  await expect(file).toHaveAttribute("data-viewed", "");
  await expect(file.locator(".dl")).toHaveCount(0);
  await expect(el.locator("[data-files-viewed]")).toHaveText("1 of 2 files viewed");
  const kept = () => page.evaluate((b) => window.__arugula.client.request("POST", `/api/blocks/${b}/call/state`, {}).then((r) => r.json<{ viewed?: unknown }>()).then((v) => v.viewed), block);
  await expect.poll(kept).toEqual([{ path: "internal/url.go", sha: "blob1" }]);
  // j moves to the next file not yet viewed, opening it; README.md is the only one.
  const readme = el.locator('[data-file="README.md"]');
  await readme.locator(".diff-file-head").click();
  await expect(readme).not.toHaveClass(/open/);
  await file.locator(".diff-file-head").focus();
  await page.keyboard.press("j");
  await expect(readme).toHaveClass(/open/);
  await expect(readme.locator(".diff-file-head")).toBeFocused();
  await file.locator('[data-file-view="off"]').click();
  await expect(file).not.toHaveAttribute("data-viewed", "");
  await expect(el.locator("[data-files-viewed]")).toHaveCount(0);
});

// Arugula #1789: once you've reviewed, Files can show only what changed
// since, to read (no comments there), and go back to all of it.
test("a PR you reviewed shows what changed since your review", async ({ page }) => {
  await reset(page);
  moreReviews = [{ id: 77, user: { login: "jhgaylor" }, state: "COMMENTED", body: "", commit_id: "abc1234", submitted_at: "2026-10-03T00:00:00Z", html_url: "" }];
  try {
    const block = await page.evaluate(
      ([api, repo, number]) =>
        window.__arugula.client
          .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
          .then((r) => r.json<{ block: number }>())
          .then((r) => r.block),
      [origin, REPO, N] as const,
    );
    const el = page.locator(`[data-forge-block="${block}"]`);
    await el.locator('[data-item-tab="files"]').click();
    const scope = el.locator("[data-files-scope]");
    await expect(scope).toBeVisible();
    await scope.getByRole("radio", { name: "Since your review" }).click();
    await expect(el.locator("[data-files-since]")).toBeVisible();
    await expect(el.locator('[data-file="README.md"]')).toHaveCount(0);
    const file = el.locator('[data-file="internal/url.go"]');
    await expect(file).toContainText("since your review");
    await expect(file.locator("[data-line-add]")).toHaveCount(0);
    await expect(file.locator("[data-file-view]")).toHaveCount(0);
    await scope.getByRole("radio", { name: "All changes" }).click();
    await expect(el.locator('[data-file="README.md"]')).toBeVisible();
  } finally {
    moreReviews = [];
  }
});

// Arugula #1800: a PR reviewed in place. Files shows the patch; a line's "+"
// opens a box, and what's added waits under its line and counts on Review
// (one button: Approve, Request changes or Comment); approving sends it,
// against the head it was written on.
test("line comments on a PR's Files go out with the review", async ({ page }) => {
  await reset(page);
  const block = await page.evaluate(
    ([api, repo, number]) =>
      window.__arugula.client
        .request("POST", "/api/blocks", { type: "forge", config: { provider: "github", api, repo, number }, local: true })
        .then((r) => r.json<{ block: number }>())
        .then((r) => r.block),
    [origin, REPO, N] as const,
  );
  const el = page.locator(`[data-forge-block="${block}"]`);
  await el.locator('[data-item-tab="files"]').click();
  const file = el.locator('[data-file="internal/url.go"]');
  await expect(file.locator(".dl")).toHaveCount(4);
  // The added line (new 11), then the removed one (old 11).
  for (const [at, text] of [["R11", "escape it once"], ["L11", "this was right"]] as const) {
    await file.locator(`[data-line-add="${at}"]`).click();
    await file.locator("[data-line-text]").fill(text);
    await file.locator("[data-line-save]").click();
    await expect(file.locator("[data-pending]").filter({ hasText: text })).toBeVisible();
  }
  await expect(el.locator('[data-item-tab="files"]')).toHaveAttribute("data-tone", "warn");
  const review = el.locator("[data-review]");
  await expect(review.locator("[data-review-count]")).toHaveText("2");

  const before = writes.length;
  await review.click();
  const sheet = page.locator("[data-review-sheet]");
  await expect(sheet.locator("[role=radio]")).toHaveText(["Comment", "Approve", "Request changes"]);
  await expect(sheet.locator("[data-review-pending]")).toHaveText("Sends 2 line comments with it.");
  await sheet.getByRole("radio", { name: "Approve" }).click();
  await sheet.locator("[data-review-send]").click();
  await expect(sheet).toHaveCount(0);
  await expect.poll(() => writes.length).toBe(before + 1);
  expect(writes.at(-1)!.body).toEqual({
    event: "APPROVE",
    commit_id: item.head.sha,
    comments: [
      { path: "internal/url.go", line: 11, side: "RIGHT", body: "escape it once" },
      { path: "internal/url.go", line: 11, side: "LEFT", body: "this was right" },
    ],
  });
  // Sent, they're no longer held.
  await expect(review.locator("[data-review-count]")).toHaveCount(0);
  await expect(file.locator("[data-pending]")).toHaveCount(0);
});
