// M110 (#1025): the tab's presets (Tamed and Grid, Lift 6a) and a pane's Focus.
// Each rebuilds the tab's split tree in the daemon (`arrange`, `focus`,
// M109): the same panes, the same processes and their scrollback, only
// placed anew; focus gives back exactly the layout it hid.

import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import type { Node, PaneId } from "../src/shared/proto";
import { active, closeContexts, paneEl, panes, ready, reset, run, tab, text } from "./helpers";

test.afterAll(closeContexts);
test.use({ viewport: { width: 1440, height: 900 } });

async function newWorkspace(page: Page) {
  await reset(page);
  await expect(page.locator("[data-rail]")).toBeVisible();
}

/** Every pane of the shown tab, in reading order (also the ones a focused
 * tab hides). */
const allPanes = (page: Page) =>
  page.evaluate(() => {
    const out: number[] = [];
    const walk = (n: Node) => (n.type === "pane" ? out.push(n.pane) : n.children.forEach((c) => walk(c.node)));
    walk(window.__arugula.client.tabView()!.root);
    return out;
  });

/** A tab of `n` shells, each having printed a marker of its own. */
async function shells(page: Page, n: number): Promise<Map<PaneId, string>> {
  const marks = new Map<PaneId, string>();
  const first = await active(page);
  await run(page, first, "echo mark-$((100+1))", "mark-101");
  marks.set(first, "mark-101");
  for (let i = 2; i <= n; i++) {
    const before = await panes(page);
    const from = before[before.length - 1];
    await page.evaluate(([pane, edge]) => window.__arugula.client.intent({ op: "split", pane, edge }), [from, i % 2 ? "bottom" : "right"] as const);
    await expect.poll(() => panes(page)).toHaveLength(i);
    const made = (await panes(page)).find((p) => !before.includes(p))!;
    await ready(page, made);
    await run(page, made, `echo mark-$((100+${i}))`, `mark-${100 + i}`);
    marks.set(made, `mark-${100 + i}`);
  }
  return marks;
}

async function kept(page: Page, marks: Map<PaneId, string>) {
  expect((await allPanes(page)).slice().sort()).toEqual([...marks.keys()].sort());
  for (const [id, mark] of marks) expect(await text(page, id)).toContain(mark);
}

/** The shape of a tree: a pane's id, or a split's direction and children. */
type Shape = number | { dir: string; of: Shape[] };
const shape = (page: Page) =>
  page.evaluate(() => {
    const walk = (n: Node): unknown => (n.type === "pane" ? n.pane : { dir: n.dir, of: n.children.map((c) => walk(c.node)) });
    return walk(window.__arugula.client.tabView()!.root) as Shape;
  });

test("Grid, Tamed and Focus keep the panes and what they printed", async ({ page }) => {
  await newWorkspace(page);
  const marks = await shells(page, 6);
  const ids = await allPanes(page);
  const toolbar = page.locator("[data-pane-toolbar]");
  // Tamed and Grid, no Columns, count or Focus in the head line (Lift 6a, #1483).
  await expect(toolbar.locator("[data-preset]")).toHaveCount(2);
  await expect(toolbar.locator("[data-pane-count], [data-pane-focus]")).toHaveCount(0);

  // Grid: ⌈√6⌉ = 3 columns, filled row by row.
  await toolbar.locator('[data-preset="grid"]').click();
  await expect.poll(() => shape(page)).toEqual({ dir: "column", of: [{ dir: "row", of: ids.slice(0, 3) }, { dir: "row", of: ids.slice(3) }] });
  await kept(page, marks);

  // Main + stack: the active pane large, the rest stacked in reading order.
  const main = ids[3];
  await page.evaluate((p) => window.__arugula.client.setActive(p), main);
  await toolbar.locator('[data-preset="main_stack"]').click();
  await expect.poll(() => shape(page)).toEqual({ dir: "row", of: [main, { dir: "column", of: ids.filter((p) => p !== main) }] });
  await kept(page, marks);
  // The terminals agree with what's drawn (the arrangement resized them).
  await run(page, main, "echo after-$((6*7))", "after-42");

  // A pane's Focus fills the tab with it, for everyone; a second
  // click gives back the very same tree.
  const before = await shape(page);
  await page.locator(`[data-pane-expand="${main}"]`).click();
  await expect.poll(async () => (await tab(page)).focus).toBe(main);
  await expect.poll(() => panes(page)).toEqual([main]);
  await expect(page.locator(`[data-pane-expand="${main}"]`)).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("[data-pane-header]")).toHaveCount(1);
  await kept(page, marks);
  await page.locator(`[data-pane-expand="${main}"]`).click();
  await expect.poll(async () => (await tab(page)).focus).toBeNull();
  expect(await shape(page)).toEqual(before);
  await expect.poll(() => panes(page)).toHaveLength(6);
  await kept(page, marks);

  // Another pane's, and Ctrl+Shift+Z, the same.
  const other = ids[1];
  await page.locator(`[data-pane-expand="${other}"]`).click();
  await expect.poll(async () => (await tab(page)).focus).toBe(other);
  await paneEl(page, other).click({ position: { x: 40, y: 40 } });
  await page.keyboard.press("Control+Shift+KeyZ");
  await expect.poll(async () => (await tab(page)).focus).toBeNull();
  expect(await shape(page)).toEqual(before);
  await kept(page, marks);
});

test("+ Pane says where before it opens a shell, then gives it the keys", async ({ page }) => {
  await newWorkspace(page);
  const first = await active(page);
  await run(page, first, "cd /tmp && echo here-$((3+4))", "here-7");
  await page.keyboard.press("Control+Shift+E");
  const drawer = page.locator("[data-add-pane-drawer]");
  await expect(drawer).toBeVisible();
  await drawer.locator('[data-place="down"]').click();
  await expect(drawer.locator("[data-add-pane-destination]")).toContainText("Shell on");
  await expect(drawer.locator("[data-add-pane-destination]")).toContainText("in /tmp, below pane 1");
  await drawer.locator("[data-add-pane-create]").click();
  await expect(drawer).toBeHidden();
  await expect.poll(() => panes(page)).toHaveLength(2);
  const made = (await panes(page)).find((p) => p !== first)!;
  await expect.poll(() => active(page)).toBe(made);
  const t = await tab(page);
  const rects = Object.fromEntries(t.layout.panes);
  expect(rects[made].y).toBeGreaterThan(rects[first].y);
  await ready(page, made);
  // The keys are the new pane's: typing goes there without a click.
  await page.keyboard.type("pwd\n", { delay: 2 });
  await expect.poll(() => text(page, made)).toMatch(/\n\/tmp\s*\n/);
});

test("+ Pane says the active pane's directory as it changes, until one is chosen", async ({ page }) => {
  await newWorkspace(page);
  const first = await active(page);
  const cd = async (dir: string) => {
    await page.evaluate(([p, line]) => window.__arugula.client.input(p, new TextEncoder().encode(line)), [first, `cd ${dir}\n`] as const);
    await expect.poll(() => page.evaluate((p) => window.__arugula.client.cwd(p), first)).toBe(dir);
  };
  await cd("/usr");
  await page.locator("[data-add-pane]").click();
  const drawer = page.locator("[data-add-pane-drawer]");
  const destination = drawer.locator("[data-add-pane-destination]");
  await expect(destination).toContainText("in /usr,");

  // The pane moves on with the drawer open: the drawer says so.
  await cd("/tmp");
  await expect(destination).toContainText("in /tmp,");

  // Once a directory is chosen, it's that one, wherever the pane goes.
  await drawer.locator(".add-pane-choose").click();
  await page.locator("[data-picker-choose]").click();
  await expect(page.locator("[data-picker-choose]")).toHaveCount(0);
  await cd("/usr");
  await expect(destination).toContainText("in /tmp,");
});

test("Add Pane previews the selected split and keeps its actions reachable in a short window", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 600 });
  await newWorkspace(page);
  await shells(page, 3);
  const trigger = page.locator("[data-add-pane]");
  await trigger.click();
  const drawer = page.locator("[data-add-pane-drawer]");
  await expect(drawer).toBeVisible();
  // Toggling also closes the drawer and restores its opener.
  await page.keyboard.press("Control+Shift+E");
  await expect(drawer).toBeHidden();
  await expect(trigger).toBeFocused();
  await trigger.click();
  const preview = drawer.locator(".add-pane-preview");
  await expect(preview.locator(".add-pane-preview-cell")).toHaveCount(4);
  const active = preview.locator(".active");
  const made = preview.locator(".new");
  await preview.scrollIntoViewIfNeeded();
  let a = (await active.boundingBox())!;
  let b = (await made.boundingBox())!;
  expect(b.x).toBeGreaterThan(a.x);
  expect(b.y).toBe(a.y);
  await drawer.locator('[data-place="down"]').click();
  a = (await active.boundingBox())!;
  b = (await made.boundingBox())!;
  expect(b.y).toBeGreaterThan(a.y);
  expect(b.x).toBe(a.x);
  const bounds = (await drawer.boundingBox())!;
  const action = (await drawer.locator("[data-add-pane-create]").boundingBox())!;
  // A side sheet (#690): the window's full height, over the header too.
  expect(bounds.y).toBeGreaterThanOrEqual(0);
  expect(bounds.y + bounds.height).toBeLessThanOrEqual(600);
  expect(action.y + action.height).toBeLessThanOrEqual(bounds.y + bounds.height);
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(trigger).toBeFocused();
});

test("+ Pane is Open anything (#1602): its box filters the kinds, and an address typed there opens at once", async ({ page }) => {
  await newWorkspace(page);
  const first = await active(page);
  await page.locator("[data-add-pane]").click();
  const drawer = page.locator("[data-add-pane-drawer]");
  const box = drawer.locator("[data-open-anything-box]");
  await expect(box).toBeFocused();
  // Empty: every kind, Shell picked.
  await expect(drawer.locator('[data-kind="shell"] .k-row-line')).toHaveAttribute("aria-current", "true");
  const axe = await new AxeBuilder({ page }).include("[data-add-pane-drawer]").withRules(["aria-prohibited-attr", "aria-allowed-attr", "label", "nested-interactive"]).analyze();
  expect(axe.violations).toEqual([]);
  await page.screenshot({ path: test.info().outputPath("machines-open-anything.png") });
  await box.fill("edit");
  await expect(drawer.locator("[data-kind]")).toHaveCount(1);
  await box.press("Enter");
  await box.fill("");
  await expect(drawer.locator('[data-kind="editor"] .k-row-line')).toHaveAttribute("aria-current", "true");
  await box.fill("example.com");
  await expect(drawer.locator('[data-open-anything-kind="web"] .k-row-line').first()).toHaveText(/Open example\.com/);
  await box.press("Enter");
  await expect(drawer).toBeHidden();
  await expect.poll(() => panes(page)).toHaveLength(2);
  const made = (await panes(page)).find((p) => p !== first)!;
  expect(await page.evaluate((p) => window.__arugula.client.info(p)?.type, made)).toBe("browser");
});

test("+ Pane opens a web page, and hands a pull request, an issue or a conversation to its opener", async ({ page }) => {
  await newWorkspace(page);
  const first = await active(page);
  const drawer = page.locator("[data-add-pane-drawer]");
  const openDrawer = async () => {
    await page.locator("[data-add-pane]").click();
    await expect(drawer).toBeVisible();
  };
  await openDrawer();
  for (const kind of ["pr", "issue", "web", "conversation"]) await expect(drawer.locator(`[data-kind="${kind}"]`)).toBeEnabled();

  // A web page: its address in the drawer, then a browser block below.
  await drawer.locator('[data-kind="web"]').click();
  await expect(drawer.locator("[data-add-pane-create]")).toBeDisabled();
  await drawer.locator("[data-add-pane-url]").fill("example.com");
  await drawer.locator('[data-place="down"]').click();
  await expect(drawer.locator("[data-add-pane-destination]")).toHaveText(/^Web page on .*, below pane 1/);
  await drawer.locator("[data-add-pane-create]").click();
  await expect(drawer).toBeHidden();
  await expect.poll(() => panes(page)).toHaveLength(2);
  const made = (await panes(page)).find((p) => p !== first)!;
  expect(await page.evaluate((p) => window.__arugula.client.info(p)?.type, made)).toBe("browser");
  // A block opens beside the active pane, and only then is moved below it:
  // two panes, with the new one still at the top, comes first.
  await expect
    .poll(async () => {
      const rects = Object.fromEntries((await tab(page)).layout.panes);
      return rects[made].y - rects[first].y;
    })
    .toBeGreaterThan(0);

  // The rest ask which, as Open beside's items do: Next… opens that.
  for (const [kind, dialog] of [
    ["pr", "Open a pull request"],
    ["issue", "Open an issue"],
    ["conversation", "Your work"],
  ] as const) {
    await paneEl(page, first).click({ position: { x: 40, y: 40 } });
    await openDrawer();
    await drawer.locator(`[data-kind="${kind}"]`).click();
    await expect(drawer.locator("[data-add-pane-create]")).toHaveText("Next…");
    await drawer.locator("[data-add-pane-create]").click();
    await expect(drawer).toBeHidden();
    await expect(page.getByRole("dialog", { name: dialog }).first()).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog", { name: dialog })).toHaveCount(0);
  }
  expect(await panes(page)).toHaveLength(2);
});
