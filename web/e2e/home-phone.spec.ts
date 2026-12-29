// A phone's Home and its places in Chrome (Arugula #1813): the checks are
// home-phone-steps.ts's, shared with home-phone.webkit.spec.ts. At a
// desktop's width nothing of it shows.

import { expect, test } from "@playwright/test";
import { addPaneAndBack, collapsed, homeRows, needsCard, newSheet, personalChief, places, SIZES } from "./home-phone-steps";
import { overview } from "./overview-fixture";

test.use({ permissions: ["local-network-access"], isMobile: true, hasTouch: true });

for (const size of SIZES)
  test.describe(size.name, () => {
    test.use({ viewport: { width: size.width, height: size.height } });

    test("Home lists what needs you, the chief of staff, Boards and what's placed, each one tap away; people are Chat's", async ({ page }, info) => {
      test.setTimeout(90_000);
      await homeRows(page, size, info);
    });

    test("a personal project's Home has the chief of staff too, chat off, one tap to its pane", async ({ page }, info) => {
      test.setTimeout(90_000);
      await personalChief(page, size, info);
    });

    test("Home shows New ideas and Boards cut short, each with its count, and Needs you as its card; Show all and a chip open the whole list", async ({ page }, info) => {
      test.setTimeout(90_000);
      await collapsed(page, size, info);
    });

    test("Needs you's card: how many need you, a chip a kind, and Next answered in place", async ({ page }, info) => {
      test.setTimeout(90_000);
      await needsCard(page, size, info);
    });

    test("the places are Home, Boards, Chat and More; More's sheet has Docs, Machines, Running, Look and Settings, and Back closes it", async ({ page }, info) => {
      test.setTimeout(90_000);
      await places(page, size, info);
    });

    test("＋ New: Tell a board opens its channel to write in; New idea files it and opens its agent's thread; Back closes the sheet", async ({ page }, info) => {
      test.setTimeout(90_000);
      await newSheet(page, size, info);
    });

    test("Add a pane… offers #agents; a pane's ‹ leaves it", async ({ page }, info) => {
      test.setTimeout(90_000);
      await addPaneAndBack(page, size, info);
    });
  });

test.describe("a desktop at 1440×900", () => {
  test.use({ viewport: { width: 1440, height: 900 }, isMobile: false, hasTouch: false });

  test("no Home, no phone places: the rail as it was", async ({ page }) => {
    await overview(page);
    await expect(page.locator("[data-home], [data-phone-tabs], [data-phone-rail]")).toHaveCount(0);
    await expect(page.locator("[data-rail] [data-open-docs]")).toBeVisible();
    await expect(page.locator("[data-rail] [data-open-more]")).toHaveCount(0);
  });
});
