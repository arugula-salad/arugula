// The Overview on a phone, either way up (Arugula #1714): its views in the
// row under the top bar, as a board's Lanes | Steps are: the Overview
// (Boards first), Needs you, the chief of staff, then the tabs the chief of
// staff placed (a stand-up, usage, weekly), each one tap away. At a
// desktop's width it's as it was: its tabs over the panes, Needs you and the
// panel beside them, and no views of the phone's. On the Overview's fixture
// (./overview-fixture.ts), its layout made up (./place-layout-fake.ts).
import { writeFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { overview, P, say } from "./overview-fixture";
import { fakeLayouts } from "./place-layout-fake";

test.use({ permissions: ["local-network-access"] });

const PLACE = `overview:${P}`;
const PLACED = ["Stand-up", "Usage", "Weekly"];

/** The Overview with three tabs placed by the chief of staff, the first waiting on you. */
async function open(page: Page) {
  await page.route(`**/api/projects/${P}/docs/*`, (r) => {
    const id = new URL(r.request().url()).pathname.split("/").pop()!;
    const d = { id, project: P, title: id, author: "acct_a", agent: null, sections: 1, written: 1, rev: 1, created_at: 1, updated_at: 1 };
    return r.fulfill({ json: { doc: d, sections: [{ id: "s1", heading: `The ${id}`, intent: "", body: "What the chief of staff put here.", rev: 1 }], assets: [], writer: true, deleter: true, link: null } });
  });
  const l = await fakeLayouts(page, PLACE);
  await overview(page);
  const tabs: string[] = [];
  for (const [i, title] of PLACED.entries()) tabs.push((await l.lead({ kind: "doc", ref: `pdc_${i}`, title }, "for_you")).tab);
  await say(page, [{ id: "fy_standup", kind: "for_you", group: "decide", counts: true, title: "Read the stand-up", lines: [], from: { agent: "claude@dust", machine: "mch_dust" }, subject: { type: "tab", id: tabs[0], url: `/p/${P}`, project: P, place: PLACE, tab: tabs[0] }, since: Date.now() }]);
  return tabs;
}

const inView = async (page: Page, sel: string) => {
  const box = (await page.locator(sel).first().boundingBox())!;
  const vp = page.viewportSize()!;
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.y).toBeLessThan(vp.height);
};

const PHONES = [
  { name: "a phone at 390×844", viewport: { width: 390, height: 844 } },
  { name: "a phone at 844×390", viewport: { width: 844, height: 390 } },
];

for (const size of PHONES)
  test.describe(size.name, () => {
    test.use({ viewport: size.viewport, hasTouch: true, isMobile: true });

    test("the Overview's views: Boards first, then Needs you, the chief of staff and the placed tabs, each a tap away", async ({ page }, info) => {
      test.setTimeout(90_000);
      const tabs = await open(page);
      const views = page.locator("[data-ov-views]");
      await expect(views.getByRole("tab")).toHaveCount(3 + PLACED.length);
      await page.screenshot({ path: info.outputPath("overview-phone.png") });
      await expect(views.getByRole("tab").nth(0)).toHaveText("Overview");
      await expect(views.getByRole("tab").nth(0)).toHaveAttribute("aria-selected", "true");
      await expect(views.getByRole("tab").nth(1)).toHaveText("Needs you1");
      await expect(views.getByRole("tab").nth(2)).toHaveText("Chief of staff");
      // The Overview is its title line over Boards: nothing above them.
      await expect(page.locator("[data-ov-boards-pane]")).toBeVisible();
      await inView(page, "[data-ov-title]");
      await expect(page.locator("[data-needs-list]")).toHaveCount(0);
      await expect(page.locator("[data-kit=panel]")).toHaveCount(0);

      await views.getByRole("tab", { name: /Needs you/ }).click();
      await expect(page.locator('[data-need-item="fy_standup"]')).toBeVisible();
      await inView(page, "[data-needs-list]");
      await expect(page.locator("[data-ov-boards-pane]")).toHaveCount(0);
      await page.screenshot({ path: info.outputPath("overview-phone-needs.png") });

      await views.getByRole("tab", { name: "Chief of staff" }).click();
      await expect(page.locator("[data-kit=panel]")).toBeVisible();
      await inView(page, "[data-kit=panel]");
      await page.screenshot({ path: info.outputPath("overview-phone-chief.png") });

      for (const [i, title] of PLACED.entries()) {
        const t = views.locator(`[data-tab="${tabs[i]}"]`);
        await t.click();
        await expect(t).toHaveAttribute("aria-selected", "true");
        await expect(page.locator(".k-pane-title", { hasText: title })).toBeVisible();
        await expect(page.locator(".k-pane-body", { hasText: `The pdc_${i}` })).toBeVisible();
        await inView(page, "[data-kit=tree-panes]");
      }
      await page.screenshot({ path: info.outputPath("overview-phone-weekly.png") });

      await views.getByRole("tab", { name: "Overview" }).click();
      await expect(page.locator("[data-ov-boards-pane]")).toBeVisible();
    });
  });

test.describe("a desktop at 1440×900", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("unchanged: the tabs over the panes, Needs you and the panel beside them, no phone views", async ({ page }, info) => {
    await open(page);
    await expect(page.locator("[data-ov-tabs] [role=tab]")).toHaveCount(1 + PLACED.length);
    await expect(page.locator("[data-ov-tabs] [role=tab]").first()).toHaveText("Overview1");
    await expect(page.locator("[data-ov-views]")).toHaveCount(0);
    await expect(page.locator("[data-ov-side] [data-need-item=fy_standup]")).toBeVisible();
    await expect(page.locator("[data-ov-side] [data-kit=panel]")).toBeVisible();
    await expect(page.locator('[data-ov-default="boards"]')).toBeVisible();
    expect(Math.round((await page.locator("[data-ov-side]").boundingBox())!.width)).toBe(420);
    // What the shoot captures: compared before and after this change, the page's DOM and a still of it.
    await expect(page.locator("[data-arrive]")).toHaveCount(0);
    writeFileSync(info.outputPath("overview-desktop.html"), await page.locator("[data-overview]").evaluate((e) => e.outerHTML));
    await page.screenshot({ path: info.outputPath("overview-desktop.png"), animations: "disabled" });
  });
});
