// Go to… and Getting started at a phone's sizes in WebKit (an iPhone's
// engine), under a finger (Arugula #1550). The checks are in
// phone-overlays-steps.ts, shared with phone-overlays.spec.ts.

import { test } from "@playwright/test";
import { gettingStarted, gotoRows } from "./phone-overlays-steps";

// Playwright's WebKit stops loading the page once the service worker is
// registered (real Safari doesn't), so none here.
test.use({ serviceWorkers: "block", viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, isMobile: true, hasTouch: true });

test("Go to…'s rows keep their titles readable, portrait and landscape, and a tap runs one", async ({ page }, info) => {
  await gotoRows(page, info);
});

test("Getting started fits the screen's width, its join command's Copy on it", async ({ page }, info) => {
  await gettingStarted(page, info);
});
