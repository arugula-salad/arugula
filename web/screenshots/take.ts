// `just recording`'s camera (./recording.spec.ts): a page's frames as
// Chrome paints them (the DevTools screencast, each frame with its time),
// a drawn cursor (the screencast has none) that moves as a hand does, and
// a dot where a thumb taps on a phone. ./encode.sh turns the frames into
// video.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { CDPSession, Locator, Page } from "@playwright/test";

/** One page's screencast: its frames (JPEG) in `dir`, and when each came. */
export class Screencast {
  private cdp: CDPSession | null = null;
  private frames: { t: number; file: string }[] = [];
  private writes: Promise<void>[] = [];

  constructor(
    private page: Page,
    private dir: string,
  ) {
    mkdirSync(dir, { recursive: true });
  }

  async start() {
    this.cdp = await this.page.context().newCDPSession(this.page);
    this.cdp.on("Page.screencastFrame", ({ data, metadata, sessionId }) => {
      const file = join(this.dir, `${String(this.frames.length).padStart(5, "0")}.jpg`);
      this.frames.push({ t: metadata.timestamp ?? Date.now() / 1000, file });
      this.writes.push(Promise.resolve(writeFileSync(file, Buffer.from(data, "base64"))));
      void this.cdp?.send("Page.screencastFrameAck", { sessionId }).catch(() => {});
    });
    await this.cdp.send("Page.startScreencast", { format: "jpeg", quality: 95, everyNthFrame: 1 });
  }

  /** Stop, and write `frames.txt`: ffmpeg's concat list, each frame held
   * until the next, from `from` (seconds since the epoch) to `to`, less
   * the spans in `cuts` (a page loading, say). A cut with a hold keeps the
   * frame before it on screen that long instead. */
  async stop(from: number, to: number, cuts: Cut[] = []) {
    await this.cdp?.send("Page.stopScreencast");
    await Promise.all(this.writes);
    const lines: string[] = [];
    let last = "";
    let at = from;
    for (const c of [...cuts.filter((c) => c.from < to), { from: to, to, hold: 0 }].sort((x, y) => x.from - y.from)) {
      // The frame showing at `at`, then each that came before the cut.
      const shown = this.frames.filter((f, i) => f.t < c.from && (i + 1 === this.frames.length || this.frames[i + 1].t > at));
      shown.forEach((f, i) => {
        const end = i + 1 < shown.length ? shown[i + 1].t : c.from;
        lines.push(`file '${f.file}'`, `duration ${(end - Math.max(f.t, at)).toFixed(4)}`);
        last = f.file;
      });
      if (c.hold) lines.push(`file '${last}'`, `duration ${c.hold.toFixed(4)}`);
      at = c.to;
    }
    // The concat demuxer drops the last frame's duration without this.
    lines.push(`file '${last}'`);
    writeFileSync(join(this.dir, "frames.txt"), lines.join("\n") + "\n");
  }
}

/** A span of a take left out of the video (seconds since the epoch), or
 * held on its first frame for `hold` seconds. */
export type Cut = { from: number; to: number; hold: number };

/** A drawn cursor for every page of a desktop context (an init script): it
 * follows the mouse, rings out on a click, and keeps its place across a
 * page load. */
export function cursorScript() {
  const KEY = "rec.cursor";
  let [x, y] = JSON.parse(sessionStorage.getItem(KEY) ?? "[760, 470]") as [number, number];
  let el: HTMLDivElement | null = null;
  const place = () => {
    if (el) el.style.transform = `translate(${x - 3}px, ${y - 2}px)`;
  };
  const make = () => {
    el = document.createElement("div");
    el.innerHTML =
      '<svg width="26" height="34" viewBox="0 0 26 34"><path d="M3 2.5v24.5l6.2-6 4.5 10 4-1.8-4.4-9.8h8.4z" fill="#fff" stroke="#111" stroke-width="1.7" stroke-linejoin="round"/></svg>';
    Object.assign(el.style, { position: "fixed", left: "0", top: "0", zIndex: "2147483647", pointerEvents: "none", filter: "drop-shadow(0 2px 3px rgba(0,0,0,.45))" });
    document.documentElement.appendChild(el);
    place();
  };
  if (document.documentElement) make();
  else document.addEventListener("DOMContentLoaded", make);
  addEventListener(
    "mousemove",
    (e) => {
      [x, y] = [e.clientX, e.clientY];
      sessionStorage.setItem(KEY, JSON.stringify([x, y]));
      place();
    },
    true,
  );
  addEventListener(
    "mousedown",
    (e) => {
      const ring = document.createElement("div");
      Object.assign(ring.style, {
        position: "fixed",
        left: `${e.clientX - 18}px`,
        top: `${e.clientY - 18}px`,
        width: "36px",
        height: "36px",
        borderRadius: "50%",
        border: "3px solid rgba(255,255,255,.85)",
        zIndex: "2147483646",
        pointerEvents: "none",
        transition: "transform .45s ease-out, opacity .45s ease-out",
        transform: "scale(.4)",
        opacity: "1",
      });
      document.documentElement.appendChild(ring);
      requestAnimationFrame(() => requestAnimationFrame(() => Object.assign(ring.style, { transform: "scale(1.4)", opacity: "0" })));
      setTimeout(() => ring.remove(), 600);
    },
    true,
  );
}

/** A thumb's dot where a phone is tapped (an init script). */
export function tapScript() {
  addEventListener(
    "touchstart",
    (e) => {
      const t = e.touches[0];
      const dot = document.createElement("div");
      Object.assign(dot.style, {
        position: "fixed",
        left: `${t.clientX - 22}px`,
        top: `${t.clientY - 22}px`,
        width: "44px",
        height: "44px",
        borderRadius: "50%",
        background: "rgba(255,255,255,.55)",
        boxShadow: "0 0 0 2px rgba(255,255,255,.8)",
        zIndex: "2147483647",
        pointerEvents: "none",
        transition: "transform .5s ease-out, opacity .5s ease-out",
      });
      document.documentElement.appendChild(dot);
      setTimeout(() => Object.assign(dot.style, { transform: "scale(1.5)", opacity: "0" }), 180);
      setTimeout(() => dot.remove(), 800);
    },
    true,
  );
}

/** The mouse, moved as a hand moves it: eased, at about 60 steps a second. */
export class Hand {
  private x = 760;
  private y = 470;

  constructor(private page: Page) {}

  async to(x: number, y: number, ms = 700) {
    const [x0, y0] = [this.x, this.y];
    const steps = Math.max(1, Math.round(ms / 16));
    for (let i = 1; i <= steps; i++) {
      const k = i / steps;
      const e = k < 0.5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2;
      await this.page.mouse.move(x0 + (x - x0) * e, y0 + (y - y0) * e);
      await this.page.waitForTimeout(16);
    }
    [this.x, this.y] = [x, y];
  }

  /** To a point of `l`'s box (fractions of its size), then a click. */
  async click(l: Locator, fx = 0.5, fy = 0.5, ms = 700) {
    await l.waitFor({ timeout: 20_000 });
    const b = (await l.boundingBox())!;
    await this.to(b.x + b.width * fx, b.y + b.height * fy, ms);
    await this.page.waitForTimeout(180);
    await this.page.mouse.down();
    await this.page.waitForTimeout(90);
    await this.page.mouse.up();
  }
}

/** A phone's bezel around a `w`×`h` screen, as a transparent PNG, drawn by
 * the browser: ./encode.sh lays it over the phone's frames. */
export async function bezel(page: Page, w: number, h: number, path: string) {
  const pad = 14;
  const margin = 40;
  await page.setViewportSize({ width: w + 2 * (pad + margin), height: h + 2 * (pad + margin) });
  await page.setContent(
    `<html><body style="margin:0;background:transparent">
<div style="position:absolute;left:${margin}px;top:${margin}px;width:${w}px;height:${h}px;border:${pad}px solid #0b0d0e;border-radius:${pad + 30}px;box-shadow:0 0 0 2px #3a3f44,0 24px 60px rgba(0,0,0,.6)">
<div style="position:absolute;left:50%;top:10px;width:14px;height:14px;margin-left:-7px;border-radius:50%;background:#0b0d0e"></div></div></body></html>`,
  );
  await page.screenshot({ path, omitBackground: true });
  return { pad, margin };
}
