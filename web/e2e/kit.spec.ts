// The kit (design lift §4.1, Arugula #1478), on its living reference,
// /design: each of the fourteen parts renders, shows a focus ring, says its
// state in more than colour, and works by keyboard. `DESIGN_SHOTS=dir` saves
// the page dark and light, to look at.
import { expect, test, type Page } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const SHOTS = process.env.DESIGN_SHOTS;

async function open(page: Page) {
  const html = await fixturePage("./design-page.tsx");
  await page.route("**/design", (r) => r.fulfill({ contentType: "text/html", body: html }));
  await page.goto("http://design.test/design");
}

const section = (page: Page, id: string) => page.locator(`[data-design-section="${id}"]`);

test("every part renders in its section", async ({ page }) => {
  await open(page);
  const parts: [string, string][] = [
    ["surface", "surface"],
    ["row", "row"],
    ["need-row", "need-list"],
    ["well", "well"],
    ["state-mark", "state"],
    ["crumb", "crumb"],
    ["kbd", "kbd"],
    ["avatar", "avatar"],
    ["panel", "panel"],
    ["composer", "composer"],
    ["tabs", "tabs"],
    ["button", "button"],
    ["field", "field"],
  ];
  for (const [id, kit] of parts) {
    await expect(section(page, id).locator(`[data-kit="${kit}"]`).first(), id).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Sections" }).locator(`a[href="#${id}"]`)).toHaveCount(1);
  }
  // Every role colour is a swatch.
  await expect(section(page, "tokens").locator('[data-design-swatch="--canvas"]')).toBeVisible();
  await expect(section(page, "tokens").locator('[data-design-swatch="--needs"]')).toBeVisible();
});

test("a part focused by keyboard shows the ring", async ({ page }) => {
  await open(page);
  await page.keyboard.press("Tab");
  const focusables = [
    section(page, "row").getByRole("button").first(),
    section(page, "crumb").getByRole("button").first(),
    section(page, "tabs").getByRole("tab", { selected: true }),
    section(page, "button").getByRole("button", { name: "Allow" }),
    section(page, "field").getByRole("switch"),
    section(page, "field").getByRole("radio", { checked: true }),
  ];
  for (const el of focusables) {
    await el.focus();
    const ring = await el.evaluate((e) => {
      const s = getComputedStyle(e);
      return { style: s.outlineStyle, width: parseFloat(s.outlineWidth) };
    });
    expect(ring.style).toBe("solid");
    expect(ring.width).toBeGreaterThanOrEqual(2);
  }
});

test("a state is never colour alone", async ({ page }) => {
  await open(page);
  for (const word of ["working", "asks", "waits", "stuck", "failing", "done", "idle"]) {
    await expect(section(page, "state-mark").locator(`[data-state="${word}"]`)).toContainText(word);
  }
  const needs = section(page, "need-row");
  await expect(needs.locator('[data-need="ask"]').first()).toContainText("asks you");
  await expect(needs.locator('[data-need="todo"]')).toContainText("waits on you");
  // A teammate's ask says whose, and has no amber tick.
  await expect(needs.getByText("asks Jake")).toBeVisible();
  await expect(section(page, "row").locator("[aria-current=true]")).toHaveCount(1);
  await expect(section(page, "field").getByRole("switch")).toHaveAttribute("aria-checked", "true");
});

test("NeedRow answers in place, by keyboard, at a third of the screen", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  const needs = section(page, "need-row");
  const ask = needs.locator('[data-need="ask"]').first();
  const line = ask.getByRole("button").first();
  await expect(line).toHaveAttribute("aria-expanded", "true");
  await line.focus();
  await page.keyboard.press("Enter");
  await expect(line).toHaveAttribute("aria-expanded", "false");
  await page.keyboard.press("Enter");
  await ask.getByRole("button", { name: "Truncate middle" }).focus();
  await page.keyboard.press("Enter");
  await expect(ask).toContainText("by you");
  await expect(ask.getByRole("button", { name: "Truncate middle", exact: true })).toHaveCount(0);

  // The to-do: its how in a well, a note marked no secrets, Done.
  const todo = needs.locator('[data-need="todo"]');
  await todo.getByRole("button").first().click();
  await expect(todo.getByRole("group", { name: "how" })).toContainText("just migrate");
  await todo.getByLabel("Note").fill("ran it");
  await expect(todo).toContainText("no secrets");
  await todo.getByLabel("Note").press("Enter");
  await expect(todo).toContainText("Done by you now · ran it");

  // 360px, a phone: nothing runs off the side.
  await page.setViewportSize({ width: 360, height: 800 });
  const perm = needs.locator('[data-need="permission"]');
  await perm.getByRole("button").first().click();
  for (const row of await needs.locator('[data-kit="row"]').all()) {
    expect(await row.evaluate((e) => e.scrollWidth <= e.clientWidth + 1)).toBe(true);
  }
  const allow = await perm.getByRole("button", { name: "Allow", exact: true }).boundingBox();
  expect(allow!.x + allow!.width).toBeLessThanOrEqual(360);
});

test("an ask's long question gets the line's width and wraps before it's cut (Arugula #1738)", async ({ page }) => {
  await open(page);
  const ask = section(page, "need-row").locator('[data-need="ask"]').first();
  const question = "Three more tests sleep on the real clock. How should I fix them before the launch release?";
  expect(question).toHaveLength(90);
  await ask.locator(".k-row-title").evaluate((e, q) => (e.textContent = q), question);
  for (const width of [1440, 412]) {
    await page.setViewportSize({ width, height: 900 });
    const m = await ask.locator(".k-row-line").evaluate((line) => {
      const kind = line.querySelector(".k-row-kind")!;
      const title = line.querySelector(".k-row-title")!;
      const words = document.createRange();
      words.selectNodeContents(kind);
      return {
        gap: title.getBoundingClientRect().left - words.getBoundingClientRect().right,
        lines: Math.round(title.clientHeight / parseFloat(getComputedStyle(title).lineHeight)),
        share: title.clientWidth / line.clientWidth,
      };
    });
    // No more than the kit's gap between the kind's word and the question (a third
    // of the screen puts the kind under it); the question two lines (on a phone, at
    // least two: it isn't cut there, Arugula #1750), most of the line.
    expect(m.gap, `at ${width}`).toBeLessThanOrEqual(10);
    if (width > 700) expect(m.lines, `at ${width}`).toBe(2);
    else expect(m.lines, `at ${width}`).toBeGreaterThanOrEqual(2);
    expect(m.share, `at ${width}`).toBeGreaterThan(0.5);
  }
});

test("on a phone an ask's question shows in full; on a desktop it's cut after two lines while closed, and whole once open (Arugula #1750, #2226)", async ({ page }) => {
  await open(page);
  const ask = section(page, "need-row").locator('[data-need="ask"]').first();
  const title = ask.locator(".k-row-title");
  const fit = () =>
    title.evaluate((e) => {
      // The last word's box: inside the title's, not cut off below it.
      const words = document.createRange();
      words.selectNodeContents(e.lastChild!);
      words.setStart(e.lastChild!, e.textContent!.lastIndexOf(" ") + 1);
      const last = words.getClientRects()[words.getClientRects().length - 1];
      const box = e.getBoundingClientRect();
      return {
        cut: e.scrollHeight > e.clientHeight,
        lastShows: last.bottom <= box.bottom + 0.5 && last.right <= box.right + 0.5,
        lines: Math.round(e.clientHeight / parseFloat(getComputedStyle(e).lineHeight)),
      };
    });
  // phone.png's question (web/screenshots/demo_acp.py), at the phone the spec names.
  await page.setViewportSize({ width: 390, height: 844 });
  await title.evaluate((e) => (e.textContent = "Three more tests sleep on the real clock. How should I handle them?"));
  const phone = await fit();
  expect(phone.cut).toBe(false);
  expect(phone.lastShows).toBe(true);
  await expect(title).toContainText("How should I handle them?");
  // A desktop keeps #1738's clamp on a closed row: a question longer than two lines is cut there.
  await page.setViewportSize({ width: 1440, height: 900 });
  if ((await ask.getAttribute("data-open")) !== null) await ask.locator(".k-row-line").click();
  await expect(ask).not.toHaveAttribute("data-open");
  await title.evaluate((e) => (e.textContent = "Three more tests sleep on the real clock. ".repeat(8) + "How should I handle them?"));
  const desk = await fit();
  expect(desk.lines).toBe(2);
  expect(desk.cut).toBe(true);
  // Open, the whole question shows on its own line (Arugula #2226).
  await ask.locator(".k-row-line").click();
  await expect(ask).toHaveAttribute("data-open", "");
  await title.evaluate((e) => (e.textContent = "Three more tests sleep on the real clock. ".repeat(8) + "How should I handle them?"));
  const opened = await fit();
  expect(opened.cut).toBe(false);
  expect(opened.lines).toBeGreaterThan(2);
  // The same long question, on a phone, shows in full.
  await page.setViewportSize({ width: 390, height: 844 });
  const long = await fit();
  expect(long.cut).toBe(false);
  expect(long.lastShows).toBe(true);
  expect(long.lines).toBeGreaterThan(2);
});

test("on a phone an open ask's line is mark, kind and who, over its question at full width (Arugula #1752)", async ({ page }) => {
  await open(page);
  const ask = section(page, "need-row").locator('[data-need="ask"][data-open]').first();
  await page.setViewportSize({ width: 390, height: 844 });
  await ask.locator(".k-row-title").evaluate((e) => (e.textContent = "Three more tests sleep on the real clock. How should I handle them?"));
  const m = await ask.locator(".k-row-line").evaluate((line) => {
    const box = (s: string) => line.querySelector(s)!.getBoundingClientRect();
    const metas = [...line.querySelectorAll(".k-row-meta")].map((e) => e.getBoundingClientRect());
    const answer = line.parentElement!.querySelector(".k-row-body button")!.getBoundingClientRect();
    return { line: line.getBoundingClientRect(), pad: parseFloat(getComputedStyle(line).paddingLeft), mark: box(".k-state"), kind: box(".k-row-kind"), title: box(".k-row-title"), metas, answer };
  });
  // The kind right after the mark, at the kit's gap; the answers from the question's edge.
  expect(m.kind.left - m.mark.right).toBeLessThanOrEqual(10.5);
  expect(Math.abs(m.answer.left - m.title.left)).toBeLessThanOrEqual(0.5);
  // One line: the kind and who and when sit level with the mark, who and when at its end.
  for (const b of [m.kind, ...m.metas]) expect(Math.abs(b.top + b.height / 2 - (m.mark.top + m.mark.height / 2))).toBeLessThanOrEqual(2);
  expect(m.metas.at(-1)!.right).toBeGreaterThan(m.line.right - m.pad - 2);
  // The question under it, from the line's content edge.
  expect(m.title.top).toBeGreaterThanOrEqual(Math.max(m.kind.bottom, m.mark.bottom));
  expect(Math.abs(m.title.left - (m.line.left + m.pad))).toBeLessThanOrEqual(0.5);
});

test("tabs, choice, composer and sheet work by keyboard", async ({ page }) => {
  await open(page);
  const tabs = section(page, "tabs");
  await tabs.getByRole("tab", { selected: true }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(tabs.getByRole("tab", { name: "#1443 worker" })).toHaveAttribute("aria-selected", "true");
  await expect(tabs.getByRole("tab", { name: "#1443 worker" })).toBeFocused();
  await page.keyboard.press("Delete");
  await expect(tabs.getByRole("tab", { name: "#1443 worker" })).toHaveCount(0);

  const range = section(page, "field").getByRole("radiogroup", { name: "Range" });
  await range.getByRole("radio", { checked: true }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(range.getByRole("radio", { name: "Month" })).toHaveAttribute("aria-checked", "true");
  await expect(range.getByRole("radio", { name: "Month" })).toBeFocused();

  const composer = section(page, "composer").getByRole("textbox");
  await composer.fill("hello");
  await composer.press("Enter");
  await expect(composer).toHaveValue("");

  const opener = section(page, "sheet").getByRole("button", { name: "Open a sheet" });
  await opener.focus();
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Remove this board?" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Remove" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(opener).toBeFocused();

  // A side sheet (Lift 6a's Running drawer, #1483): at the right, the window's height; Esc closes it.
  const sideOpener = section(page, "sheet").getByRole("button", { name: "Open a side sheet" });
  await sideOpener.click();
  const drawer = page.getByRole("dialog", { name: "Running" });
  const box = (await drawer.locator("[data-kit=sheet]").boundingBox())!;
  const vp = page.viewportSize()!;
  expect(Math.round(box.x + box.width)).toBe(vp.width);
  expect(Math.round(box.height)).toBe(vp.height);
  await page.keyboard.press("Escape");
  await expect(drawer).toHaveCount(0);
});

test("Look repaints the page in either theme", async ({ page }) => {
  await open(page);
  await page.locator("body").click({ position: { x: 2, y: 2 } });
  await page.keyboard.press("s");
  const look = page.getByRole("dialog", { name: "Look" });
  await look.getByRole("radio", { name: "Light" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-scheme", "light");
  const canvas = () => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--canvas").trim());
  const before = await canvas();
  await look.getByRole("slider").first().fill("0.9");
  expect(await canvas()).not.toBe(before);
  await page.keyboard.press("Escape");

  if (SHOTS) {
    await page.setViewportSize({ width: 1440, height: 6000 });
    for (const scheme of ["Dark", "Light"]) {
      await page.getByRole("button", { name: "Look" }).click();
      await page.getByRole("dialog", { name: "Look" }).getByRole("button", { name: "Reset" }).click();
      await page.getByRole("dialog", { name: "Look" }).getByRole("radio", { name: scheme }).click();
      await page.keyboard.press("Escape");
      await page.screenshot({ path: `${SHOTS}/design-${scheme.toLowerCase()}.png`, fullPage: true });
    }
  }
});
