// A phone's Boards tab in WebKit, an iPhone's engine, initiatives first
// (Arugula #2117, B1). The checks are in boards-phone-steps.ts, shared with
// boards-phone.spec.ts.

import { test } from "@playwright/test";
import { foldOpen, initiatives, searching, SIZES } from "./boards-phone-steps";

// Playwright's WebKit stops loading the page once the service worker is
// registered (real Safari doesn't), so none here.
test.use({ serviceWorkers: "block", deviceScaleFactor: 3, isMobile: true, hasTouch: true });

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
