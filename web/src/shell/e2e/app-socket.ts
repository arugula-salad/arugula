// Arugula #1861: a channel to the desktop app's own machine, carried by the
// app (crates/desktop/src/own_daemon.rs). An https page can't open
// `ws://127.0.0.1` in WebKit, and the window key the daemon wants stays in
// the app, so control's page hands the app its channel's frames (sealed
// end to end, as on any way) and the app sends them on to its daemon's
// `/e2e` on loopback. Only for control's page in the app.

import type { SocketLike } from "./relaymux.ts";

/** What a route through the app is called (`Route.url`, `E2ESocket.url`). */
export const APP_URL = "app:own/e2e";

type Core = {
  invoke<T>(cmd: string, args?: unknown, options?: { headers: Record<string, string> }): Promise<T>;
  Channel: new <T>() => { onmessage: (m: T) => void };
};

function core(): Core | null {
  const g = globalThis as { __arugulaApp?: unknown; __TAURI__?: { core?: Partial<Core> } };
  const c = g.__TAURI__?.core;
  return g.__arugulaApp && c?.invoke && c.Channel ? (c as Core) : null;
}

/** A frame from the app as bytes. Over Tauri's own IPC protocol it's an
 * ArrayBuffer; where the page's CSP keeps that protocol out (control's and
 * the platform page's `connect-src`), Tauri falls back to postMessage, and
 * a larger frame then arrives as an array of numbers (Arugula #2400). */
export function frameBytes(data: unknown): ArrayBuffer {
  if (data instanceof ArrayBuffer) return data;
  if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength).slice().buffer;
  if (Array.isArray(data)) return Uint8Array.from(data as number[]).buffer;
  throw new Error("the app sent a frame that isn't bytes");
}

/** A socket to this machine's daemon through the app. */
export class AppSocket implements SocketLike {
  binaryType = "arraybuffer";
  readonly url = APP_URL;
  readyState: number = WebSocket.CONNECTING;
  onmessage: ((e: { data: ArrayBuffer }) => void) | null = null;
  onclose: ((e?: { code: number; reason: string }) => void) | null = null;
  /** Why the app says it closed. */
  reason = "";
  private id: number | null = null;
  private seq = 0;

  private readonly c: Core;

  private constructor(c: Core) {
    this.c = c;
  }

  /** Opened, or why not within `timeoutMs`. */
  static open(timeoutMs: number): Promise<AppSocket> {
    const c = core();
    if (!c) return Promise.reject(new Error("not in the app"));
    const s = new AppSocket(c);
    return new Promise((res, rej) => {
      const t = setTimeout(() => {
        s.close();
        rej(new Error("timed out: the app's way to this machine"));
      }, timeoutMs);
      const events = new c.Channel<{ open?: boolean; closed?: string }>();
      const frames = new c.Channel<unknown>();
      events.onmessage = (e) => {
        if (e.open) {
          clearTimeout(t);
          s.readyState = WebSocket.OPEN;
          res(s);
        } else if (e.closed !== undefined) {
          clearTimeout(t);
          s.reason = e.closed;
          if (s.readyState === WebSocket.CONNECTING) rej(new Error(`couldn't connect: ${e.closed}`));
          s.ended();
        }
      };
      frames.onmessage = (data) => {
        let bytes: ArrayBuffer;
        try {
          bytes = frameBytes(data);
        } catch (e) {
          s.reason = String(e);
          return s.close();
        }
        s.onmessage?.({ data: bytes });
      };
      c.invoke<number>("own_open", { events, frames }).then(
        (id) => {
          s.id = id;
          // Closed while the app was opening it.
          if (s.readyState === WebSocket.CLOSED) void c.invoke("own_close", { id }).catch(() => {});
        },
        (e: unknown) => {
          clearTimeout(t);
          rej(new Error(`couldn't connect: ${String(e)}`));
          s.ended();
        },
      );
    });
  }

  /** In order: the app puts them back in it (`seq`), as calls may cross. */
  send(data: Uint8Array) {
    if (this.readyState !== WebSocket.OPEN || this.id === null) return;
    const headers = { "x-own-id": String(this.id), "x-own-seq": String(this.seq++) };
    this.c.invoke("own_send", data, { headers }).catch((e: unknown) => {
      this.reason = `sending: ${String(e)}`;
      this.close();
    });
  }

  close() {
    if (this.readyState === WebSocket.CLOSED) return;
    if (this.id !== null) void this.c.invoke("own_close", { id: this.id }).catch(() => {});
    this.ended();
  }

  private ended() {
    if (this.readyState === WebSocket.CLOSED) return;
    this.readyState = WebSocket.CLOSED;
    this.onclose?.({ code: 1000, reason: this.reason });
  }
}
