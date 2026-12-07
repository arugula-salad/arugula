// New idea on one of your machines in Chrome (Arugula #1818): the checks
// are home-phone-steps.ts's `newIdeaOnMachine`, shared with
// new-idea-machine.webkit.spec.ts.

import { test } from "@playwright/test";
import { newIdeaOnMachine } from "./home-phone-steps";

test.use({ permissions: ["local-network-access"], isMobile: true, hasTouch: true, viewport: { width: 390, height: 844 } });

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
