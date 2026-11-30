// Arugula #1629: a project's issue as a block says its title, state,
// labels and assignees once each: the item block's head has the title and
// state, the compact view the labels and assignees (editable, for a
// writer). On a fixture page with no daemon (native-issue-page.tsx).
import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

test("a native issue block shows its state, labels and assignees once", async ({ page }, info) => {
  const body = await fixturePage("./native-issue-page.tsx");
  await page.route("**/native-issue.html*", (r) => r.fulfill({ contentType: "text/html", body }));
  await page.setViewportSize({ width: 1280, height: 1200 });
  await page.goto("/native-issue.html");
  for (const who of ["owner", "writer"]) {
    const el = page.locator(`[data-fixture=${who}]`);
    await expect(el.locator("[data-issue-body]")).toContainText("inventoried first");
    // The head's mark and word, title and #N; nothing in the view again.
    await expect(el.locator("[data-item-pill]")).toHaveText("Open");
    await expect(el.locator("[data-issue-state]")).toHaveCount(0);
    await expect(el.locator("[data-issue-title]")).toHaveCount(0);
    await expect(el.getByText("Forge blocks need a design lift")).toHaveCount(1);
    await expect(el.locator("[data-item-fact]")).toHaveCount(0);
    await expect(el.locator("[data-issue-label]")).toHaveCount(2);
    await expect(el.locator("[data-issue-assignees]")).toHaveCount(1);
    await expect(el.locator("[data-issue-props] dt")).toHaveText(["Labels", "Assignees"]);
  }
  // A writer edits them there; the owner's read through the daemon doesn't.
  await expect(page.locator("[data-fixture=writer] [data-issue-labels-edit]")).toBeVisible();
  await expect(page.locator("[data-fixture=owner] [data-issue-labels-edit]")).toHaveCount(0);
  await expect(page.locator("[data-fixture=writer] [data-issue-close]")).toBeVisible();

  const axe = async () => (await new AxeBuilder({ page }).include("main").withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"]).analyze()).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`);
  expect(await axe()).toEqual([]);
  await page.screenshot({ path: info.outputPath("native-issue-dark.png"), fullPage: true });
  await page.evaluate(() => localStorage.setItem("arugula-appearance", JSON.stringify({ theme: "light", preset: "arugula", light: null, warmth: 0, depth: 0 })));
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-scheme", "light");
  await expect(page.locator("[data-fixture=writer] [data-issue-body]")).toBeVisible();
  expect(await axe()).toEqual([]);
  await page.screenshot({ path: info.outputPath("native-issue-light.png"), fullPage: true });
});
