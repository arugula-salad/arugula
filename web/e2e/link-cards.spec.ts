// Chat's object cards (Arugula #1629), on their fixture page: a PR wears
// GitHub's mark with its checks and its id, an issue its mark, a run and a
// deploy their state's mark and word; only what waits on someone has an edge.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const NOW = Date.now();
const previews = {
  "1": [
    { kind: "object", url: "https://github.com/arugula-salad/arugula/pull/3071", what: "pull request", title: "Rows show checks", state: "open", tone: "open", who: "alec", at: NOW - 600_000, id: "arugula#3071", checks: "failed" },
    { kind: "object", url: "https://app.arugula.io/issues/iss_1", what: "issue", title: "Forge blocks need a design lift", state: "closed", tone: "done", who: "alec", at: NOW - 3_600_000, id: "#1629" },
    { kind: "object", url: "https://app.arugula.io/runs/run_1", what: "run", title: "e2e (10) on fix/rows", state: "failed", tone: "bad", who: null, at: NOW - 120_000 },
    { kind: "object", url: "https://app.arugula.io/deploys/dep_1", what: "deploy", title: "Deploy c41e0a2b to production", state: "waiting for approval", tone: "wait", who: "alec", at: NOW - 60_000 },
  ],
};

for (const theme of ["dark", "light"]) {
  test(`${theme}: object cards say their state with a mark and a word, their id in mono, and only a wait has an edge`, async ({ page }, info) => {
    const body = await fixturePage("./link-cards-page.tsx");
    await page.route("**/link-cards.html*", (r) => r.fulfill({ contentType: "text/html", body }));
    await page.route("**/api/chat/rooms/room_cards/previews*", (r) => r.fulfill({ json: { previews, web: true } }));
    await page.goto(`/link-cards.html?theme=${theme}`);
    const card = (what: string) => page.locator(`[data-link-card-object][data-what="${what}"]`);
    await expect(card("pull request").locator('[data-pr="open"][data-checks="failed"]')).toContainText("open");
    await expect(card("pull request").locator(".m-id")).toHaveText("arugula#3071");
    await expect(card("issue").locator(".link-card-issue")).toHaveAttribute("data-closed", "");
    await expect(card("run").locator('[data-state="failing"]')).toContainText("run failed");
    await expect(card("deploy").locator('[data-state="waits"]')).toContainText("deploy waiting for approval");
    const shadow = (what: string) => card(what).evaluate((e) => getComputedStyle(e).boxShadow);
    expect(await shadow("deploy")).not.toBe("none");
    expect(await shadow("run")).toBe("none");
    expect(await card("run").evaluate((e) => getComputedStyle(e).borderLeftWidth)).toBe("1px");
    await page.locator("[data-cards]").screenshot({ path: info.outputPath(`link-cards-${theme}.png`) });
  });
}
