// The one place that knows about xterm.js, so the renderer can be swapped
// (ghostty-web) without touching the rest of the client.

import { Terminal, type IDecoration, type IMarker, type ITheme } from "@xterm/xterm";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import "@xterm/xterm/css/xterm.css";
import { onAppearance, palette, TERMINAL_FONT, terminalTheme } from "../shared/appearance";
import { PHONE } from "../shared/ui/phone";
import type { Chip } from "./upload";

export const FONT_FAMILY = TERMINAL_FONT;
export const FONT_SIZE = 14;
/** The palette's theme; on a phone (`PHONE`) the overview ruler's edge is
 * the background, as its 1px line read as a stray scrollbar there
 * (Arugula #1620). */
function themeHere(): ITheme {
  const t = terminalTheme();
  return typeof matchMedia === "function" && matchMedia(PHONE).matches ? { ...t, overviewRulerBorder: t.background } : t;
}

/** Rows of scrollback a pane keeps; snapshots bring no more than this. */
export const SCROLLBACK = 10000;
/** About what xterm parses between chances for the page to draw. */
const WRITE_PIECE = 64 * 1024;
const enc = new TextEncoder();
const NOTHING = new Uint8Array(0);

/** Touch-first devices draw with the DOM renderer: xterm's WebGL renderer
 * drew nothing at all in Chrome's phone emulation (fractional pixel ratio),
 * and a phone shows one pane at a time, so the speed isn't needed. */
let WEBGL = !matchMedia("(pointer: coarse)").matches;

/** Terminals drawing with WebGL at once (#1049). Browsers keep about 16
 * contexts a page and lose the oldest past that, whoever it belongs to;
 * past this many, the one used longest ago draws with the DOM renderer
 * instead, leaving room for the swarm's city and a page's others. */
export const MAX_WEBGL = 12;
/** The terminals with a WebGL renderer, the one used longest ago first. */
const withWebgl = new Set<TerminalView>();

/** A finished command, from the shell integration's OSC 133/633 marks. */
export interface CommandMark {
  text: string;
  exit: number | null;
  /** First line of its output. */
  start: IMarker;
  /** The line after its output (the next prompt). */
  end: IMarker;
  deco?: IDecoration;
}

const ANSI_NAMES = [
  "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
  "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightMagenta", "brightCyan", "brightWhite",
] as const;

// Ghostty's default palette (src/terminal/color.zig), which the daemon's
// terminal starts with: its sixteen, then xterm's cube and grays.
const GHOSTTY_16 = [
  "#1d1f21", "#cc6666", "#b5bd68", "#f0c674", "#81a2be", "#b294bb", "#8abeb7", "#c5c8c6",
  "#666666", "#d54e53", "#b9ca4a", "#e7c547", "#7aa6da", "#c397d8", "#70c0b1", "#eaeaea",
];
const hex2 = (n: number) => n.toString(16).padStart(2, "0");
function ghosttyDefault(i: number): string {
  if (i < 16) return GHOSTTY_16[i];
  if (i >= 232) return `#${hex2((i - 232) * 10 + 8).repeat(3)}`;
  const level = (v: number) => (v ? v * 40 + 55 : 0);
  const n = i - 16;
  return `#${hex2(level(Math.floor(n / 36)))}${hex2(level(Math.floor(n / 6) % 6))}${hex2(level(n % 6))}`;
}

/** An X11 color spec (`rgb:r/g/b`, 1 to 4 hex digits each) or `#rrggbb`,
 * as `#rrggbb`; null for anything else (a color name). */
function parseColor(spec: string): string | null {
  const m = /^rgb:([0-9a-f]{1,4})\/([0-9a-f]{1,4})\/([0-9a-f]{1,4})$/i.exec(spec);
  if (m) return `#${m.slice(1, 4).map((c) => hex2(Math.round((parseInt(c, 16) / (16 ** c.length - 1)) * 255))).join("")}`;
  return /^#[0-9a-f]{6}$/i.test(spec) ? spec.toLowerCase() : null;
}

/** VS Code's OSC 633;E escaping: `\\` and `\xHH`. */
function unescape633(s: string): string {
  return s.replace(/\\(\\|x([0-9a-fA-F]{2}))/g, (_, all: string, hex?: string) =>
    hex ? String.fromCharCode(parseInt(hex, 16)) : all,
  );
}

/** A screen's kitty keyboard flags (`CSI > u` push, `CSI < u` pop,
 * `CSI = u` set), kept as Ghostty keeps them (src/terminal/kitty/key.zig):
 * eight entries in a ring, a push past the top evicting the oldest, a pop
 * of eight or more clearing it. */
class KittyFlags {
  private flags = new Array<number>(8).fill(0);
  private idx = 0;
  get current(): number {
    return this.flags[this.idx];
  }
  push(f: number) {
    this.idx = (this.idx + 1) & 7;
    this.flags[this.idx] = f;
  }
  pop(n: number) {
    if (n >= 8) return this.clear();
    for (let i = 0; i < n; i++) {
      this.flags[this.idx] = 0;
      this.idx = (this.idx + 7) & 7;
    }
  }
  set(f: number, mode: number) {
    const cur = this.flags[this.idx];
    if (mode === 1) this.flags[this.idx] = f;
    else if (mode === 2) this.flags[this.idx] = cur | f;
    else if (mode === 3) this.flags[this.idx] = cur & ~f;
  }
  clear() {
    this.flags.fill(0);
    this.idx = 0;
  }
}

/** A kitty keyboard flags parameter (five bits), or null if it isn't one. */
function kittyParam(p: number | number[] | undefined): number | null {
  if (p === undefined) return 0;
  return typeof p === "number" && p < 32 ? p : null;
}

export class TerminalView {
  readonly host: HTMLDivElement;
  private term: Terminal;
  private visible = false;
  private webgl: { addon: WebglAddon; gl: WebGL2RenderingContext | null } | undefined;
  readonly marks: CommandMark[] = [];
  private pendingText = "";
  private pending: { text: string; start: IMarker } | null = null;
  private markMenu: ((mark: CommandMark, e: MouseEvent) => void) | undefined;
  private markCb: (() => void) | undefined;
  private offAppearance: () => void;
  /** Palette colors programs set (OSC 4), by index. */
  private custom = new Map<number, string>();
  private paletteDue = false;
  /** Kitty keyboard flags of the primary and alternate screens, which keep
   * separate stacks; the stream (and a snapshot, as `CSI = u`) sets them. */
  private kitty = { normal: new KittyFlags(), alternate: new KittyFlags() };
  /** The next focus report is xterm.js answering `CSI ? 1004 h` (#909). */
  private focusEcho = false;

  /** `link`: a link clicked in the terminal, before the browser opens it;
   * true if it was handled (M36: a pull request opens as a block). */
  constructor(link?: (uri: string, e: MouseEvent) => boolean) {
    this.host = document.createElement("div");
    this.host.className = "term-host";
    this.term = new Terminal({
      theme: themeHere(),
      // Programs can mix explicit backgrounds with palette/default text.
      // Keep those cells readable when this device switches light/dark.
      minimumContrastRatio: 4.5,
      fontFamily: FONT_FAMILY,
      fontSize: FONT_SIZE,
      // No blinking for someone who asked for less motion (M113).
      cursorBlink: !(typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches),
      scrollback: SCROLLBACK,
      allowProposedApi: true,
      macOptionIsMeta: true,
      overviewRuler: { width: 8 },
    });
    this.term.loadAddon(new Unicode11Addon());
    this.term.unicode.activeVersion = "11";
    this.term.loadAddon(
      new WebLinksAddon((e, uri) => {
        if (link?.(uri, e)) return;
        window.open(uri, "_blank", "noopener");
      }),
    );
    this.swallowQueries();
    this.watchCommands();
    this.term.attachCustomKeyEventHandler((e) => this.keys(e));
    this.takeFiles();
    this.term.open(this.host);
    // Whoever focuses it (a click puts focus in the textarea itself, and the
    // shell then leaves it there, #472), it's the one in use.
    this.term.textarea?.addEventListener("focus", () => this.touchWebgl());
    this.mirrorTextarea();
    this.touchScroll();
    this.offAppearance = onAppearance(() => {
      this.applyTheme();
      for (const m of this.marks) this.decorate(m);
    });
  }

  /** A phone keyboard (Gboard) edits xterm.js's hidden textarea anywhere,
   * not just at its end: a tapped suggestion replaces a word. xterm.js
   * diffs the textarea as if text were only added at the end, so it sends
   * the whole textarea again (xtermjs/xterm.js#3600), and it reads the
   * textarea before Gboard's edit lands, so keys go missing. After the
   * IME's keys (keyCode 229), outside a composition, take that input over:
   * keep what the terminal was sent, and on each change erase back to where
   * it differs and type the rest, so the line matches the textarea. Other
   * keys, and compositions (CJK), stay with xterm.js. */
  private mirrorTextarea() {
    const ta = this.term.textarea;
    if (!ta) return;
    let sent = ta.value;
    let composing = false;
    let ime = false;
    const resync = () => queueMicrotask(() => (sent = ta.value));
    // Capture on the host runs before xterm.js's listeners on the textarea.
    this.host.addEventListener(
      "keydown",
      (e) => {
        if (e.target !== ta || composing || e.isComposing) return;
        ime = e.keyCode === 229;
        if (ime) e.stopImmediatePropagation();
      },
      true,
    );
    this.host.addEventListener(
      "input",
      (e) => {
        if (e.target !== ta || composing || (e as InputEvent).isComposing) return;
        // A key xterm.js sent itself typed this.
        if (!ime) return resync();
        e.stopImmediatePropagation();
        if (ta.value === sent) return;
        let same = 0;
        while (same < sent.length && same < ta.value.length && sent[same] === ta.value[same]) same++;
        // Don't split a surrogate pair.
        if (same > 0 && /[\uD800-\uDBFF]/.test(sent[same - 1])) same--;
        const erase = [...sent.slice(same)].length;
        const data = "\x7f".repeat(erase) + ta.value.slice(same);
        sent = ta.value;
        this.term.input(data, true);
      },
      true,
    );
    this.host.addEventListener("compositionstart", () => (composing = true), true);
    this.host.addEventListener("compositionend", () => (composing = false), true);
    // xterm.js empties the textarea on Enter, Ctrl+C and blur, and sends
    // compositions itself: start again from what's there.
    this.term.onData(resync);
    ta.addEventListener("focus", resync);
    ta.addEventListener("blur", resync);
  }

  /** xterm.js 6 scrolls on the wheel only (its viewport is VS Code's
   * scrollable element, which ignores touch), so a swipe does nothing.
   * Turn vertical swipes into scrolling: the scrollback directly, or wheel
   * events when a program wants them (mouse reports, alt-screen arrows).
   * A tap stays a tap, so it still focuses and brings up the keyboard. */
  private touchScroll() {
    const SLOP = 8; // px before a touch counts as a swipe
    let lastY = 0;
    let startY = 0;
    let x = 0;
    let acc = 0; // px not yet scrolled, under one row
    let swiping = false;
    let velocity = 0; // px per ms, for the fling
    let lastT = 0;
    let fling = 0;

    const scrollPx = (dy: number) => {
      const row = this.cellSize()?.height;
      if (!row) return;
      acc += dy;
      const lines = Math.trunc(acc / row);
      if (!lines) return;
      acc -= lines * row;
      // Finger down shows older lines: scroll up.
      if (this.term.buffer.active.type === "normal" && !this.mouseTracking) {
        this.term.scrollLines(-lines);
        return;
      }
      const screen = this.host.querySelector(".xterm-screen");
      screen?.dispatchEvent(
        new WheelEvent("wheel", {
          deltaY: -lines,
          deltaMode: WheelEvent.DOM_DELTA_LINE,
          clientX: x,
          clientY: lastY,
          bubbles: true,
          cancelable: true,
        }),
      );
    };

    this.host.addEventListener(
      "touchstart",
      (e) => {
        cancelAnimationFrame(fling);
        const t = e.touches[0];
        startY = lastY = t.clientY;
        x = t.clientX;
        acc = 0;
        velocity = 0;
        lastT = e.timeStamp;
        swiping = false;
      },
      { passive: true },
    );
    this.host.addEventListener(
      "touchmove",
      (e) => {
        const t = e.touches[0];
        if (!swiping && Math.abs(t.clientY - startY) < SLOP) return;
        swiping = true;
        e.preventDefault();
        const dy = t.clientY - lastY;
        const dt = Math.max(1, e.timeStamp - lastT);
        velocity = 0.8 * (dy / dt) + 0.2 * velocity;
        lastY = t.clientY;
        lastT = e.timeStamp;
        scrollPx(dy);
      },
      { passive: false },
    );
    this.host.addEventListener("touchend", () => {
      if (!swiping) return;
      let prev = performance.now();
      const step = (now: number) => {
        const dt = now - prev;
        prev = now;
        velocity *= Math.pow(0.995, dt);
        if (Math.abs(velocity) < 0.05) return;
        scrollPx(velocity * dt);
        fling = requestAnimationFrame(step);
      };
      fling = requestAnimationFrame(step);
    });
  }

  /** The daemon's terminal answers queries (device attributes, cursor
   * position, colors) so programs get exactly one reply, attached or not.
   * Stop xterm.js from answering too. */
  private swallowQueries() {
    const p = this.term.parser;
    const yes = () => true;
    p.registerCsiHandler({ final: "c" }, yes); // DA1
    p.registerCsiHandler({ prefix: ">", final: "c" }, yes); // DA2
    p.registerCsiHandler({ prefix: "=", final: "c" }, yes); // DA3
    p.registerCsiHandler({ final: "n" }, yes); // DSR
    p.registerCsiHandler({ prefix: "?", final: "n" }, yes); // DEC DSR
    p.registerCsiHandler({ prefix: ">", final: "q" }, yes); // XTVERSION
    p.registerCsiHandler({ intermediates: "$", final: "p" }, yes); // DECRQM
    p.registerCsiHandler({ prefix: "?", intermediates: "$", final: "p" }, yes);
    p.registerCsiHandler({ prefix: "?", final: "u" }, yes); // kitty keyboard query
    p.registerDcsHandler({ intermediates: "$", final: "q" }, yes); // DECRQSS
    for (const osc of [10, 11, 12]) {
      // Color queries contain "?"; setting colors still goes through.
      p.registerOscHandler(osc, (data) => data.includes("?"));
    }
    // Turning focus reporting on (`CSI ? 1004 h`) makes xterm.js report its
    // focus at once. Drawing a pane's snapshot or history does that, so
    // every client that attached sent the program a focus-out nobody made
    // (#909). Keep the mode, drop that one report; real focus changes
    // still go through.
    p.registerCsiHandler({ prefix: "?", final: "h" }, (params) => {
      if (params.includes(1004)) this.focusEcho = true;
      return false;
    });
    this.followPalette();
    this.followKittyKeys();
  }

  /** Follow the program's kitty keyboard flags (#412), which say how
   * Ctrl+Enter and Shift+Enter are sent. xterm.js ignores these sequences, so taking them
   * changes nothing it draws. */
  private followKittyKeys() {
    const p = this.term.parser;
    const stack = () => this.kitty[this.term.buffer.active.type];
    p.registerCsiHandler({ prefix: ">", final: "u" }, (params) => {
      const f = params.length <= 1 ? kittyParam(params[0]) : null;
      if (f !== null) stack().push(f);
      return true;
    });
    p.registerCsiHandler({ prefix: "<", final: "u" }, (params) => {
      // xterm.js reads a missing parameter as 0; the default is 1.
      const n = params.length === 1 && typeof params[0] === "number" ? params[0] : 1;
      stack().pop(n || 1);
      return true;
    });
    p.registerCsiHandler({ prefix: "=", final: "u" }, (params) => {
      const f = kittyParam(params[0]);
      const mode = params.length >= 2 && typeof params[1] === "number" ? params[1] : 1;
      if (f !== null) stack().set(f, mode);
      return true;
    });
    // RIS clears both screens; xterm.js still does its own reset.
    p.registerEscHandler({ final: "c" }, () => {
      this.clearKitty();
      return false;
    });
  }

  private clearKitty() {
    this.kitty.normal.clear();
    this.kitty.alternate.clear();
  }

  /** The active screen's kitty keyboard flags; 0 when the protocol is off. */
  get kittyFlags(): number {
    return this.kitty[this.term.buffer.active.type].current;
  }

  /** The palette is this device's (appearance.ts), but the daemon's
   * snapshot sets all 256 colors (OSC 4), mostly to Ghostty's defaults,
   * which would hide it. A color that is Ghostty's default is dropped;
   * one a program set is kept, over whichever palette is picked. */
  private followPalette() {
    const p = this.term.parser;
    p.registerOscHandler(4, (data) => {
      const parts = data.split(";");
      if (parts.length % 2) return true;
      let changed = false;
      for (let i = 0; i < parts.length; i += 2) {
        const index = Number(parts[i]);
        const spec = parts[i + 1];
        if (spec === "?" || !Number.isInteger(index) || index < 0 || index > 255) continue;
        const color = parseColor(spec);
        if (!color) continue;
        if (color === ghosttyDefault(index)) changed = this.custom.delete(index) || changed;
        else if (this.custom.get(index) !== color) {
          this.custom.set(index, color);
          changed = true;
        }
      }
      if (changed) this.paletteChanged();
      return true;
    });
    p.registerOscHandler(104, (data) => {
      const before = this.custom.size;
      if (!data) this.custom.clear();
      else for (const i of data.split(";")) this.custom.delete(Number(i));
      if (this.custom.size !== before) this.paletteChanged();
      return true;
    });
  }

  /** Once for all the colors in what's being parsed: setting a theme takes
   * a fraction of a millisecond, and a snapshot brings 256 colors. */
  private paletteChanged() {
    if (this.paletteDue) return;
    this.paletteDue = true;
    queueMicrotask(() => {
      this.paletteDue = false;
      this.applyTheme();
    });
  }

  private applyTheme() {
    const t: ITheme = { ...themeHere() };
    const extended: string[] = [];
    for (const [i, c] of this.custom) {
      if (i < 16) (t as Record<string, unknown>)[ANSI_NAMES[i]] = c;
      else extended[i - 16] = c;
    }
    if (extended.length) t.extendedAnsi = Array.from({ length: extended.length }, (_, i) => extended[i] ?? ghosttyDefault(i + 16));
    this.term.options.theme = t;
  }

  /** Follow the shell integration: where each command's output starts and
   * ends, and how it exited. Marks live in this browser's terminal; a
   * snapshot (reconnecting, a new window) starts without them. */
  private watchCommands() {
    const p = this.term.parser;
    p.registerOscHandler(633, (data) => {
      if (data.startsWith("E;")) this.pendingText = unescape633(data.slice(2).split(";")[0]);
      return false;
    });
    p.registerOscHandler(133, (data) => {
      const [kind, arg] = data.split(";");
      if (kind === "C") {
        const start = this.term.registerMarker(0);
        if (start) this.pending = { text: this.pendingText, start };
        this.pendingText = "";
      } else if (kind === "D" && this.pending) {
        const end = this.term.registerMarker(0);
        const exit = arg !== undefined && arg !== "" ? Number(arg) : null;
        if (end) this.addMark({ ...this.pending, exit, end });
        this.pending = null;
      }
      return false;
    });
  }

  private addMark(mark: CommandMark) {
    if (!this.decorate(mark)) return;
    mark.start.onDispose(() => {
      const i = this.marks.indexOf(mark);
      if (i >= 0) this.marks.splice(i, 1);
    });
    this.marks.push(mark);
    this.markCb?.();
  }

  /** A mark's stripe, and its tick on the scrollbar's ruler in the
   * palette's ok or danger (UI audit #152: Mocha's before). The ruler's
   * color is fixed when it's made, so a new palette makes them again. */
  private decorate(mark: CommandMark): boolean {
    mark.deco?.dispose();
    const rows = Math.max(1, mark.end.line - mark.start.line);
    const failed = mark.exit !== null && mark.exit !== 0;
    const u = palette().ui;
    const deco = this.term.registerDecoration({
      marker: mark.start,
      x: 0,
      width: 1,
      height: rows,
      layer: "top",
      overviewRulerOptions: { color: failed ? u.danger : u.ok, position: "left" },
    });
    mark.deco = deco;
    if (!deco) return false;
    deco.onRender((el) => {
      el.classList.add("cmd-mark", failed ? "fail" : "ok");
      // A thin stripe at the left edge rather than covering the first cell.
      el.style.width = "3px";
      el.title = `${mark.text || "command"}${mark.exit !== null ? ` · exit ${mark.exit}` : ""}\nClick to select its output`;
      el.onclick = () => this.selectOutput(mark);
      el.oncontextmenu = (e) => {
        e.preventDefault();
        e.stopPropagation();
        this.markMenu?.(mark, e);
      };
    });
    return true;
  }

  selectOutput(mark: CommandMark) {
    if (mark.end.line > mark.start.line) this.term.selectLines(mark.start.line, mark.end.line - 1);
  }

  outputText(mark: CommandMark): string {
    const b = this.term.buffer.active;
    const lines: string[] = [];
    for (let i = mark.start.line; i < mark.end.line; i++) lines.push(b.getLine(i)?.translateToString(true) ?? "");
    return lines.join("\n");
  }

  selection(): string {
    return this.term.getSelection();
  }

  selectAll() {
    this.term.selectAll();
  }

  /** Text into the program as a paste (bracketed when it asked for that). */
  paste(text: string) {
    this.term.paste(text);
  }

  /** Empty the scrollback; the program's screen is its own. */
  clearScrollback() {
    this.term.clear();
  }

  /** M61: find text quoted from this terminal (the newest place its lines
   * appear), scroll to it and select it. False when it's no longer in the
   * scrollback. */
  reveal(text: string): boolean {
    const want = text.split("\n").map((l) => l.trimEnd());
    while (want.length && !want[want.length - 1]) want.pop();
    while (want.length && !want[0]) want.shift();
    if (!want.length) return false;
    const b = this.term.buffer.active;
    const line = (i: number) => b.getLine(i)?.translateToString(true).trimEnd() ?? "";
    for (let i = b.length - want.length; i >= 0; i--) {
      if (!line(i).includes(want[0])) continue;
      if (want.every((w, k) => k === 0 || line(i + k).includes(w))) {
        this.term.scrollToLine(Math.max(0, i - 2));
        this.term.selectLines(i, i + want.length - 1);
        return true;
      }
    }
    return false;
  }

  onMarkMenu(cb: (mark: CommandMark, e: MouseEvent) => void) {
    this.markMenu = cb;
  }

  /** A command finished and has its mark (the mark hint, shell/hints/marks). */
  onMark(cb: () => void) {
    this.markCb = cb;
  }

  /** The last command's mark menu, where right-clicking its mark opens it
   * (the mark hint's action); at the terminal's corner when it's scrolled
   * away. */
  openMarkMenu(): boolean {
    const mark = this.marks.at(-1);
    if (!mark || !this.markMenu) return false;
    const r = mark.deco?.element?.getBoundingClientRect();
    const h = this.host.getBoundingClientRect();
    const [x, y] = r?.height ? [r.right, r.top] : [h.left + 8, h.top + 8];
    this.markMenu(mark, new MouseEvent("contextmenu", { clientX: x, clientY: y }));
    return true;
  }

  private filesCb: ((files: File[]) => void) | undefined;
  private offeredCb: ((what: { text: string } | { files: true }) => void) | undefined;
  /** Text pasted in (before xterm sends it), or files dragged over it: what
   * the attach hint looks for (shell/hints/attach). */
  onOffered(cb: (what: { text: string } | { files: true }) => void) {
    this.offeredCb = cb;
  }

  /** Files pasted or dropped on the terminal (M70). */
  onFiles(cb: (files: File[]) => void) {
    this.filesCb = cb;
  }

  /** A paste or drop with files in it goes to `onFiles`. The listeners
   * capture on the host, so they run before xterm's paste handler, which
   * reads only the text and stops the event. */
  private takeFiles() {
    const take = (e: Event, files: FileList | undefined | null) => {
      if (!files?.length || !this.filesCb) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      this.filesCb([...files]);
    };
    this.host.addEventListener(
      "paste",
      (e) => {
        const text = e.clipboardData?.files.length ? "" : e.clipboardData?.getData("text/plain");
        if (text) this.offeredCb?.({ text });
        take(e, e.clipboardData?.files);
      },
      true,
    );
    this.host.addEventListener(
      "dragover",
      (e) => {
        if (!this.filesCb || !e.dataTransfer?.types.includes("Files")) return;
        e.preventDefault();
        this.offeredCb?.({ files: true });
      },
      true,
    );
    this.host.addEventListener("drop", (e) => take(e, e.dataTransfer?.files), true);
  }

  private chipEl: HTMLDivElement | undefined;
  private chipTimer: number | undefined;
  /** A note over the terminal's corner, with buttons (M70: an upload's
   * progress, then what became of it). */
  readonly chip: Chip = {
    show: (text, opts = {}) => {
      clearTimeout(this.chipTimer);
      if (!this.chipEl) {
        this.chipEl = document.createElement("div");
        this.chipEl.addEventListener("pointerdown", (e) => e.stopPropagation());
        this.host.append(this.chipEl);
      }
      const el = this.chipEl;
      el.className = opts.error ? "term-toast error" : "term-toast";
      el.dataset.chip = "";
      el.replaceChildren(Object.assign(document.createElement("span"), { textContent: text }));
      for (const a of opts.actions ?? []) {
        const b = Object.assign(document.createElement("button"), { textContent: a.label });
        b.addEventListener("click", () => a.run());
        el.append(b);
      }
      if (opts.actions?.length || opts.error) {
        const x = Object.assign(document.createElement("button"), { textContent: "×", title: "Dismiss" });
        x.className = "link";
        x.addEventListener("click", () => this.chip.hide());
        el.append(x);
      }
      if (opts.hideAfterMs) this.chipTimer = window.setTimeout(() => this.chip.hide(), opts.hideAfterMs);
    },
    hide: () => {
      clearTimeout(this.chipTimer);
      this.chipEl?.remove();
      this.chipEl = undefined;
    },
  };

  /** Ctrl+Shift+C copies the selection; Ctrl+Shift+V is left to the
   * browser's paste event, which xterm.js handles. While the program has the
   * kitty keyboard protocol on, Ctrl+Enter and Shift+Enter, which xterm.js
   * sends as CR, are `CSI 13;<mods>u` (#412, #806): Ctrl+Enter `CSI 13;5u`,
   * Shift+Enter `CSI 13;2u`, with the other modifiers added in. With it off,
   * Ctrl+Enter is CR and Shift+Enter ESC CR (Alt+Enter, a new line in Claude
   * Code and line editors, #334). The keypress is stopped too, or it would
   * send CR as well. Every other key is xterm.js's legacy encoding, which
   * programs in kitty mode still read. */
  private keys(e: KeyboardEvent): boolean {
    const chord = e.ctrlKey || e.shiftKey;
    if (e.key === "Enter" && chord && !e.metaKey && !e.isComposing && this.kittyFlags) {
      const mods = 1 + (e.shiftKey ? 1 : 0) + (e.altKey ? 2 : 0) + (e.ctrlKey ? 4 : 0);
      if (e.type === "keydown") this.term.input(`\x1b[13;${mods}u`, true);
      return false;
    }
    if (e.key === "Enter" && e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey && !e.isComposing) {
      if (e.type === "keydown") this.term.input("\x1b\r", true);
      return false;
    }
    if (e.type !== "keydown" || !e.ctrlKey || !e.shiftKey) return true;
    if (e.code === "KeyC") {
      const text = this.term.getSelection();
      if (text) void navigator.clipboard?.writeText(text);
      return false;
    }
    if (e.code === "KeyV") return false;
    return true;
  }

  /** WebGL only while on screen: hidden panes use the DOM renderer and
   * give their context back, and only the MAX_WEBGL used last have one. */
  setVisible(visible: boolean) {
    this.visible = visible;
    if (visible && !this.webgl && WEBGL) {
      this.loadWebgl();
      this.term.refresh(0, this.term.rows - 1);
    } else if (!visible && this.webgl) {
      this.dropWebgl();
    } else if (visible) {
      this.touchWebgl();
    }
  }

  private loadWebgl() {
    // Room first: the oldest is lost when a page has too many.
    for (const v of withWebgl) {
      if (withWebgl.size < MAX_WEBGL) break;
      v.dropWebgl();
    }
    const screen = this.host.querySelector(".xterm-screen");
    const before = new Set(screen?.querySelectorAll("canvas"));
    try {
      const addon = new WebglAddon();
      this.term.loadAddon(addon);
      // Its own canvas, not the link layer's (a 2D canvas it adds first),
      // to give the context back the moment it's dropped: a context the
      // page no longer uses still counts until it's collected.
      const canvas = [...(screen?.querySelectorAll("canvas") ?? [])].find(
        (c) => !before.has(c) && !c.className.includes("-layer"),
      );
      const gl = (canvas?.getContext("webgl2") as WebGL2RenderingContext | null | undefined) ?? null;
      this.webgl = { addon, gl };
      withWebgl.add(this);
      // Lost anyway (the GPU process restarted, another page's contexts):
      // draw with the DOM renderer now, not after the addon waits 3 s for
      // a restore with a blank pane.
      canvas?.addEventListener("webglcontextlost", () => this.webgl?.addon === addon && this.dropWebgl(), { once: true });
      addon.onContextLoss(() => this.webgl?.addon === addon && this.dropWebgl());
    } catch {
      // No WebGL: the DOM renderer still works, and nobody tries again.
      WEBGL = false;
    }
  }

  /** Used now: the last to lose WebGL to another terminal, and given it
   * back if it lost it while on screen. */
  private touchWebgl() {
    if (!this.webgl) {
      if (this.visible && WEBGL) this.loadWebgl();
      return;
    }
    withWebgl.delete(this);
    withWebgl.add(this);
  }

  /** Whether this terminal draws with WebGL, for tests. */
  get webglOn(): boolean {
    return !!this.webgl;
  }

  /** Back to the DOM renderer, which draws the same buffer at the same
   * size, and the context given back. */
  private dropWebgl() {
    const webgl = this.webgl;
    if (!webgl) return;
    this.webgl = undefined;
    withWebgl.delete(this);
    webgl.addon.dispose();
    webgl.gl?.getExtension("WEBGL_lose_context")?.loseContext();
    this.term.refresh(0, this.term.rows - 1);
  }

  /** The size it was last given, until it takes it (see `resize`). */
  private size: { cols: number; rows: number } | null = null;

  get cols() {
    return this.size?.cols ?? this.term.cols;
  }
  get rows() {
    return this.size?.rows ?? this.term.rows;
  }

  /** Pixel size of one cell, once rendered. */
  cellSize(): { width: number; height: number } | undefined {
    const screen = this.host.querySelector<HTMLElement>(".xterm-screen");
    if (!screen || !screen.offsetWidth) return undefined;
    return { width: screen.offsetWidth / this.term.cols, height: screen.offsetHeight / this.term.rows };
  }

  /** Whether arrow keys should send application sequences (DECCKM). */
  get appCursor(): boolean {
    return this.term.modes.applicationCursorKeysMode;
  }

  /** Whether the program asked for mouse reports (then clicks and drags
   * belong to it; a right-click only with Shift). */
  get mouseTracking(): boolean {
    return this.term.modes.mouseTrackingMode !== "none";
  }

  /** Writes xterm.js hasn't parsed yet. */
  private unparsed = 0;

  /** Resize now, or, with writes not yet parsed, once they are. xterm.js
   * resizes at once but parses writes later, so a snapshot made at the
   * old size, or output the program wrote before the new one, was drawn
   * at the new size: on a phone taking a pane's size just after
   * attaching, its cursor moves and repaints landed mid-scrollback
   * (Arugula #1721). */
  resize(cols: number, rows: number) {
    if (cols <= 0 || rows <= 0 || (cols === this.cols && rows === this.rows)) return;
    if (!this.unparsed) {
      this.term.resize(cols, rows);
      return;
    }
    const size = { cols, rows };
    this.size = size;
    this.write(NOTHING, () => {
      if (cols !== this.term.cols || rows !== this.term.rows) this.term.resize(cols, rows);
      if (this.size === size) this.size = null;
    });
  }

  write(data: Uint8Array, done?: () => void) {
    this.unparsed++;
    this.term.write(data, () => {
      this.unparsed--;
      done?.();
    });
  }

  /** A long write in pieces. xterm yields to the page between writes, never
   * inside one, and it takes split escapes and UTF-8 as they come. */
  writeInPieces(data: Uint8Array, done?: () => void) {
    let at = 0;
    for (; data.length - at > WRITE_PIECE; at += WRITE_PIECE) this.write(data.subarray(at, at + WRITE_PIECE));
    this.write(data.subarray(at), done);
  }

  /** Before a snapshot of the screen alone, after falling behind: keep the
   * scrollback, push the screen into it under a rule marking what was
   * skipped, and start the screen and modes over. */
  skipGap() {
    const rows = this.term.rows;
    this.write(
      enc.encode(
        // A full-screen app's screen isn't history; leave it.
        "\x1b[?1049l\x1b[0m" +
          `\x1b[${rows};1H\r\n\x1b[2m── output skipped here; arugula tail has it ──\x1b[0m` +
          "\r\n".repeat(rows) +
          // Soft reset, plus the input modes it leaves alone.
          "\x1b[!p\x1b[?7h\x1b[?1l\x1b[?66l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?1004l\x1b[?2004l" +
          "\x1b]104\x1b\\\x1b[H\x1b[2J",
      ),
      // Once what came before is parsed, which may have set flags.
      () => this.clearKitty(),
    );
    this.pending = null;
  }

  /** Clear everything (screen, scrollback, modes) before a snapshot. */
  reset() {
    this.term.reset();
    this.clearKitty();
    for (const m of this.marks.splice(0)) m.deco?.dispose();
    this.pending = null;
  }

  focus() {
    this.touchWebgl();
    this.term.focus();
  }

  onInput(cb: (data: Uint8Array) => void) {
    this.term.onData((s) => {
      // xterm.js answers `CSI ? 1004 h` right after the handler above sees
      // it, before parsing goes on.
      const echo = this.focusEcho;
      this.focusEcho = false;
      if (echo && (s === "\x1b[I" || s === "\x1b[O")) return;
      cb(enc.encode(s));
    });
    // Mouse reports in X10 encoding arrive as raw bytes in a string.
    this.term.onBinary((s) => cb(Uint8Array.from(s, (c) => c.charCodeAt(0) & 0xff)));
  }

  onTitle(cb: (title: string) => void) {
    this.term.onTitleChange(cb);
  }

  onFocus(cb: () => void) {
    this.term.textarea?.addEventListener("focus", cb);
  }

  /** Text of the active buffer, for tests and debugging. */
  text(): string {
    const b = this.term.buffer.active;
    const lines: string[] = [];
    for (let i = 0; i < b.length; i++) lines.push(b.getLine(i)?.translateToString(true) ?? "");
    return lines.join("\n");
  }

  /** The visible screen only. */
  screen(): string {
    const b = this.term.buffer.active;
    const lines: string[] = [];
    for (let i = 0; i < this.term.rows; i++) lines.push(b.getLine(b.viewportY + i)?.translateToString(true) ?? "");
    return lines.join("\n");
  }

  dispose() {
    this.offAppearance();
    this.dropWebgl();
    this.term.dispose();
    this.host.remove();
  }
}
