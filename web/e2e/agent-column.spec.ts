// The work sections' agent column (One layout, Arugula #2465): the same
// column beside a Doc and Settings as beside a board and a card
// (board-desk.spec.ts, card-ask.spec.ts), 360 px below a 1440 px window and
// 420 px from 1440 up, never folded, with whoever is in charge in front (a
// Doc's writer) and the chief of staff when nobody is. On the Doc page's
// fixture (doc-phone-page.tsx): the app's pages with its agent panel, and
// the platform's answers this spec's.
import { expect, test, type Page, type Route } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const P = "prj_aaaa0002";
const ID = "pdc_aaaa0009";
const at = Date.now() - 3_600_000;

const projects = [{ id: P, name: "Arugula", owner: { kind: "team", id: "tm_1", name: "Acme" }, team: { id: "tm_1", name: "Acme", role: "owner", members: [{ account: "acct_a", name: "Sam", role: "owner" }] } }];
const viewOf = (agent: unknown) => ({
  doc: { id: ID, project: P, title: "How agents want to work", author: "acct_a", agent, sections: 1, written: 1, rev: 1, created_at: at, updated_at: at },
  sections: [{ id: "s1", heading: "Before", intent: "", body: "What came first.", rev: 1 }],
  assets: [],
  writer: true,
  deleter: true,
  link: null,
});

async function open(page: Page, path: string, agent: unknown = null) {
  const json = (r: Route, body: unknown, status = 200) => r.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  await page.route(/\/api\//, (r) => json(r, { error: "not here" }, 404));
  await page.route(/\/api\/projects$/, (r) => json(r, { me: { account: "acct_a", login: "sam", name: "Sam" }, projects, hosted: false }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}/boards$`), (r) => json(r, { boards: [] }));
  await page.route(new RegExp(`/api/projects/${P}/docs/${ID}$`), (r) => json(r, viewOf(agent)));
  const body = await fixturePage("./doc-phone-page.tsx");
  await page.route(/\/(p|settings)\//, (r) => (r.request().resourceType() === "document" ? r.fulfill({ contentType: "text/html", body }) : r.fallback()));
  await page.goto(path);
}

const column = (page: Page) => page.locator("[data-work-frame] > [data-agent-column]");
const width = async (page: Page) => Math.round((await column(page).boundingBox())!.width);

test("a Doc's writer is in front of its column; a Doc nobody wrote has the chief of staff; 420 from 1440, 360 below", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page, `/p/${P}/docs/${ID}`, { machine: "m_dust", machine_name: "dust", session: "docs-agent" });
  await expect(page.locator(".doc-title")).toContainText("How agents want to work");
  await expect(column(page)).toHaveAttribute("data-agent-charge", "agent:m_dust:docs-agent");
  expect(await width(page)).toBe(420);
  // Never a strip (`\` folded it), and no edge to drag.
  await expect(page.locator("[data-panel-open], [data-panel-edge], [data-panel-collapse]")).toHaveCount(0);
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect.poll(() => width(page)).toBe(360);
  // Beside the thing, at the window's right.
  const [thing, col] = [(await page.locator("[data-work-frame] > [data-work]").boundingBox())!, (await column(page).boundingBox())!];
  expect(col.x).toBeGreaterThanOrEqual(thing.x + thing.width);

  await open(page, `/p/${P}/docs/${ID}`);
  await expect(page.locator(".doc-title")).toContainText("How agents want to work");
  await expect(column(page)).toHaveAttribute("data-agent-charge", "chief");
  expect(await width(page)).toBe(360);
});

test("Settings has the column too, with the chief of staff: nobody is in charge of a setting", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await open(page, `/settings/project/${P}`);
  await expect(page.locator(`[data-project-settings="${P}"]`)).toBeVisible();
  await expect(column(page)).toHaveAttribute("data-agent-charge", "chief");
  expect(await width(page)).toBe(420);
  await page.setViewportSize({ width: 1100, height: 900 });
  await expect.poll(() => width(page)).toBe(360);
});
