// Inside the desktop app (crates/desktop, M46). The app's init script sets
// `window.__arugulaApp` ({ name, platform }) on every page it opens.
//
// - The client's bar is the window's titlebar: `html[data-desktop]` lets the
//   stylesheet leave room for macOS's window buttons, and on Linux (no
//   decorations) the bar carries its own (ui/window-buttons.tsx). When
//   AppKit shows its native tab bar, the app sets `html[data-native-tabs]`
//   and `--native-tabs` (its height), and the stylesheet moves the bar
//   below it (#323).
// - On macOS the app's menus take only the Mac's own keys (Cmd-Q, H,
//   Option-H, Shift-W) and Edit's, so Cmd-W, T, N and U reach the page: Cmd-W
//   closes the pane (not the window), Cmd-T opens a tab, Cmd-N a window, and
//   Cmd-U attaches files (as Claude's app does): the agent composer's 📎 when
//   one has focus or is the active pane, else the active terminal's
//   *Attach file…* (M70). They're in ui/keys.ts's table.

import type { ChatRoom } from "./proto.gen";
import { dockBadge } from "./chat/unread.ts";

/** `signedIn`: whether the app is signed in to the machine's control
 * (#1580); absent from apps before it. `platform`: "windows" since DK5
 * (#386), where WebView2 has passkeys; apps before it said "linux" there,
 * whose WebKitGTK window has none. `firstRunV2`: First run v2's switch is
 * on (Arugula #2448, `shared/first-run.ts`); absent while it's off.
 * `signIn`: this is First run v2's sign-in window, for that ticket
 * (Arugula #2449, crates/desktop/src/signin_window.rs); absent elsewhere. */
type AppInfo = {
  name?: string;
  platform?: "macos" | "linux" | "windows";
  signedIn?: boolean;
  firstRunV2?: boolean;
  signIn?: { ticket?: unknown };
};

export function desktopApp(): AppInfo | null {
  return (globalThis as { __arugulaApp?: AppInfo }).__arugulaApp ?? null;
}

/** First run v2's sign-in window (Arugula #2449): the app's sign-in ticket
 * it was opened for, or null in every other window and outside the app.
 * Control's page there signs in with GitHub at once, adds the machine it
 * signed in for and allows this ticket without asking. */
export function appSignInTicket(): string | null {
  const t = desktopApp()?.signIn?.ticket;
  return typeof t === "string" && /^[0-9a-f]{16,128}$/.test(t) ? t : null;
}

export function desktopPlatform(): "macos" | "linux" | "windows" | null {
  return desktopApp()?.platform ?? null;
}

/** The Tauri window this page is in, when the app lets the page move it. */
export function tauriWindow(): {
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  close(): Promise<void>;
} | null {
  const t = (globalThis as { __TAURI__?: { window?: { getCurrentWindow?: () => unknown } } }).__TAURI__;
  return (t?.window?.getCurrentWindow?.() as ReturnType<typeof tauriWindow>) ?? null;
}

/** The app's commands, when the page may call them (control's page may
 * call the app's notifications', crates/desktop/src/notices.rs). */
export function tauriInvoke(): (<T>(cmd: string, args?: Record<string, unknown>) => Promise<T>) | null {
  const t = (globalThis as { __TAURI__?: { core?: { invoke?: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T> } } }).__TAURI__;
  return desktopApp() && t?.core?.invoke ? t.core.invoke : null;
}

/** Arugula #1861: this machine's id in control, for control's page in the
 * app, when the app carries channels to its daemon
 * (crates/desktop/src/own_daemon.rs, shell/e2e/app-socket.ts): such a
 * channel is one of the machine's own windows, which remote input off
 * doesn't hold. Null outside the app, from an app before it, and when the
 * app can't. */
export async function ownDaemon(): Promise<{ id: string } | null> {
  const invoke = tauriInvoke();
  if (!invoke) return null;
  try {
    return (await invoke<{ id: string } | null>("own_daemon")) ?? null;
  } catch {
    return null;
  }
}

/** The app's answer once it named its machine (by the app's `invoke`): it
 * stays that machine's. */
const ownKnown = new WeakMap<object, Promise<{ id: string } | null>>();

/** Arugula #2400: whether machine `id` is the desktop app's own
 * (`ownDaemon`), for control's page and the platform page alike. Asked of
 * the app again until it names one, so a page that loaded before its
 * machine joined (sign-in) finds it at its next connect. False outside the
 * app, at once. */
export function ownMachine(id: string): Promise<boolean> {
  const app = tauriInvoke();
  if (!app) return Promise.resolve(false);
  let asking = ownKnown.get(app);
  if (!asking) ownKnown.set(app, (asking = ownDaemon()));
  return asking.then((o) => {
    if (!o && ownKnown.get(app) === asking) ownKnown.delete(app);
    return o?.id === id;
  });
}

/** Open `url` in the person's browser through the app (#364), and say
 * whether it did: false outside the app and when the app has no such command
 * (it rejects). It never opens the page's own window, and needs no click
 * gesture, so an address that arrives after a request can go too (#381). */
export async function openOutsideAsync(url: string): Promise<boolean> {
  const invoke = tauriInvoke();
  if (!invoke) return false;
  try {
    await invoke("open_outside", { url });
    return true;
  } catch {
    return false;
  }
}

/** Open `url` in the person's browser, from control's page or the platform
 * page in the app (#364): `window.open` keeps control's own pages in an app
 * window. Returns whether the app took it; false outside the app, for the
 * caller's own `window.open`. An app without the command rejects, and then
 * this opens it the old way. Call it in the click, for the gesture. */
export function openOutside(url: string): boolean {
  if (!tauriInvoke()) return false;
  void openOutsideAsync(url).then((ok) => ok || window.open(url, "_blank", "noopener"));
  return true;
}

/** A new window of the app, showing `pane` (or the same layout). */
export function openInNewWindow(pane?: number) {
  window.open(pane === undefined ? "/" : `/#pane=${pane}`, "_blank");
}

/** Mark the page for the stylesheet. */
export function setupDesktop() {
  const platform = desktopPlatform();
  if (platform) document.documentElement.dataset.desktop = platform;
}

/** Chat's unread on the desktop app's Dock badge (#498), from this page's
 * chat as it changes: a number for mentions and DMs, which the app adds to
 * the panes that need you, and a dot for unread alone. Nothing outside the
 * app, or before chat has said it's on. */
export function followChatBadge(store: { subscribe(fn: () => void): () => void; on: boolean | null; rooms: readonly ChatRoom[] }) {
  const invoke = tauriInvoke();
  if (!invoke) return;
  let last = "";
  const send = () => {
    const b = store.on ? dockBadge(store.rooms) : { count: 0, unread: false };
    const key = `${b.count} ${b.unread}`;
    if (key === last) return;
    last = key;
    invoke("chat_badge", b).catch(() => {
      // An older app without the command: no chat on its badge.
    });
  };
  store.subscribe(send);
  send();
}

/** What macOS says of the desktop app and the microphone (Arugula #2045,
 * crates/desktop/src/mic.rs): `denied` when it's off for Arugula in System
 * Settings. Null outside the app on macOS, and from an app before it. */
export async function macMicAccess(): Promise<"granted" | "denied" | "restricted" | "undetermined" | "unknown" | null> {
  const invoke = desktopPlatform() === "macos" ? tauriInvoke() : null;
  if (!invoke) return null;
  try {
    return await invoke("mic_access");
  } catch {
    return null;
  }
}

/** Open System Settings → Privacy & Security → Microphone, from the app
 * on macOS. */
export async function openMicSettings(): Promise<void> {
  await tauriInvoke()?.("mic_settings");
}

/** Whether the desktop app on macOS may record this Mac's screen for a
 * guided session (Arugula #2261, crates/desktop/src/screen.rs): `granted`,
 * or `denied` (never allowed, or off in System Settings: macOS doesn't say
 * which; starting asks the first time), and this Mac's machine id in
 * control when it's joined to it. Null outside the app on macOS, from an
 * app before it, and on a page without calls. */
export async function macScreenAccess(): Promise<{ access: "granted" | "denied"; machine: string | null } | null> {
  const invoke = desktopPlatform() === "macos" ? tauriInvoke() : null;
  if (!invoke) return null;
  try {
    const got = await invoke<{ access: string; machine?: string | null }>("screen_access");
    return got.access === "granted" || got.access === "denied" ? { access: got.access, machine: got.machine ?? null } : null;
  } catch {
    return null;
  }
}

/** Have the app record this Mac's screen for guided session `session`,
 * into Movies/Arugula. `already`: another window of the app started it,
 * and this page joined it. Rejects with `denied` when macOS hasn't let it
 * (the first time, macOS asks), and with the recorder's words when it
 * failed. */
export async function startScreenRecording(session: string): Promise<{ at: number; path: string; already: boolean }> {
  const invoke = tauriInvoke();
  if (!invoke) throw new Error("only the desktop app records the screen");
  return await invoke("screen_start", { session });
}

/** Stop guided session `session`'s recording, if the app is making it, and
 * wait for its file; `discard` removes it too. False when there was none. */
export async function stopScreenRecording(session: string, discard = false): Promise<boolean> {
  const invoke = tauriInvoke();
  if (!invoke) return false;
  try {
    return await invoke<boolean>("screen_stop", { session, discard });
  } catch {
    return false;
  }
}

/** Open System Settings → Privacy & Security → Screen & System Audio
 * Recording, from the app on macOS. */
export async function openScreenSettings(): Promise<void> {
  await tauriInvoke()?.("screen_settings");
}
