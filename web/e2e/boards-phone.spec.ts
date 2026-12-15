// A phone's Boards tab in Chrome, initiatives first (Arugula #2117, B1):
// the checks are boards-phone-steps.ts's, shared with
// boards-phone.webkit.spec.ts. At a computer's width it's as it was.

import { test } from "@playwright/test";
import { computer, foldOpen, initiatives, searching, SIZES } from "./boards-phone-steps";

test.use({ permissions: ["local-network-access"], isMobile: true, hasTouch: true });

for (const size of SIZES)
  test.describe(size.name, () => {
    test.use({ viewport: { width: size.width, height: size.height } });

    test("Boards opens on initiatives, what needs you first; other boards and Done are a folded line each", async ({ page }, info) => {
      await initiatives(page, size, info);
    });

    test("an initiative's ▸ folds its urgent rows open under it; a row opens its issue, the board its page", async ({ page }, info) => {
      await foldOpen(page, size, info);
    });

    test("a search lists every board that matches, as before", async ({ page }) => {
      await searching(page, size);
    });
  });

test.describe("a computer at 1440×900", () => {
  test.use({ viewport: { width: 1440, height: 900 }, isMobile: false, hasTouch: false });

  test("no initiatives: Boards' groups and sort as they were", async ({ page }) => {
    await computer(page);
  });
});
