// Arugula #1676: a Doc's stat tiles reflow instead of squeezing. The six
// tiles of the issue's screenshot, on their fixture page (the Doc renderer
// in the production CSS order), at 1440, 1000 and 700 wide: no value's
// number wraps or spills out of its tile, no label breaks inside a word,
// the tiles of a row are one height, and at 1440 six tiles are two rows of
// three. Three tiles stay one row in a Doc beside a pane and go two to a
// row on a phone, as doc.spec.ts has them. A pass leaves each width's
// picture in its output.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";
import { TILES } from "./doc-stats-cases";

/** Items grouped by their top: one list per row, top to bottom. */
const byRow = <T extends { top: number }>(items: T[]) => [...new Set(items.map((i) => i.top))].sort((a, b) => a - b).map((top) => items.filter((i) => i.top === top));

for (const width of [1440, 1000, 700]) {
  test(`${width} wide: values stay whole, labels break at spaces, a row's tiles are one height`, async ({ page }, info) => {
    const body = await fixturePage("./doc-stats-page.tsx", { appLast: true });
    await page.route("**/doc-stats.html*", (r) => r.fulfill({ contentType: "text/html", body }));
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/doc-stats.html");
    const tiles = page.locator(".doc-stat");
    await expect(tiles).toHaveCount(TILES.length);
    await page.locator(".doc-stats").screenshot({ path: info.outputPath(`doc-stats-${width}.png`) });
    for (const [i, t] of TILES.entries()) {
      await expect(tiles.nth(i).locator("dt")).toHaveText(t.label);
      await expect(tiles.nth(i).locator(".doc-stat-value")).toHaveText(t.value);
    }
    const seen = await page.evaluate(() => {
      // The lines a stretch of text sits on: one top per line box.
      const lines = (node: Node, from = 0, to = node.textContent!.length) => {
        const r = document.createRange();
        r.setStart(node, from);
        r.setEnd(node, to);
        return new Set([...r.getClientRects()].map((b) => Math.round(b.top))).size;
      };
      return [...document.querySelectorAll<HTMLElement>(".doc-stat")].map((tile) => {
        const label = tile.querySelector("dt")!.firstChild!;
        const words = [...label.textContent!.matchAll(/\S+/g)].map((m) => ({ word: m[0], lines: lines(label, m.index, m.index + m[0].length) }));
        const num = tile.querySelector(".doc-stat-num")!;
        const box = tile.getBoundingClientRect();
        const n = num.getBoundingClientRect();
        return {
          top: Math.round(box.top),
          height: Math.round(box.height),
          numLines: lines(num.firstChild!),
          numInside: n.left >= box.left && n.right <= box.right,
          broken: words.filter((w) => w.lines > 1).map((w) => w.word),
        };
      });
    });
    for (const [i, s] of seen.entries()) {
      expect(s.numLines, `${TILES[i].value}: its number on one line`).toBe(1);
      expect(s.numInside, `${TILES[i].value}: its number inside its tile`).toBe(true);
      expect(s.broken, `${TILES[i].label}: no word broken`).toEqual([]);
    }
    const rows = byRow(seen);
    for (const row of rows) expect(new Set(row.map((s) => s.height)).size, "a row's tiles are one height").toBe(1);
    if (width === 1440) expect(rows.map((r) => r.length), "two rows of three").toEqual([3, 3]);
  });
}

for (const [width, rows] of [[480, [3]], [412, [2, 1]]] as const) {
  test(`${width} wide: three tiles go ${rows.join(" then ")} to a row`, async ({ page }) => {
    const body = await fixturePage("./doc-stats-page.tsx", { appLast: true });
    await page.route("**/doc-stats.html*", (r) => r.fulfill({ contentType: "text/html", body }));
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/doc-stats.html?n=3");
    await expect(page.locator(".doc-stat")).toHaveCount(3);
    const tops = await page.locator(".doc-stat").evaluateAll((ts) => ts.map((t) => ({ top: Math.round(t.getBoundingClientRect().top) })));
    expect(byRow(tops).map((r) => r.length)).toEqual(rows);
  });
}
