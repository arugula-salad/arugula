// A Doc page's title leads its sections (Arugula #1683): the display face
// is condensed, so its size is the display title's (--text-display), at
// least 1.6× a section's h2, at 1440 and 1000 wide, dark and light. On the
// Doc phone page's fixture (doc-phone-page.tsx), in production's CSS order.
// DOC_TITLE_SHOTS=DIR keeps its pictures.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const ID = "pdc_aaaa0009";
const SHOTS = process.env.DOC_TITLE_SHOTS;
const at = Date.now() - 3_600_000;

const projects = [{ id: P, name: "Arugula", owner: { kind: "team", id: "tm_1", name: "Acme" }, team: { id: "tm_1", name: "Acme", role: "owner", members: [{ account: "acct_a", name: "Sam", role: "owner" }] } }];
const view = {
  doc: { id: ID, project: P, title: "Where the agent panel lives", author: "acct_a", agent: { machine: "m_dust", machine_name: "dust", session: "docs-agent" }, sections: 2, written: 2, rev: 1, created_at: at, updated_at: at },
  sections: [
    { id: "s1", heading: "The decision", intent: "", body: "The panel stays on the right, folded to a bar on a phone.\n\nIt opens with the key chip, or a click on its bar.", rev: 1 },
    { id: "s2", heading: "Why", intent: "", body: "People read a Doc beside the agent writing it.", rev: 1 },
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
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}/boards$`), (r) => json(r, { boards: [] }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}$`), (r) => json(r, view));
  const body = await fixturePage("./doc-phone-page.tsx", { appLast: true });
  await page.route(/\/p\/prj_/, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(`/p/${P}/docs/${ID}`);
  await expect(page.locator(".doc-page .doc-heading").first()).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

const px = (page: Page, sel: string) => page.locator(sel).first().evaluate((e) => parseFloat(getComputedStyle(e).fontSize));

for (const width of [1440, 1000]) {
  test(`a Doc page's title is at least 1.6× its h2 at ${width} wide, dark and light`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    for (const theme of ["dark", "light"]) {
      await page.addInitScript((t) => localStorage.setItem("arugula-appearance", JSON.stringify({ theme: t, preset: "arugula", light: null, warmth: 0, depth: 0 })), theme);
      await open(page);
      await expect(page.locator("html")).toHaveAttribute("data-scheme", theme);
      if (SHOTS) await page.screenshot({ path: `${SHOTS}/doc-${width}-${theme}.png` });
      const title = await px(page, ".doc-page .doc-title");
      const h2 = await px(page, ".doc-page .doc-heading");
      await expect(page.locator(".doc-page .doc-title")).toHaveCSS("font-family", /Big Shoulders/);
      expect.soft(title / h2, `${title}px over ${h2}px`).toBeGreaterThanOrEqual(1.6);
    }
  });
}
