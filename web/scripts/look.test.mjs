// Look (shared/kit/look.ts): the brand (design lift §4.4) paints Aaron's
// picks: Lagoon by default (Joy, #1679), and Calm, the Arugula look before
// it, as it was; every preset keeps its accent clear of
// the signals; the sliders move the neutrals and leave the signals; and
// whatever the preset, theme and sliders, every word reads at 4.5:1; and
// the terminals, editors and Docs are drawn from the same paint (#1511). Run
// with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { ansi, contrast, house, mix, oklch, paint, paperUi, PRESETS, preset, sliders, tooClose, uiOf } from "../src/shared/kit/look.ts";
import { identityOf, idStyle } from "../src/shared/kit/identity.ts";

const themes = [["dark", true], ["light", false]];

test("Lagoon is the default, teal on teal-black and a deep teal on pale teal paper", () => {
  assert.equal(PRESETS[0].id, "lagoon");
  assert.equal(preset("nope").id, "lagoon");
  assert.equal(preset().id, "lagoon");
  for (const [name, dark] of themes) {
    const t = paint(dark, sliders(dark));
    const [l, c, h] = oklch(t.accent);
    assert.ok(h > 170 && h < 195 && c > 0.07, `${name}: accent ${t.accent} is teal`);
    assert.ok(dark ? l > 0.7 : l < 0.5, `${name}: accent ${t.accent}`);
    const canvas = oklch(t.canvas);
    assert.ok(canvas[2] > 180 && canvas[2] < 230 && canvas[1] > 0.01, `${name}: canvas ${t.canvas} is teal-tinted`);
    assert.ok(contrast(t["on-accent"], t["accent-fill"]) >= 4.5, `${name}: on-accent`);
  }
  assert.deepEqual(sliders(true), { light: 1, warmth: 0.5, depth: 0 });
});

test("Calm is the Arugula look before Joy, unchanged, and a stored Arugula, the old default, reads as Lagoon", () => {
  const calm = preset("calm");
  assert.equal(preset("arugula").id, "lagoon");
  assert.equal(paint(true, sliders(true, calm), calm).accent, "#78ce57");
  assert.equal(paint(true, sliders(true, calm), calm).canvas, "#08121b");
  assert.equal(paint(false, sliders(false, calm), calm).accent, "#3e5a05");
  // Light's fills stay bright, with dark words on them.
  const light = paint(false, sliders(false, calm), calm);
  assert.ok(oklch(light["accent-fill"])[0] > 0.8, light["accent-fill"]);
  assert.ok(contrast(light["on-accent"], light["accent-fill"]) >= 4.5);
  assert.deepEqual(sliders(true, calm), { light: 1, warmth: 0, depth: 0 });
});

test("seven presets, each accent kept 28° from amber and red, 22° from in-review blue", () => {
  assert.deepEqual(
    PRESETS.map((p) => p.name),
    ["Lagoon", "Violet", "Calm", "Moss", "Sea glass", "Stone & ink", "Graphite & acid"],
  );
  for (const p of PRESETS)
    for (const [name, dark] of themes) {
      assert.deepEqual(tooClose((dark ? p.dark : p.light).hue), [], `${p.id} ${name}`);
      const a = paint(dark, sliders(dark, p)).accent;
      assert.deepEqual(tooClose(oklch(a)[2]), [], `${p.id} ${name}: painted ${a}`);
    }
  assert.deepEqual(tooClose(60), ["needs"]);
  assert.deepEqual(tooClose(10), ["fail"]);
});

test("every preset has five joy colors, a mark reads on each at 3:1, and Lagoon, Violet and Calm share today's status colors", () => {
  const signals = (dark) => (dark ? ["#eea54a", "#ec6c5f", "#8fb4dc", "#6fc884"] : ["#764300", "#952b23", "#255387", "#07602b"]);
  for (const p of PRESETS)
    for (const [name, dark] of themes) {
      const t = paint(dark, sliders(dark, p), p);
      const at = `${p.id} ${name}`;
      const joy = [1, 2, 3, 4, 5].map((n) => t[`joy-${n}`]);
      for (const c of joy) assert.match(c, /^#[0-9a-f]{6}$/, at);
      assert.equal(new Set(joy).size, 5, `${at}: five joy colors ${joy}`);
      for (const c of joy) assert.ok(contrast(t["on-accent"], c) >= 3, `${at}: --on-accent on ${c} is ${contrast(t["on-accent"], c).toFixed(2)}`);
      // Ink, dim ink, the accent and the status colors on the canvas, a section and a card.
      for (const word of ["ink", "ink-dim", "accent", "needs", "fail", "review", "done"])
        for (const on of ["canvas", "section", "card"]) assert.ok(contrast(t[word], t[on]) >= 4.5, `${at}: --${word} on --${on}`);
      // The Doc's three palettes share them exactly; a deeper preset's step only as far as its surfaces need.
      if (["lagoon", "violet", "calm"].includes(p.id)) assert.deepEqual(["needs", "fail", "review", "done"].map((k) => t[k]), signals(dark), `${at}: the status colors are Calm's`);
    }
  // The Doc's picks, where a preset names them.
  assert.deepEqual([1, 2, 3, 4, 5].map((n) => paint(true, sliders(true))[`joy-${n}`]), ["#8bdc6a", "#3fd8c6", "#a594ff", "#f06bc9", "#ffa26b"]);
  const violet = preset("violet");
  assert.equal(paint(true, sliders(true, violet), violet)["joy-1"], "#a594ff");
  // Moss's are stepped around the wheel from its accent, none on failing's red.
  const moss = paint(true, sliders(true, preset("moss")), preset("moss"));
  for (const n of [1, 2, 3, 4, 5]) assert.deepEqual(tooClose(oklch(moss[`joy-${n}`])[2]).filter((s) => s === "fail"), [], `moss joy-${n}`);
});

test("an id's identity color is stable and spreads over all five joy colors (#1679)", () => {
  // FNV-1a, so the same id is the same color on every run, page and device.
  assert.equal(identityOf("brd_d7347ed60e3b735391e8ce076e807e06"), identityOf("brd_d7347ed60e3b735391e8ce076e807e06"));
  assert.deepEqual(["", "a", "brd_e2e0launch", "prj_aaaa0002"].map(identityOf), [2, 1, 4, 3]);
  assert.deepEqual(idStyle("a"), { "--id": "var(--joy-1)" });
  const counts = [0, 0, 0, 0, 0];
  for (let i = 0; i < 1000; i++) counts[identityOf(`brd_${i.toString(16).padStart(8, "0")}`) - 1]++;
  for (const c of counts) assert.ok(c > 150 && c < 250, `spread ${counts}`);
});

test("an avatar's initials and a project mark's read at 4.5:1 on any identity tint, whatever the preset, theme and sliders", () => {
  const steps = [0, 0.25, 0.5, 0.75, 1];
  for (const p of PRESETS)
    for (const [name, dark] of themes)
      for (const light of steps)
        for (const warmth of steps)
          for (const depth of steps) {
            const t = paint(dark, { light, warmth, depth }, p);
            // kit.css: an avatar is 42% of --id over the card (the well in dark); a project mark 30% over a raised card (the well).
            for (const n of [1, 2, 3, 4, 5])
              for (const [k, ground] of [[0.42, dark ? "well" : "card"], [0.3, dark ? "well" : "card-raised"]]) {
                const r = contrast(t.ink, mix(t[ground], t[`joy-${n}`], k));
                assert.ok(r >= 4.5, `${p.id} ${name} ${light}/${warmth}/${depth}: ink on ${k * 100}% joy-${n} over --${ground} is ${r.toFixed(2)}`);
              }
          }
});

test("a lane's name reads at 4.5:1 on its pill, 22% of its role color over a section, whatever the preset, theme and sliders (#1686)", () => {
  const steps = [0, 0.25, 0.5, 0.75, 1];
  for (const p of PRESETS)
    for (const [name, dark] of themes)
      for (const light of steps)
        for (const warmth of steps)
          for (const depth of steps) {
            const t = paint(dark, { light, warmth, depth }, p);
            for (const role of ["ink-dim", "accent", "review", "done"]) {
              const r = contrast(t.ink, mix(t.section, t[role], 0.22));
              assert.ok(r >= 4.5, `${p.id} ${name} ${light}/${warmth}/${depth}: ink on the ${role} pill is ${r.toFixed(2)}`);
            }
          }
});

test("with the place's glow at its strongest, every word still reads at 4.5:1 on the rail, in a section and on a title's wash (#1687)", () => {
  const steps = [0, 0.25, 0.5, 0.75, 1];
  for (const p of PRESETS)
    for (const [name, dark] of themes)
      for (const light of steps)
        for (const warmth of steps)
          for (const depth of steps) {
            const t = paint(dark, { light, warmth, depth }, p);
            for (const n of [1, 2, 3, 4, 5]) {
              // platform.css: the frame is the section under 7% of the place's hue and 5% of joy-3, where both are strongest.
              const glow = mix(mix(t.section, t[`joy-${n}`], 0.07), t["joy-3"], 0.05);
              // kit.css: a section is 86% over it; a title's wash is 8% of the hue over that.
              const section = mix(glow, t.section, 0.86);
              const grounds = { rail: glow, section, wash: mix(section, t[`joy-${n}`], 0.08) };
              for (const [where, on] of Object.entries(grounds))
                for (const word of ["ink", "ink-dim", "accent", "needs", "fail", "review", "done"]) {
                  const r = contrast(t[word], on);
                  assert.ok(r >= 4.5, `${p.id} ${name} ${light}/${warmth}/${depth} joy-${n}: --${word} on the ${where} is ${r.toFixed(2)}`);
                }
            }
          }
});

test("the sliders move the surfaces and leave the signals", () => {
  for (const [name, dark] of themes) {
    const at = (s) => paint(dark, { ...sliders(dark), ...s });
    assert.ok(oklch(at({ light: 1 }).canvas)[0] < oklch(at({ light: 0 }).canvas)[0], `${name}: darker`);
    const step = (p) => Math.abs(oklch(p.card)[0] - oklch(p.canvas)[0]);
    assert.ok(step(at({ depth: 0 })) < step(at({ depth: 1 })), `${name}: depth steps the surfaces`);
    assert.match(at({ depth: 0 })["shadow-card"], /rgb\(0 0 0 \/ 0\)/);
    // Warmth on an untinted preset (Arugula's dark tint is blue).
    const h = oklch(paint(dark, { ...sliders(dark), warmth: 1 }, preset("moss")).canvas)[2];
    assert.ok(h > 30 && h < 100, `${name}: warm canvas hue ${h}`);
    // Needs-you only steps its lightness to stay legible: its hue stays.
    const hue = (p) => oklch(p.needs)[2];
    assert.ok(Math.abs(hue(at({ warmth: 1, depth: 1 })) - hue(at({}))) < 4, `${name}: needs stays amber`);
  }
});

test("whatever the preset, theme and sliders, every word reads at 4.5:1 and needs-you stays amber", () => {
  const steps = [0, 0.25, 0.5, 0.75, 1];
  for (const p of PRESETS)
    for (const [name, dark] of themes)
      for (const light of steps)
        for (const warmth of steps)
          for (const depth of steps) {
            const t = paint(dark, { light, warmth, depth }, p);
            const at = `${p.id} ${name} ${light}/${warmth}/${depth}`;
            for (const word of ["ink", "ink-dim", "accent", "needs", "fail", "done", "review", "gh-open", "gh-merged", "gh-closed", "gh-queued", "gh-draft"])
              for (const on of ["canvas", "section", "card", "card-raised"]) {
                const r = contrast(t[word], t[on]);
                assert.ok(r >= 4.5, `${at}: --${word} on --${on} is ${r.toFixed(2)}`);
              }
            assert.ok(contrast(t["on-accent"], t["accent-fill"]) >= 4.5, `${at}: on-accent`);
            // The accent's words on its own tints: selected, "on", under the pointer.
            for (const on of ["canvas", "section", "card"])
              for (const k of [0.14, 0.18, 0.26]) {
                const r = contrast(t.accent, mix(t[on], t["accent-fill"], k));
                assert.ok(r >= 4.5, `${at}: --accent on its ${k * 100}% tint over --${on} is ${r.toFixed(2)}`);
              }
            assert.ok(contrast(t["on-needs"], t.needs) >= 4.5, `${at}: on-needs`);
            assert.ok(contrast(t["well-ink"], t.well) >= 4.5 && contrast(t["well-dim"], t.well) >= 4.5, `${at}: the well`);
            const [, , h] = oklch(t.needs);
            assert.ok(h >= 40 && h <= 80, `${at}: needs hue ${h}`);
          }
});

test("a terminal and an editor wear the look: the well, its ink, and sixteen colors that read on it", () => {
  for (const p of PRESETS)
    for (const [name, dark] of themes)
      for (const light of [0, 1]) {
        const t = paint(dark, { ...sliders(dark, p), light }, p);
        const u = uiOf(t, dark);
        const at = `${p.id} ${name} ${light}`;
        assert.equal(u.bg, t.well, `${at}: a terminal sits on the well`);
        for (const k of ["fg", "dim", "accent", "danger", "ok", "warn", "info", "peach", "teal", "pink", "merged", "subtle"])
          for (const on of ["bg", "surface", "raised"]) assert.ok(contrast(u[k], u[on]) >= 4.5, `${at}: ${k} on ${on} is ${contrast(u[k], u[on]).toFixed(2)}`);
        const c = ansi(t, dark);
        assert.equal(c.length, 16);
        // Red to cyan, plain and bright, read on the well.
        for (const i of [1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14, 15]) assert.ok(contrast(c[i], t.well) >= 4.5, `${at}: ansi ${i} ${c[i]} is ${contrast(c[i], t.well).toFixed(2)}`);
      }
});

test("a Doc's house pair is Calm at its own sliders, whatever is picked, and reads on its paper", () => {
  const calm = preset("calm");
  for (const [name, dark] of themes) {
    const h = house(dark);
    const t = paint(dark, sliders(dark, calm), calm);
    assert.equal(h.paper, t.paper, name);
    assert.equal(h.ink, t.ink, name);
    assert.equal(h.live, t.accent, name);
    for (const k of ["ink", "ink-soft", "ink-faint", "link", "leaf", "pepper", "sky", "plum", "sun", "stone"])
      for (const on of ["paper", "tint"]) assert.ok(contrast(h[k], h[on]) >= 4.5, `${name}: ${k} on ${on} is ${contrast(h[k], h[on]).toFixed(2)}`);
    assert.equal(h.drawing, house(false).paper, `${name}: a drawing sits on the light paper`);
    // The prototype kit is on the same paper.
    assert.equal(paperUi(dark).bg, h.paper, name);
  }
});
