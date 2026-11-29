// Go to… and Getting started at a phone's sizes, under a finger (Arugula
// #1550's mobile pass): portrait 390×844 and landscape 844×390. A row in Go
// to… has the room to read its title (it was cut to "P…"), and Getting
// started fits the screen's width, its join command's Copy on it. Run in
// Chrome (phone-overlays.spec.ts) and WebKit (phone-overlays.webkit.spec.ts).

import { expect, type Page, type TestInfo } from "@playwright/test";
import { reset, sheetTab } from "./helpers";

export const SIZES = [
  { name: "portrait", width: 390, height: 844 },
  { name: "landscape", width: 844, height: 390 },
] as const;

const goTo = (page: Page) => page.getByRole("dialog", { name: "Go to…" });
const field = (page: Page) => goTo(page).getByRole("combobox", { name: "Go to" });

/** Go to…, by a finger: the phone's sheet has it under More; a wider page's bar has it. */
async function openGoTo(page: Page) {
  const sheet = page.locator(".sheet-button");
  if (await sheet.isVisible()) {
    await sheet.tap();
    await sheetTab(page, "More");
  }
  await page.locator("[data-open-palette]:visible").first().tap();
  await expect(goTo(page)).toBeVisible();
}

/** The dialog's box is on the screen, and nothing in it is wider than it. */
async function onScreen(page: Page, dialog: ReturnType<Page["getByRole"]>, width: number) {
  const box = (await dialog.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(width + 1);
  expect(await dialog.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
}

export async function gotoRows(page: Page, info: TestInfo) {
  for (const size of SIZES) {
    await page.setViewportSize(size);
    await reset(page);
    await openGoTo(page);
    for (const query of ["", "split"]) {
      await field(page).fill(query);
      const rows = goTo(page).getByRole("option");
      await expect(rows.first()).toBeVisible();
      await onScreen(page, goTo(page), size.width);
      // Each row's title takes at least half the row: a name, not its first letter.
      const shares = await rows.evaluateAll((els) =>
        els.slice(0, 8).map((el) => {
          const title = el.querySelector(".k-goto-title")!;
          return { key: el.getAttribute("data-command"), share: title.getBoundingClientRect().width / el.getBoundingClientRect().width };
        }),
      );
      expect(shares.length).toBeGreaterThan(0);
      for (const s of shares) expect(s.share, `${size.name} "${query}" ${s.key}`).toBeGreaterThan(0.5);
    }
    await page.screenshot({ path: info.outputPath(`goto-${size.name}.png`) });
    // A tap on a row runs it.
    await field(page).fill("split down");
    await expect(goTo(page).getByRole("option").first()).toHaveAttribute("data-command", "Pane/Split down");
    await goTo(page).getByRole("option").first().tap();
    await expect(goTo(page)).toBeHidden();
    await expect.poll(() => page.evaluate(() => window.__arugula.client.state!.panes.length)).toBe(2);
  }
}

export async function gettingStarted(page: Page, info: TestInfo) {
  for (const size of SIZES) {
    await page.setViewportSize(size);
    await reset(page);
    await openGoTo(page);
    await field(page).fill("Getting started");
    await goTo(page).locator('[data-command="Help/Getting started"]').tap();
    const start = page.getByRole("dialog", { name: "Add a machine" });
    await expect(start).toBeVisible();
    await expect(start.locator("[data-start-connect]")).toBeVisible();
    await onScreen(page, start, size.width);
    // Its text wraps inside it, and the join command's Copy is on the screen.
    expect(await start.locator("[data-getting-started]").evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
    const copy = start.locator("[data-start-command] .copy-button");
    await copy.scrollIntoViewIfNeeded();
    const box = (await copy.boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(size.width);
    expect(box.y + box.height).toBeLessThanOrEqual(size.height);
    await page.screenshot({ path: info.outputPath(`getting-started-${size.name}.png`) });
    await page.keyboard.press("Escape");
    await expect(start).toBeHidden();
  }
}
