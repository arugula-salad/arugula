// A Doc's page on a phone (Arugula #1548), 390×844 portrait: one column,
// its head (the title, then its actions) above its body, its contents
// folded into the ⋯ (On this page, then Linked) rather than a rail, and
// the agent column a bar at its foot that opens again (Arugula #2480, until
// the phone layout, #2477), with no key chip. On a fixture page
// (doc-phone-page.tsx) with the app's agent panel; the platform's answers
// are this spec's. DOC_PHONE_SHOTS=DIR keeps its pictures.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const ID = "pdc_aaaa0009";
const SHOTS = process.env.DOC_PHONE_SHOTS;
const HOUR = 3_600_000;

const projects = [{ id: P, name: "Arugula", owner: { kind: "team", id: "tm_1", name: "Acme" }, team: { id: "tm_1", name: "Acme", role: "owner", members: [{ account: "acct_a", name: "Sam", role: "owner" }] } }];
const long = (n: number) => Array.from({ length: 20 }, (_, i) => `Line ${i} of part ${n}.`).join("\n\n");
const at = Date.now() - HOUR;
const view = {
  doc: { id: ID, project: P, title: "How agents want to work: a long title that wraps on a phone", author: "acct_a", agent: { machine: "m_dust", machine_name: "dust", session: "docs-agent" }, sections: 2, written: 2, rev: 1, created_at: at, updated_at: at },
  sections: [
    { id: "s1", heading: "Before", intent: "", body: long(1), rev: 1 },
    { id: "s2", heading: "The day", intent: "", body: long(2), rev: 1 },
  ],
  assets: [],
  writer: true,
  deleter: true,
  link: null,
};

async function open(page: Page) {
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  await page.route(/\/api\/projects$/, (r) => json(r, { me: { account: "acct_a", login: "sam", name: "Sam" }, projects, hosted: false }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}/boards$`), (r) => json(r, { boards: [{ board: "brd_aaaa0001", title: "Launch", strip: true, rows: 0 }] }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}$`), (r) => json(r, view));
  const body = await fixturePage("./doc-phone-page.tsx");
  await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(`/p/${P}/docs/${ID}`);
}

test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

test("a Doc on a phone is one column: its head, then its body, its contents in the ⋯, and no key chips", async ({ page }) => {
  await open(page);
  const title = page.locator(".doc-title");
  await expect(title).toContainText("How agents want to work");
  // The byline reads as the reader's own agent (Arugula #1559).
  await expect(page.locator("[data-doc-maker]")).toHaveText("your agent on dust");
  const first = page.locator('[data-section="s1"]');
  await expect(first).toBeInViewport();
  await expect(first.locator(".doc-heading")).toHaveText("Before");
  // One column: the title is whole (not clipped by its box) and above the body, as wide as the page allows.
  const t = (await title.boundingBox())!;
  const f = (await first.boundingBox())!;
  expect(t.y + t.height).toBeLessThanOrEqual(f.y);
  await expect(title).toBeInViewport({ ratio: 1 });
  // Its actions under it.
  expect((await page.locator(".doc-head [data-doc-more]").boundingBox())!.y).toBeGreaterThanOrEqual(t.y + t.height);
  expect(f.width).toBeGreaterThan(300);
  // No rail of contents, and the agent panel a bar at the foot, under the Doc (Arugula #2480).
  await expect(page.locator("[data-doc-toc]")).toBeHidden();
  // On a phone the column is its parts on the page (Arugula #2466): the chief of staff's strip on top, the panel (here its bar) under the Doc.
  const col = page.locator("[data-agent-column]");
  await expect(col).toHaveCount(1);
  await expect(col).toHaveAttribute("data-agent-folded", "");
  const strip = col.locator("> [data-panel-open]");
  await expect(strip).toBeVisible();
  const s = (await strip.boundingBox())!;
  expect(s.width).toBeGreaterThan(300);
  expect(s.height).toBeLessThan(60);
  expect(s.y).toBeGreaterThanOrEqual(f.y + f.height);
  expect((await col.locator("> [data-chief-strip]").boundingBox())!.y).toBeLessThan(t.y);
  // No key chips on touch.
  await expect(page.locator(".k-kbd:visible")).toHaveCount(0);
  // Nothing scrolls sideways.
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/doc-phone.png` });
  // The contents: On this page and Linked, in the ⋯; a section's item scrolls to it.
  await page.locator(".doc-head [data-doc-more]").click();
  const items = page.locator("[role=menu] [data-doc-toc-go]");
  await expect(items).toHaveText(["Before", "The day"]);
  await expect(page.locator("[role=menu] [data-doc-board=brd_aaaa0001]")).toContainText("Launch");
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/doc-phone-contents.png` });
  await items.nth(1).click();
  await expect(page.locator('[data-section="s2"] .doc-heading')).toBeInViewport();
});

test("a Doc's folded agent panel opens from its bar, and folds to it again (Arugula #2480)", async ({ page }) => {
  await open(page);
  const col = page.locator("[data-agent-column]");
  await col.locator("> [data-panel-open]").tap();
  await expect(col).not.toHaveAttribute("data-agent-folded", "");
  const panel = col.locator("> [data-panel-col] [data-kit=panel]");
  await panel.scrollIntoViewIfNeeded();
  expect((await panel.boundingBox())!.height).toBeGreaterThan(300);
  await expect(col.locator("> [data-panel-open]")).toHaveCount(0);
  // The chief of staff's strip stays at the top of the screen.
  await expect(col.locator("> [data-chief-strip]")).toBeInViewport();
  await panel.locator("[data-panel-collapse]").tap();
  await expect(col.locator("> [data-panel-open]")).toBeVisible();
  await expect(col.locator("> [data-panel-col]")).toHaveCount(0);
});
