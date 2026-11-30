// Appearance: this device's theme, preset, Look's three sliders and Motion
// (design lift §4.3, §4.4). Each change applies at once, so the page is
// the preview. One dialog, Look (`s`, the top bar's Look, the phone's
// settings menu and Go to…): Settings has no Appearance of its own (Lift 7).

import { useEffect, useMemo, useState } from "preact/hooks";
import { control } from "../controls";
import { useBindings } from "../keys";
import { usePhone, useSubscribe } from "./hooks";
import { Modal } from "./modal";
import { appearance, isDefaultAppearance, isLight, lookSliders, onAppearance, resetAppearance, setAppearance, setPreset, THEMES } from "../appearance";
import { paint, PRESETS, sliders, type Preset, type Sliders } from "../kit/look";

let shown = false;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

export function openAppearance() {
  shown = true;
  changed();
}

export function AppearanceLayer() {
  // Look (Lift 3, #1479): the top bar's Look. It, light/dark and depth
  // have no key by default (#1534); the design reference keeps its own
  // `s` (its Look, that page only).
  const away = () => location.pathname !== "/design";
  useBindings(
    [
      { ...control("look"), when: away, run: () => (shown ? close() : openAppearance()) },
      // A step of the theme (light ↔ dark) and of depth (flat → deep, round again).
      { ...control("look.theme"), when: away, run: () => setAppearance({ theme: themeNow() === "light" ? "dark" : "light" }) },
      { ...control("look.depth"), when: away, run: () => setAppearance({ depth: nextDepth(appearance().depth) }) },
    ],
    [],
  );
  const [, tick] = useState(0);
  useEffect(() => {
    const fn = () => tick((t) => t + 1);
    listeners.add(fn);
    const off = onAppearance(fn);
    return () => {
      listeners.delete(fn);
      off();
    };
  }, []);
  if (!shown) return null;
  return <AppearanceDialog close={close} />;
}

/** The theme as it shows now: System's is the system's. */
const themeNow = () => {
  const t = appearance().theme;
  return t === "system" ? (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark") : t;
};

/** Depth's next step of a quarter, back to flat past deep. */
const nextDepth = (d: number) => (d >= 1 ? 0 : Math.min(1, Math.round(d * 4 + 1) / 4));

function close() {
  shown = false;
  changed();
}

/** Back to nothing picked: Dark, Lagoon and its sliders. */
function ResetAppearance() {
  useSubscribe(onAppearance);
  return (
    <button class="secondary" type="button" onClick={resetAppearance} disabled={isDefaultAppearance()}>
      Reset
    </button>
  );
}

function AppearanceDialog({ close }: { close: () => void }) {
  // On a phone its buttons stay at its foot while the rest scrolls (Arugula #1550).
  const phone = usePhone();
  return (
    <Modal
      class="appearance"
      title="Appearance"
      close={close}
      root={phone ? { "data-appearance": true, "data-phone": "" } : { "data-appearance": true }}
      buttons={
        <>
          <ResetAppearance />
          <button class="secondary" type="button" onClick={close}>
            Done
          </button>
        </>
      }
    >
      <AppearanceControls />
    </Modal>
  );
}

/** The sliders, each with the words at its two ends. */
const LOOK: { key: keyof Sliders; name: string; ends: [string, string] }[] = [
  { key: "light", name: "Lightness", ends: ["Lighter", "Darker"] },
  { key: "warmth", name: "Warmth", ends: ["Cool", "Warm"] },
  { key: "depth", name: "Depth", ends: ["Flat", "Deep"] },
];

/** What the dialog holds: the theme and the preset, then the sliders and Motion. */
function AppearanceControls() {
  useSubscribe(onAppearance);
  const a = appearance();
  const s = lookSliders(a);
  return (
    <div class="appearance-controls" data-appearance-controls>
      <p class="dim">On this device. The terminals follow the theme.</p>
      <h3 id="appearance-theme">Theme</h3>
      <div class="seg" role="radiogroup" aria-labelledby="appearance-theme">
        {THEMES.map((t) => (
          <button key={t.id} type="button" role="radio" aria-checked={a.theme === t.id} class={a.theme === t.id ? "on" : undefined} data-theme-choice={t.id} onClick={() => setAppearance({ theme: t.id })}>
            {t.name}
          </button>
        ))}
      </div>
      <h3 id="appearance-preset">Preset</h3>
      <div class="appearance-presets" role="radiogroup" aria-labelledby="appearance-preset">
        {PRESETS.map((p) => (
          <PresetCard key={p.id} p={p} dark={!isLight(a)} on={a.preset === p.id} />
        ))}
      </div>
      <h3>Look</h3>
      <div class="appearance-sliders">
        {LOOK.map((k) => (
          <label key={k.key} class="appearance-slider">
            <span class="dim">{k.ends[0]}</span>
            <input
              type="range"
              min={0}
              max={100}
              aria-label={k.name}
              data-look-slider={k.key}
              value={Math.round(s[k.key] * 100)}
              onInput={(e) => setAppearance({ [k.key]: +(e.target as HTMLInputElement).value / 100 })}
            />
            <span class="dim">{k.ends[1]}</span>
          </label>
        ))}
      </div>
      <label class="control-check">
        <input type="checkbox" role="switch" class="sw-switch" data-motion-switch checked={a.motion} onChange={(e) => setAppearance({ motion: (e.target as HTMLInputElement).checked })} /> Motion
      </label>
    </div>
  );
}

/** A preset as a card: its own colors in the theme now, at its own
 * sliders (the canvas, a section with a line of ink and the accent, and
 * the joy gradient's three), beside its name, as the picker before Look
 * showed a palette (#1679). */
function PresetCard({ p, dark, on }: { p: Preset; dark: boolean; on: boolean }) {
  const t = useMemo(() => paint(dark, sliders(dark, p), p), [p, dark]);
  return (
    <button type="button" role="radio" aria-checked={on} class={on ? "appearance-preset on" : "appearance-preset"} data-preset-choice={p.id} onClick={() => setPreset(p.id)}>
      <span class="preset-sample" style={{ background: t.canvas }} aria-hidden="true" data-preset-sample>
        <span class="preset-sample-section" style={{ background: t.section }}>
          <i style={{ background: t.ink }} />
          <i style={{ background: t.accent }} />
        </span>
        <span class="preset-sample-joy">
          {[1, 2, 3].map((n) => (
            <i key={n} style={{ background: t[`joy-${n}`] }} />
          ))}
        </span>
      </span>
      {p.name}
    </button>
  );
}
