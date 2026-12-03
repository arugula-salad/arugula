// Arugula #1721: a pane filled at a computer's width, then opened on a
// phone upright and on its side, re-wraps at each width with what the
// shell printed in order, and no prompt line in the middle of it. Each
// phone attaches afresh, so it starts from the daemon's snapshot at the
// width before, then makes the pane its own width.

import { devices, expect, test, type Browser, type Page } from "@playwright/test";
import type { PaneId } from "../src/shared/proto";
import { active, open, ready, reset, type } from "./helpers";

const ROWS = 40;
// Longer than a phone's line, so each wraps there.
const PRINT = `for i in $(seq -w 1 ${ROWS}); do echo "row-$i $(printf 'x%.0s' $(seq 1 60))"; done`;
const EXPECTED = Array.from({ length: ROWS }, (_, i) => `row-${String(i + 1).padStart(2, "0")} ${"x".repeat(60)}`);
const UPRIGHT = { width: 412, height: 915 };
const SIDEWAYS = { width: 915, height: 412 };

/** The pane's lines as the shell printed them: wrapped rows joined. */
const logical = (page: Page, pane: PaneId) =>
  page.evaluate((p) => {
    const term = (window.__arugula.client.panes.get(p)!.view as unknown as { term: import("@xterm/xterm").Terminal }).term;
    const b = term.buffer.active;
    const out: string[] = [];
    let widest = 0;
    for (let i = 0; i < b.length; i++) {
      const l = b.getLine(i)!;
      const s = l.translateToString(true);
      widest = Math.max(widest, s.length);
      if (l.isWrapped && out.length) out[out.length - 1] += s;
      else out.push(s);
    }
    return { lines: out, widest, cols: term.cols };
  }, pane);

/** Three runs' rows, whole and in order, nothing between them, and the
 * prompt only where the shell drew one. */
async function inOrder(page: Page, pane: PaneId) {
  const { lines, widest, cols } = await logical(page, pane);
  expect(widest).toBeLessThanOrEqual(cols);
  const starts = lines.flatMap((l, i) => (l === EXPECTED[0] ? [i] : []));
  expect(starts).toHaveLength(3);
  for (const s of starts) expect(lines.slice(s, s + ROWS)).toEqual(EXPECTED);
  const prompts = lines.flatMap((l, i) => (l.includes("$ ") || l.trimEnd().endsWith("$") ? [i] : []));
  expect(prompts.filter((i) => starts.some((s) => i >= s && i < s + ROWS))).toEqual([]);
  return cols;
}

/** The pane on a phone held this way, once it has the phone's width. */
async function onPhone(browser: Browser, pane: PaneId, viewport: { width: number; height: number }, before: number) {
  const { userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
  const { baseURL, extraHTTPHeaders } = test.info().project.use;
  const ctx = await browser.newContext({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, baseURL, extraHTTPHeaders });
  const page = await ctx.newPage();
  await open(page);
  await expect.poll(() => active(page)).toBe(pane);
  await ready(page, pane);
  await expect.poll(async () => (await logical(page, pane)).cols).not.toBe(before);
  // The shell's redraw for the new width has come.
  await page.waitForTimeout(1000);
  const cols = await inOrder(page, pane);
  await ctx.close();
  return cols;
}

// A size that comes just after output (a phone taking the pane's size as
// its snapshot arrives) applies after that output is drawn: xterm.js
// parses writes later than it resizes.
test("a resize waits for what was written before it", async ({ page }) => {
  await reset(page);
  const [pane] = await page.evaluate(() => window.__arugula.client.state!.panes.map((p) => p.id));
  await ready(page, pane);
  const line = await page.evaluate(async (p) => {
    const c = window.__arugula.client;
    // Nothing from the daemon meanwhile.
    c.sleep();
    const view = c.panes.get(p)!.view;
    view.resize(40, 10);
    view.reset();
    // Column 30 of a 40-column screen, then 10 columns at once.
    view.write(new TextEncoder().encode("\x1b[H\x1b[2J\x1b[1;30HZ\r\n"));
    view.resize(10, 10);
    await new Promise<void>((r) => view.write(new Uint8Array(0), r));
    const b = (view as unknown as { term: import("@xterm/xterm").Terminal }).term.buffer.active;
    let s = "";
    for (let i = 0; i < 4; i++) s += b.getLine(i)!.translateToString(false);
    return s;
  }, pane);
  expect(line.indexOf("Z")).toBe(29);
});

for (const [name, first, then] of [
  ["upright, then on its side", UPRIGHT, SIDEWAYS],
  ["on its side, then upright", SIDEWAYS, UPRIGHT],
] as const) {
  test(`a pane filled at a computer's width re-wraps in order on a phone, ${name}`, async ({ page, browser }) => {
    await reset(page);
    const [pane] = await page.evaluate(() => window.__arugula.client.state!.panes.map((p) => p.id));
    await ready(page, pane);
    const runs = async () => (await logical(page, pane)).lines.filter((l) => l.startsWith(`row-${ROWS}`)).length;
    for (let n = 1; n <= 3; n++) {
      await type(page, pane, `${PRINT}\n`);
      await expect.poll(runs).toBe(n);
    }
    const wide = await inOrder(page, pane);
    await page.close();

    const cols = await onPhone(browser, pane, first, wide);
    await onPhone(browser, pane, then, cols);
  });
}

// Arugula #1732: a pane narrowed until bash's prompt wraps, then widened
// at that prompt (a phone at 24 columns, then at 47), shows one prompt,
// with no part of the old wrapped one above it, and the output before it
// kept, on the phone and in the daemon's own screen.
test("a pane widened at a wrapped prompt shows one prompt", async ({ page, browser }) => {
  await reset(page);
  const [pane] = await page.evaluate(() => window.__arugula.client.state!.panes.map((p) => p.id));
  await ready(page, pane);
  // The shoot's prompt (screenshots/demo.ts), at a fixed directory: 34 columns.
  const PROMPT = "priya@priya-mbp:~/src/game-night$";
  await type(page, pane, `PS1='\\[\\e]0;t\\a\\]\\[\\e[1;32m\\]priya@priya-mbp\\[\\e[0m\\]:\\[\\e[1;34m\\]~/src/game-night\\[\\e[0m\\]\\$ '; clear; echo kept-1; echo kept-2\n`);
  const wide = (await logical(page, pane)).cols;
  await expect.poll(async () => (await logical(page, pane)).lines.filter((l) => l.startsWith(PROMPT)).length).toBe(1);
  await page.close();

  const shown = async (viewport: { width: number; height: number }, before: number) => {
    const { userAgent, deviceScaleFactor, isMobile, hasTouch } = devices["Pixel 7"];
    const { baseURL, extraHTTPHeaders } = test.info().project.use;
    const ctx = await browser.newContext({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, baseURL, extraHTTPHeaders });
    const p = await ctx.newPage();
    await open(p);
    await expect.poll(() => active(p)).toBe(pane);
    await ready(p, pane);
    await expect.poll(async () => (await logical(p, pane)).cols).not.toBe(before);
    // The shell's redraw for the new width has come.
    await p.waitForTimeout(1000);
    const got = await logical(p, pane);
    await ctx.close();
    return { ...got, lines: got.lines.map((l) => l.trimEnd()).filter((l) => l !== "") };
  };
  const clean = (lines: string[]) => expect(lines.slice(-3)).toEqual(["kept-1", "kept-2", PROMPT]);

  // Narrower than the prompt, so bash draws it on two rows.
  const narrow = await shown({ width: 220, height: 915 }, wide);
  expect(narrow.cols).toBeLessThan(PROMPT.length);
  clean(narrow.lines);
  // A phone upright: wider than the prompt.
  const upright = await shown(UPRIGHT, narrow.cols);
  expect(upright.cols).toBeGreaterThan(PROMPT.length + 1);
  clean(upright.lines);
  // Attached afresh at that width: the daemon's own screen.
  const again = await shown(UPRIGHT, -1);
  clean(again.lines);
});
