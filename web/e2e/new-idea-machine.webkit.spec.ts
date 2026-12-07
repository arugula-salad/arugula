// New idea on one of your machines in WebKit, an iPhone's engine (Arugula
// #1818). The checks are in home-phone-steps.ts, shared with
// new-idea-machine.spec.ts.

import { test } from "@playwright/test";
import { newIdeaOnMachine } from "./home-phone-steps";

// Playwright's WebKit stops loading the page once the service worker is
// registered (real Safari doesn't), so none here.
test.use({ serviceWorkers: "block", deviceScaleFactor: 3, isMobile: true, hasTouch: true, viewport: { width: 390, height: 844 } });

const dust = [{ machine: "m_suite", name: "dust" }];

test("cloud takes no session: Run it on one of your machines? lists dust; picking it starts the agent block and opens the idea's thread", async ({ page }, info) => {
  test.setTimeout(90_000);
  await newIdeaOnMachine(page, info, dust, "no-session");
});

test("cloud refuses with an error: it says why, and dust still takes it", async ({ page }, info) => {
  test.setTimeout(90_000);
  await newIdeaOnMachine(page, info, dust, "error");
});

test("no machine online: it says so", async ({ page }, info) => {
  test.setTimeout(90_000);
  await newIdeaOnMachine(page, info, [], "no-session");
});
