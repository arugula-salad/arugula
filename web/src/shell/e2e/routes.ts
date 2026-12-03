// The ways to a daemon reached through Arugula control, in the order an
// end-to-end channel tries them (client.ts's E2ELink): in the desktop app,
// its own machine through the app (Arugula #1861, app-socket.ts), then the
// directory's direct URLs, then control's relay.

import { APP_URL } from "./app-socket.ts";
import type { Route } from "./channel.ts";
import type { WakeSaid } from "./relaymux.ts";

/** `/e2e` at a direct URL (`https://box.….ts.net`). */
const e2eAt = (u: string) => `${u.replace(/^http/, "ws").replace(/\/$/, "")}/e2e`;

/** `own`: the daemon is the desktop app's own machine's. */
export function e2eRoutes(
  target: { direct: string[]; relay: string; mux?: string },
  own: boolean,
  wake = false,
  onWake?: (w: WakeSaid) => void,
): Route[] {
  return [
    ...(own ? [{ url: APP_URL, timeoutMs: 1500, app: true }] : []),
    ...target.direct.map((u) => ({ url: e2eAt(u), timeoutMs: 1500 })),
    { url: target.relay, timeoutMs: 10_000, mux: target.mux, wake, onWake },
    // A control without the shared socket: one of its own.
    ...(target.mux ? [{ url: target.relay, timeoutMs: 10_000, ifNoMux: true }] : []),
  ];
}

/** Whether the socket at `url` went straight to the daemon (through the
 * app, or a direct URL), not through control's relay. */
export function wentDirect(url: string, direct: string[]): boolean {
  return url === APP_URL || direct.map(e2eAt).some((w) => url.startsWith(w));
}
