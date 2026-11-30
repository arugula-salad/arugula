// The Inbox on a phone, either way up, and at mid widths (Arugula #1618,
// the #1550 audit's I1–I3): one column, the list at the page's width and
// never squeezed by the agent panel, which keeps a height of its own under
// it; the empty line inside the list's section. On the app frame's fixture
// page (app-frame-page.tsx), whose `/api/inbox` is the spec's.
import { expect, test, type Page } from "@playwright/test";
import type { InboxItem } from "../src/shared/proto.gen";
import { fixturePage } from "./fixture-page";
import { inProject, reset } from "./helpers";

test.use({ permissions: ["local-network-access"] });

const P = "prj_aaaa0002";
const NOW = Date.now();
const ITEMS = [
  { id: "prp_1", kind: "approval", group: "decide", counts: true, title: "Start a worker on #12?", from: {}, subject: { type: "issue", id: "prp_1", url: `/p/${P}/boards`, project: P }, since: NOW - 60_000, answer: { via: "card", options: ["Start", "Not now"] } },
] as unknown as InboxItem[];

async function openInbox(page: Page, items: InboxItem[]) {
  await reset(page);
  await inProject(page, P, "Arugula");
  await page.addInitScript((items) => void ((window as unknown as { __inbox: unknown }).__inbox = items), items);
  const body = await fixturePage("./app-frame-page.tsx");
  await page.route(/\/p\/prj_/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto(`/p/${P}`);
  await page.locator("[data-phone-inbox], [data-rail] [data-open-inbox]").first().click();
  await expect(page).toHaveURL(/\/inbox$/);
  await expect(page.locator("[data-platform-inbox]")).toBeVisible();
}

const SIZES = [
  { name: "a phone at 390×844", viewport: { width: 390, height: 844 }, touch: true },
  { name: "a phone at 844×390", viewport: { width: 844, height: 390 }, touch: true },
  { name: "a window 900 wide", viewport: { width: 900, height: 800 }, touch: false },
];

for (const size of SIZES)
  test.describe(size.name, () => {
    test.use({ viewport: size.viewport, hasTouch: size.touch, isMobile: size.touch });

    test("the list has the page's width, the panel its own height under it", async ({ page }, info) => {
      await openInbox(page, ITEMS);
      const row = page.locator('[data-need-item="prp_1"]');
      await expect(row).toBeVisible();
      const list = (await page.locator("[data-platform-inbox]").boundingBox())!;
      const main = (await page.locator(".platform-main").boundingBox())!;
      expect(list.width).toBeGreaterThan(main.width - 60);
      // The title reads whole on one line or two, not a letter a line.
      expect((await row.locator(".k-row-title").first().boundingBox())!.width).toBeGreaterThan(150);
      const side = page.locator("[data-inbox-side]");
      if (await side.count()) {
        const panel = (await side.locator("[data-kit=panel]").boundingBox())!;
        expect(panel.y).toBeGreaterThanOrEqual(list.y + list.height - 1);
        expect(panel.height).toBeGreaterThanOrEqual(Math.min(320, size.viewport.height - 120));
      }
      await page.screenshot({ path: info.outputPath("inbox.png"), fullPage: true });
      const sideways = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(sideways).toBeLessThanOrEqual(0);
    });

    test("nothing for you: the line sits inside the list's section", async ({ page }) => {
      await openInbox(page, []);
      await expect(page.locator(".inbox-list [data-inbox-empty]")).toHaveText("Nothing wants you right now.");
    });
  });
