// Look's sweep (design lift §4.3–4.4, Arugula #1477, #1482, #1679): Look's
// seven presets and three sliders, walked to the sliders' ends
// in both themes, as the page paints them. Every word reads at WCAG AA
// (4.5:1) on the page, a section, a card and a raised card, as do an
// avatar's initials on its identity tint, a lane's name on its pill and
// every word on the place's glow at its strongest;
// --needs (amber, asks you) never lands in the olive band; the sliders
// move the page; and
// Reset brings back Lagoon's dark. Each preset is a card in its own
// colors; a stored Arugula, the default before Joy, loads as Lagoon.
import { expect, test } from "@playwright/test";
import { closeLook, openLook, reset } from "./helpers";

const PRESETS = ["lagoon", "violet", "calm", "moss", "sea-glass", "stone-ink", "graphite-acid"];

test("whatever the preset, theme and sliders, every word reads at 4.5:1 and needs-you stays amber", async ({ page }) => {
  await reset(page);
  const look = await openLook(page);
  for (const preset of PRESETS)
    for (const theme of ["dark", "light"]) {
      await look.locator(`[data-theme-choice="${theme}"]`).click();
      await look.locator(`[data-preset-choice="${preset}"]`).click();
      await expect(page.locator("html")).toHaveAttribute("data-scheme", theme);
      await expect(page.locator("html")).toHaveAttribute("data-preset", preset);
      const worst = await page.evaluate(() => {
        const css = () => getComputedStyle(document.documentElement);
        const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
        const lum = (hex: string) => {
          const [r, g, b] = rgb(hex).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const ratio = (a: string, b: string) => {
          const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
          return (x + 0.05) / (y + 0.05);
        };
        const hue = (hex: string) => {
          const [r, g, b] = rgb(hex);
          const max = Math.max(r, g, b);
          const d = max - Math.min(r, g, b);
          if (!d) return -1;
          const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
          return (h * 60 + 360) % 360;
        };
        const mix = (a: string, b: string, t: number) => `#${[1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - t) + parseInt(b.slice(i, i + 2), 16) * t).toString(16).padStart(2, "0")).join("")}`;
        const slide = (key: string, v: number) => {
          const input = document.querySelector<HTMLInputElement>(`[data-look-slider="${key}"]`)!;
          input.value = String(v);
          input.dispatchEvent(new Event("input", { bubbles: true }));
        };
        let min = Infinity;
        let at = "";
        const olive: string[] = [];
        const canvases = new Set<string>();
        const ends = [0, 100];
        for (const light of ends)
          for (const warmth of ends)
            for (const depth of ends) {
              slide("light", light);
              slide("warmth", warmth);
              slide("depth", depth);
              const s = css();
              const v = (k: string) => s.getPropertyValue(`--${k}`).trim();
              canvases.add(v("canvas"));
              for (const word of ["ink", "ink-dim", "accent", "needs", "fail", "done", "review"])
                for (const on of ["canvas", "section", "card", "card-raised"]) {
                  const r = ratio(v(word), v(on));
                  if (r < min) [min, at] = [r, `--${word} on --${on} at ${light}/${warmth}/${depth}`];
                }
              // An avatar's initials on its identity tint (#1685): 42% of each joy color over the card, or the well in dark.
              const ground = v(document.documentElement.dataset.scheme === "dark" ? "well" : "card");
              for (const n of [1, 2, 3, 4, 5]) {
                const r = ratio(v("ink"), mix(ground, v(`joy-${n}`), 0.42));
                if (r < min) [min, at] = [r, `--ink on an avatar's joy-${n} tint at ${light}/${warmth}/${depth}`];
              }
              // A lane's name on its pill (#1686): 22% of its role color over a section.
              for (const role of ["ink-dim", "accent", "review", "done"]) {
                const r = ratio(v("ink"), mix(v("section"), v(role), 0.22));
                if (r < min) [min, at] = [r, `--ink on the ${role} lane pill at ${light}/${warmth}/${depth}`];
              }
              // With the place's glow at its strongest (#1687): the rail on 7% of each hue and 5% of joy-3 over a section, a section 86% over that, a title's wash 8% over that.
              for (const n of [1, 2, 3, 4, 5]) {
                const glow = mix(mix(v("section"), v(`joy-${n}`), 0.07), v("joy-3"), 0.05);
                const sec = mix(glow, v("section"), 0.86);
                for (const on of [glow, sec, mix(sec, v(`joy-${n}`), 0.08)])
                  for (const word of ["ink", "ink-dim", "accent", "needs", "fail", "done", "review"]) {
                    const r = ratio(v(word), on);
                    if (r < min) [min, at] = [r, `--${word} on joy-${n}'s glow at ${light}/${warmth}/${depth}`];
                  }
              }
              const h = hue(v("needs"));
              if (h >= 45 && h <= 75) olive.push(`${light}/${warmth}/${depth}: ${v("needs")}`);
            }
        return { min, at, olive, canvases: canvases.size };
      });
      expect(worst.min, `${preset} ${theme}: ${worst.at}`).toBeGreaterThanOrEqual(4.5);
      expect(worst.olive, `${preset} ${theme}`).toEqual([]);
      expect(worst.canvases, `${preset} ${theme}: light and warmth move the page`).toBe(4);
    }

  // Reset: Dark, Lagoon, its sliders (darkest, neutral, flat): Aaron's pick (#1679).
  await look.getByRole("button", { name: "Reset", exact: true }).click();
  await expect(page.locator("html")).toHaveAttribute("data-scheme", "dark");
  await expect(page.locator("html")).toHaveAttribute("data-preset", "lagoon");
  for (const [key, v] of [["light", "100"], ["warmth", "50"], ["depth", "0"]] as const) await expect(look.locator(`[data-look-slider="${key}"]`)).toHaveValue(v);
  const token = (k: string) => page.evaluate((k) => getComputedStyle(document.documentElement).getPropertyValue(`--${k}`).trim(), k);
  expect(await token("canvas")).toBe("#051519");
  expect(await token("accent")).toBe("#35cebc");
  expect(await token("joy-1")).toBe("#8bdc6a");
  // Light starts at Lagoon's paler paper, with a deep teal.
  await look.locator('[data-theme-choice="light"]').click();
  await expect(look.locator('[data-look-slider="light"]')).toHaveValue("50");
  expect(await token("accent")).toBe("#07665b");
  await closeLook(page);
});

test("Look shows each preset as a card in its own colors, and picking Violet repaints the page", async ({ page }) => {
  await reset(page);
  const look = await openLook(page);
  await look.locator('[data-theme-choice="dark"]').click();
  const cards = look.locator("[data-preset-choice]");
  await expect(cards).toHaveText(["Lagoon", "Violet", "Calm", "Moss", "Sea glass", "Stone & ink", "Graphite & acid"]);
  await expect(look.locator('[data-preset-choice="lagoon"]')).toHaveAttribute("aria-checked", "true");
  // Every card has its canvas, a section with ink and the accent, and three joy dots.
  for (const card of await cards.all()) await expect(card.locator("[data-preset-sample] i")).toHaveCount(5);
  // Violet's card wears Violet's colors, whatever is picked.
  const violet = look.locator('[data-preset-choice="violet"]');
  await expect(violet.locator("[data-preset-sample]")).toHaveCSS("background-color", "rgb(17, 15, 34)");
  await expect(violet.locator(".preset-sample-joy i").first()).toHaveCSS("background-color", "rgb(165, 148, 255)");
  await violet.click();
  await expect(page.locator("html")).toHaveAttribute("data-preset", "violet");
  await expect(violet).toHaveAttribute("aria-checked", "true");
  const token = (k: string) => page.evaluate((k) => getComputedStyle(document.documentElement).getPropertyValue(`--${k}`).trim(), k);
  expect(await token("canvas")).toBe("#110f22");
  expect(await token("joy-1")).toBe("#a594ff");
  await closeLook(page);
});

test("Arugula, the default stored from before Joy, loads as Lagoon with the rest of the Look kept; another pick stays", async ({ page }) => {
  await page.addInitScript(() => {
    if (!sessionStorage.getItem("seeded")) {
      sessionStorage.setItem("seeded", "1");
      localStorage.setItem("arugula-appearance", JSON.stringify({ theme: "light", preset: "arugula", light: null, warmth: 0, depth: 0.75 }));
    }
  });
  await reset(page);
  await expect(page.locator("html")).toHaveAttribute("data-preset", "lagoon");
  await expect(page.locator("html")).toHaveAttribute("data-scheme", "light");
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem("arugula-appearance")!))).toEqual({ theme: "light", preset: "lagoon", light: null, warmth: 0, depth: 0.75, motion: true });
  // Moss, picked, stays Moss.
  await page.evaluate(() => localStorage.setItem("arugula-appearance", JSON.stringify({ theme: "dark", preset: "moss", light: null, warmth: 0.5, depth: 0 })));
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-preset", "moss");
});
