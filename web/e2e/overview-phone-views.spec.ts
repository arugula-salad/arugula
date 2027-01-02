// The Overview on a phone, either way up (Arugula #1714), as a machine's
// panes are (#815): one pane at a time, the whole screen under the bars,
// a swipe sideways to the next or previous: Home first (Arugula #1813),
// then the chief of staff, Needs you, Boards and the tabs the chief of
// staff placed (a stand-up, usage, weekly). The row under the top bar names the pane (a menu of them
// all) with the machine's dots. At a desktop's width it's as it was: its
// tabs over the panes, Needs you and the panel beside them. On the
// Overview's fixture (./overview-fixture.ts), its layout made up
// (./place-layout-fake.ts).
import { writeFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { overview, OV_FIRST, ovView, P, say } from "./overview-fixture";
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

    test("one pane at a time, the whole screen: Home first, a swipe to the chief of staff, Needs you, Boards and each placed tab", async ({ page }, info) => {
      test.setTimeout(90_000);
      const tabs = await open(page);
      const pager = page.locator("[data-ov-pager]");
      const shown = (id: string) => expect(pager).toHaveAttribute("data-ov-pager", id);
      const cdp = await page.context().newCDPSession(page);
      /** A finger drawn sideways across the middle of the shown pane, as on a machine's (phone.spec.ts). */
      const swipe = async (dx: number) => {
        const box = (await pager.boundingBox())!;
        const x = box.x + box.width / 2 - dx / 2;
        const y = box.y + Math.min(box.height / 2, 120);
        const touch = (type: string, i: number) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x: x + (dx * i) / 8, y }] });
        await touch("touchStart", 0);
        for (let i = 1; i <= 8; i++) await touch("touchMove", i);
        await touch("touchEnd", 8);
        await page.waitForTimeout(400);
      };
      const ORDER = ["ov:home", "ov:chief", "ov:needs", "home", ...tabs];

      // It opens on its first pane; Home is the first of them all.
      await shown(OV_FIRST);
      await ovView(page, "Home");
      await expect(page.locator("[data-ov-pager-pos] .pane-count")).toHaveText(`1/${ORDER.length}`);
      await expect(page.locator("[data-home]")).toBeVisible();
      // The first: nothing before it, so a swipe back rubber-bands.
      await swipe(250);
      await shown("ov:home");
      await swipe(-250);

      // The chief of staff, the whole screen under the bars; the row says where, and that Needs you has one.
      await shown("ov:chief");
      await expect(page.locator("[data-ov-pager-name]")).toContainText("Chief of staff");
      await expect(page.locator("[data-ov-pager-needs]")).toHaveText("· Needs you 1");
      await expect(page.locator("[data-ov-pager-pos] .pane-dots i")).toHaveCount(ORDER.length);
      await expect(page.locator("[data-ov-pager-pos] .pane-count")).toHaveText(`2/${ORDER.length}`);
      const panel = page.locator("[data-kit=panel]");
      await expect(panel).toBeVisible();
      const [p, vp] = [(await pager.boundingBox())!, page.viewportSize()!];
      expect(p.y + p.height).toBeLessThanOrEqual(vp.height + 1);
      expect(p.height).toBeGreaterThanOrEqual(Math.min(220, vp.height * 0.5));
      // On a phone on its side the panel keeps its own height (Arugula #1618), and the pane scrolls.
      expect((await panel.boundingBox())!.y).toBeLessThan(vp.height / 2);
      await page.screenshot({ path: info.outputPath("overview-phone-chief.png") });

      await swipe(-250);
      await shown("ov:needs");
      await expect(page.locator('[data-need-item="fy_standup"]')).toBeVisible();
      await expect(page.locator("[data-ov-pager-pos] .pane-count")).toHaveText(`3/${ORDER.length}`);
      await expect(page.locator("[data-ov-pager-needs]")).toHaveCount(0);
      await page.screenshot({ path: info.outputPath("overview-phone-needs.png") });

      await swipe(-250);
      await shown("home");
      await expect(page.locator("[data-ov-boards-pane]")).toBeVisible();
      await expect(page.locator("[data-ov-title]")).toBeVisible();
      await page.screenshot({ path: info.outputPath("overview-phone-boards.png") });

      for (const [i, title] of PLACED.entries()) {
        await swipe(-250);
        await shown(tabs[i]!);
        await expect(page.locator("[data-ov-pager-name]")).toContainText(title);
        await expect(page.locator(".k-pane-body", { hasText: `The pdc_${i}` })).toBeVisible();
      }
      await page.screenshot({ path: info.outputPath("overview-phone-weekly.png") });
      // The last: nothing after it.
      await swipe(-250);
      await shown(tabs.at(-1)!);
      // Back the way it came.
      await swipe(250);
      await shown(tabs.at(-2)!);

      // Its name opens a menu of them all: one tap more to any.
      await page.locator("[data-ov-pager-name]").click();
      await page.locator('[data-ov-pane-pick="ov:chief"]').click();
      await shown("ov:chief");
      await expect(panel).toBeVisible();
    });
  });

test.describe("a desktop at 1440×900", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("the canvas: no tabs, Needs you on it and the chief of staff alone beside it, no phone views (Arugula #2475)", async ({ page }, info) => {
    await open(page);
    await expect(page.locator("[data-ov-tabs], [data-place-tabs]")).toHaveCount(0);
    await expect(page.locator("[data-ov-views]")).toHaveCount(0);
    await expect(page.locator("[data-ov-main] [data-need-item=fy_standup]")).toBeVisible();
    await expect(page.locator("[data-ov-side] [data-needs-list]")).toHaveCount(0);
    await expect(page.locator("[data-ov-side] [data-kit=panel]")).toBeVisible();
    await expect(page.locator('[data-ov-default="boards"]')).toBeVisible();
    expect(Math.round((await page.locator("[data-ov-side]").boundingBox())!.width)).toBe(420);
    // What the shoot captures: compared before and after this change, the page's DOM and a still of it.
    await expect(page.locator("[data-arrive]")).toHaveCount(0);
    writeFileSync(info.outputPath("overview-desktop.html"), await page.locator("[data-overview]").evaluate((e) => e.outerHTML));
    await page.screenshot({ path: info.outputPath("overview-desktop.png"), animations: "disabled" });
  });
});
