// A phone's Home and its places in WebKit, an iPhone's engine (Arugula
// #1813). The checks are in home-phone-steps.ts, shared with
// home-phone.spec.ts.

import { test } from "@playwright/test";
import { addPaneAndBack, collapsed, homeRows, needsCard, newSheet, places, SIZES } from "./home-phone-steps";

// Playwright's WebKit stops loading the page once the service worker is
// registered (real Safari doesn't), so none here.
test.use({ serviceWorkers: "block", deviceScaleFactor: 3, isMobile: true, hasTouch: true });

for (const size of SIZES)
  test.describe(size.name, () => {
    test.use({ viewport: { width: size.width, height: size.height } });

    test("Home lists what needs you, the chief of staff, Boards and what's placed, each one tap away; people are Chat's", async ({ page }, info) => {
      test.setTimeout(90_000);
      await homeRows(page, size, info);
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
