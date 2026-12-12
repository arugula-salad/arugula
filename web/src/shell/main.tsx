// First: this daemon's page key on the page's own requests (local-key.ts).
import { startPageKey } from "./local-key";
import { AgentDialogLayer, startAgent } from "./ui/agent-dialog";
import { ClaudeSignInLayer, signInWithClaude } from "./ui/claude-signin";
import { FeedbackLayer } from "../shared/ui/feedback";
import { chat } from "../shared/chat-store";
import { shellPlatformApi } from "./platform-api";
import { platformOrigin, setPlatformOrigin } from "./platform-links";
import { platformPath } from "./fragments";
import { POP_HASH } from "./ui/panes/pop-out";
import { PlatformApiContext } from "../shared/platform-api";
// Arugula web client: tabs and splits of terminals owned by the daemon.

import { OPS, opPath } from "./ops";
import { lendFrom } from "./hand";
import { type TeamPins, type TeamPinsRequest } from "../shared/proto";
import { render } from "preact";
import "../shared/style.css";
import "../shared/frame.css";
import "./shell-chrome.css";
import "./pane-chrome.css";
import "./interaction-chrome.css";
import "./block-chrome.css";
import "./phone-sheet.css";
import "./phone-machines.css";
import "../shared/ui/settings-section.css";
// A switch, one look on every page and in every dialog (#1099).
import "../shared/switch.css";
import "./settings-page.css";
// Every input, select and textarea (#1097), at no specificity.
import "../shared/fields.css";
// The one button set (UI audit #158), last: what it draws, it draws everywhere.
import "../shared/buttons.css";
import { apply as applyAppearance } from "../shared/appearance";
import { watchKeyboard } from "../shared/ui/keyboard";
import { AppearanceLayer } from "../shared/ui/appearance";
import { Client } from "./client";
import { directory } from "./hosts";
import { followSource, Machines } from "./machines";
import { appAddress, type PagesFlag } from "./app-redirect";
import { Connecting, MachineView, OldLinkLanding } from "./views";
import { openTeamChat } from "./blocks";
import { measureCell } from "./ui/cells";
import { currentSubscription, desktopPush, enableControlPush, registerWorker, setPushBackend, subscriptionParts } from "./push";
import { LinkEnded, setReadOnlyLink, waitForLinkOpen } from "./ui/link-note";
import { setProtoOrigin } from "../shared/ui/prototype-frame";
import "../shared/ui/prototype-storage";
import { ControlSession, detectControl, restoreInvite, showMoving } from "./control";
import { useControl } from "./trust/common";
import { ControlGate } from "./trust/gate";
import { NoMachines } from "./trust/machines";
import { accountItems, ControlOverlay, controlMenuItems } from "./trust/overlay";
import { setHostMenuExtras } from "./ui/hosts";
import { setControlSession } from "./ui/people";
import { unhex } from "./e2e/cert.ts";
import { useSubscribe } from "../shared/ui/hooks";
import { setAccount } from "./ui/app-bar";
import { followChatBadge, setupDesktop, tauriInvoke } from "../shared/desktop";
import { installKeys } from "./ui/keys";
import { KeysSheetLayer } from "../shared/kit/frame/keys-sheet";
import { GoToLayer } from "../shared/kit/frame/goto";
import { openDeveloper } from "./ui/developer";
import { openGettingStarted, type Section } from "./ui/welcome";
import { accountBackend, localBackend, setSeenBackend } from "../shared/seen";
import { askAccount, followMachine, machineTelemetryChanged, MachineTelemetryLayer } from "./ui/machine-telemetry";
import { watchWork } from "./ui/work-ran";

// Served by Arugula control (M17), not a daemon: sign in, enroll this
// browser, and reach daemons through end-to-end channels. A read-only link
// (M19, `#link=…`) needs no account: its key is in the fragment.
// This device's palette and finish, before anything draws.
applyAppearance();
watchKeyboard();
// UI audit #149: a link made since says when it ends, after the key.
const linkMatch = /^#link=([0-9a-f]+)\.([0-9a-f]{64})\.([0-9a-f]{64})\.([0-9a-f]{64})(?:\.(\d+))?$/.exec(location.hash);
// A read-only link says what it is and waits to be opened: nothing is
// fetched and no key is read until someone clicks, here, in a focused window.
const linkEnds = linkMatch?.[5] ? Number(linkMatch[5]) : null;
if (linkMatch) await waitForLinkOpen(document.getElementById("root")!, linkEnds);
await startPageKey();
const info = await detectControl();
// Back from signing in with a presigned invite's link (kept off control).
if (info) restoreInvite();
if (info) showMoving(info);
// M153: chat is on the platform page, when control has one.
setPlatformOrigin(info?.platform);
// #506: `script-src 'self'` stops a srcdoc frame's scripts, so a Doc's
// prototype loads from control's proto origin (or says there is none), or on a
// page a daemon serves, from the daemon's own runner page.
setProtoOrigin(info ? (info.proto ?? null) : `${location.origin}/proto`);
// M154: an old link of the platform's (`#chat…`, `#cloud…`, `#cloud-ws…`)
// lands on its new page there. Keep this forever (./fragments).
const moved = platformOrigin() ? platformPath(location.hash) : null;
if (moved) {
  location.replace(`${platformOrigin()}${moved}`);
  await new Promise(() => {});
}
// …and one followed on this page, as a hash change.
addEventListener("hashchange", () => {
  const to = platformOrigin() ? platformPath(location.hash) : null;
  if (to) location.replace(`${platformOrigin()}${to}`);
});
// Arugula #989: once the cloud says this page's own places live in the app
// (`pages: "app"`), a pane, a machine, Swarm or a machine's own place
// opens there, now and on a later hash change. Signing in, passkeys,
// secrets, approvals and chat stay (./app-redirect). A bare address moves
// once someone's signed in, below.
const bareAtLoad = !location.hash && !location.search;
const toApp = (signedIn: boolean) => (linkMatch ? null : appAddress(info as PagesFlag | null, location.hash, location.search, signedIn));
const early = toApp(false);
if (early) {
  location.replace(early);
  await new Promise(() => {});
}
addEventListener("hashchange", () => {
  const to = toApp(false);
  if (to) location.replace(to);
});
const session = info && !linkMatch ? new ControlSession(info) : null;
setControlSession(session);
let linkTarget: import("./client").E2ETarget | undefined;
if (info && linkMatch) {
  const [, daemon, noise, seed, pub] = linkMatch;
  setReadOnlyLink(linkEnds);
  const pkcs8 = new Uint8Array(48);
  pkcs8.set(unhex("302e020100300506032b656e04220420"));
  pkcs8.set(unhex(seed), 16);
  const privateKey = await crypto.subtle.importKey("pkcs8", pkcs8, { name: "X25519" }, false, ["deriveBits"]);
  const publicKey = await crypto.subtle.importKey("raw", unhex(pub), { name: "X25519" }, true, []);
  const keys = { noise: { privateKey, publicKey }, sign: undefined as unknown as CryptoKeyPair, id: "link", noisePub: pub, signPub: "" };
  linkTarget = { daemon: { id: daemon, noise }, direct: [], relay: `${info.url.replace(/^http/, "ws")}/api/relay/link/${daemon}`, keys };
  // Keep the key out of the address bar (and of anything that reads it).
  history.replaceState(null, "", "/");
}
// S33: lend this device's tools to agents, if it was turned on.
lendFrom(session);
// What this person has seen (hints, What's new): the account's once it's
// signed in on control's page, else this browser's.
if (!session) setSeenBackend(localBackend());
if (session) {
  setHostMenuExtras(() => controlMenuItems(session));
  setAccount({
    login: () => session.login || null,
    items: () => accountItems(session),
    signOut: () => void session.signOut(false),
    subscribe: (fn) => session.subscribe(fn),
  });
  // A tapped notice from control (#104): what waits shows now.
  addEventListener("arugula:control-refresh", () => void session.refresh());
  setPushBackend({
    enable: () => enableControlPush(session.info.vapid, (sub) => session.subscribePush(sub)),
    disable: async () => {
      const reg = await navigator.serviceWorker.getRegistration();
      const sub = await reg?.pushManager.getSubscription();
      if (sub) {
        await session.unsubscribePush(sub.endpoint).catch(() => {});
        await sub.unsubscribe();
      }
      return "off";
    },
    prefs: () => session.pushPrefs(),
    setPrefs: (p) => session.setPushPrefs(p),
    // #468: a subscription this browser still has but control has none of
    // (or one from a key it no longer approves) is handed over again, signed
    // by this device's key now: nothing reached it, and the switch said on.
    check: async () => {
      const sub = await currentSubscription();
      const parts = sub && subscriptionParts(sub);
      const s = await session.pushCheck(parts?.endpoint ?? null);
      if (!parts || (s.this_device !== "missing" && s.this_device !== "unusable") || Notification.permission !== "granted") return s;
      try {
        await session.subscribePush(parts);
        return await session.pushCheck(parts.endpoint);
      } catch {
        return s;
      }
    },
    test: async () => {
      const sub = await currentSubscription();
      return session.pushTest((sub && subscriptionParts(sub)?.endpoint) ?? null);
    },
  });
  // The desktop app has no Web Push: it shows what control pushes itself,
  // while it runs, once it says it can (an app from before doesn't).
  const invoke = tauriInvoke();
  if (invoke)
    void invoke("notices_state").then(
      () =>
        setPushBackend(
          desktopPush(invoke, {
            subscribe: (sub) => session.subscribePush(sub),
            unsubscribe: (endpoint) => session.unsubscribePush(endpoint),
            prefs: () => session.pushPrefs(),
            setPrefs: (p) => session.setPushPrefs(p),
            check: (endpoint) => session.pushCheck(endpoint),
            test: (endpoint) => session.pushTest(endpoint),
          }),
        ),
      () => {},
    );
  followSource(session);
  // Opened bare and signed in: the app is where the page is now. Only
  // then, so a dialog this page opened from its address isn't cut short.
  if (bareAtLoad)
    session.subscribe(() => {
      const to = session.phase === "ready" && !location.hash ? toApp(true) : null;
      if (to) location.replace(to);
    });
  let seenAccount = "";
  session.subscribe(() => {
    // M123: chat is control's, once the account is in (it asks whether
    // control's `chat` flag is on for it).
    if (session.phase === "ready" && session.account && seenAccount !== session.account) {
      seenAccount = session.account;
      setSeenBackend(accountBackend(() => session.prefs(), (c) => session.setPrefs(c)));
    }
    if (session.phase === "ready" && session.account) {
      const roster = session.teams.flatMap((t) => t.roster.members.filter((m) => m.account === session.account).map((m) => m.name));
      chat.start(session.account, [session.login, session.name, ...roster]);
    }
  });
  void session.boot();
}

// The machine shown, and every machine for the swarm (./machines).
const machines = new Machines(session, linkTarget);
const untilShown = (done: (c: Client) => boolean) => machines.untilShown(done);
// Inside the desktop app: its titlebar (M46). The page's keys, the app's
// among them (ui/keys.ts).
setupDesktop();
// Chat's unread on the app's Dock badge (#498).
followChatBadge(chat);
installKeys(() => machines.client);
/** Hand a machine of yours the teams this browser pinned (#233), and drop
 * those it has that this account isn't in now (only once the teams have
 * loaded: a failed load isn't "none"). */
async function syncPins(c: Client, session: ControlSession) {
  const pins = session.teamPins();
  let drop: string[] = [];
  if (session.teamsLoaded) {
    const r = await c.request(OPS["team_pins.get"].method, opPath("team_pins.get"));
    const had = r.ok ? ((await r.json<TeamPins>()).pins ?? {}) : {};
    const mine = new Set(session.teams.map((t) => t.team));
    drop = Object.keys(had).filter((t) => !mine.has(t));
  }
  if (!Object.keys(pins).length && !drop.length) return;
  const r = await c.request(OPS["team_pins.set"].method, opPath("team_pins.set"), { pins, drop } satisfies TeamPinsRequest);
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
}

const connect = () => {
  const client = machines.client;
  // M103: the shown machine's usage reports, counted only on a page that
  // talks to its daemon directly (control's page counts its own, M104).
  // Asked there, and on control's page once the account's question is out
  // of the way; never on a read-only link.
  followMachine(client, !info && !linkTarget, () => !linkTarget && (!session || session.telemetryAsked()));
  // Both usage questions wait for the person's own work to run (#2157).
  watchWork(client);
  // In control mode there's nothing to connect to until a daemon is known.
  if (!session || client.e2e) client.connect();
  if (session) {
    const c = client;
    directory.setPath(null);
    let pinned = false;
    c.subscribe(() => {
      if (c !== machines.client) return;
      directory.setPath(c.connected ? c.path : null);
      // A machine of yours learns the teams this browser pinned (#233), so
      // their members can be invited there, and forgets those this account
      // left; it checks each roster itself.
      const id = c.e2e?.daemon.id;
      if (c.connected && c.state && !c.state.roles && !pinned && id && session.owns(id)) {
        pinned = true;
        void syncPins(c, session).catch(() => (pinned = false));
      }
    });
  }
};

// The visible height excludes a phone's on-screen keyboard, so the key bar
// sits just above it.
const vv = window.visualViewport;
const fitViewport = () => document.documentElement.style.setProperty("--app-height", `${vv?.height ?? innerHeight}px`);
vv?.addEventListener("resize", fitViewport);
fitViewport();

const cell = await measureCell();
const root = document.getElementById("root")!;
// #497: a pane popped out into a window of its own (`#pop=<daemon>.<pane>`):
// the page shows it alone, with no rail, tabs or other panes.
const popAt = POP_HASH.exec(location.hash);
const pop = popAt ? { daemon: popAt[1], pane: Number(popAt[2]) } : null;
const shell = () => <MachineView client={machines.client} cell={cell} pop={pop} />;

function ControlRoot({ s }: { s: ControlSession }) {
  useControl(s);
  useSubscribe((fn) => directory.subscribe(fn));
  const body =
    s.phase !== "ready" ? (
      <ControlGate s={s} />
    ) : machines.client.e2e ? (
      shell()
    ) : s.daemons.length ? (
      // Machines, but none picked yet: not "Add a machine" (#749).
      <Connecting name={directory.current} />
    ) : (
      <NoMachines s={s} />
    );
  return (
    <>
      {body}
      <ControlOverlay s={s} />
    </>
  );
}

// The account's usage question comes and goes with its state, in the
// machine's question's place (M104), first.
if (!linkTarget && session) {
  session.subscribe(() => machineTelemetryChanged());
  askAccount({
    due: () => session.askTelemetry(),
    answer: (on) => void session.setTelemetry(on).catch(() => {}),
    later: () => session.telemetryNotNow(),
  });
}
// Every host at once (M25): a summaries-only connection to each, for the
// swarm. The tab view above still connects for real to the one it shows.
machines.startFleet();

const draw = () => {
  const client = machines.client;
  render(
    // What a pane's thread reaches the shell through (M147).
    <PlatformApiContext.Provider value={shellPlatformApi(client)}>
      {session ? <ControlRoot key={client.base} s={session} /> : shell()}
      {!popAt && <OldLinkLanding key={client.base} client={client} />}
      <AgentDialogLayer />
      <ClaudeSignInLayer />
      <AppearanceLayer />
      <FeedbackLayer />
      <MachineTelemetryLayer />
      <KeysSheetLayer />
      <GoToLayer />
    </PlatformApiContext.Provider>,
    root,
  );
};
draw();
connect();

// A link that ended goes (M30: what it showed isn't kept greyed) and stops
// asking: the machine won't take it back.
if (linkTarget) {
  const client = machines.client;
  const off = client.subscribe(() => {
    if (!client.revoked) return;
    off();
    client.close();
    render(<LinkEnded />, root);
  });
}

// A link's page shows its one daemon: no host list.
machines.onSwap(() => {
  draw();
  connect();
});
machines.followDirectory();

// Opened from a notification (`#pane=N`), or told to by the service
// worker. Notifications come from the home daemon, so show it first.
const openPane = (pane: number, daemon?: string, share = false, follow?: string) => machines.openPane(pane, daemon, share, follow);
// The desktop app up to 0.26.3 names its events `arugula:…` only when the
// page says it's from after the rename (#505); without this they arrive as
// `illogical:…`, which nothing here hears (#708). Newer apps always send
// `arugula:…`. Keep it until no 0.26 app is in use.
(window as { __arugulaPage?: boolean }).__arugulaPage = true;
// A pane opened on the home daemon from elsewhere (a sandbox shell).
window.addEventListener("arugula:open-pane", (e) => openPane((e as CustomEvent<number>).detail));
// A click on what control pushed, in the desktop app, with control's page
// already open (crates/desktop/src/notices.rs): as the service worker's
// messages do (push.ts).
window.addEventListener("arugula:notice", (e) => {
  const d = ((e as CustomEvent).detail ?? {}) as { pane?: unknown; daemon?: unknown; card?: unknown; hash?: unknown; refresh?: unknown };
  const daemon = typeof d.daemon === "string" && /^[0-9a-f]+$/.test(d.daemon) ? d.daemon : undefined;
  if (d.refresh === true) dispatchEvent(new Event("arugula:control-refresh"));
  else if (typeof d.hash === "string" && /^chat=[a-z]{2}_[0-9a-f]+(?:&msg=-?\d+)?$/.test(d.hash)) location.hash = d.hash;
  else if (typeof d.pane === "number" && d.card === true) location.hash = `swarm=${daemon ? `${daemon}.` : ""}${d.pane}`;
  else if (typeof d.pane === "number") openPane(d.pane, daemon);
});
// A push's Share (#237) adds `&share`: the share picker opens over it.
// An older daemon's mention push (before M125) adds `&thread=…`: the pane
// opens, and its room is in chat.
const fromHash = /^#pane=(?:([0-9a-f]+)\.)?(\d+)(?:&thread=(?:pane|session)-\d+)?(&share)?(?:&follow=([^&]+))?$/.exec(location.hash);
if (fromHash) {
  const [, daemon, pane, share, follow] = fromHash;
  // A notification through control names its daemon: once its host is in
  // the list, open the pane there.
  const go = () => openPane(Number(pane), daemon, !!share, follow && decodeURIComponent(follow));
  if (daemon && !directory.find?.(directory.list?.hosts.find((h) => h.id === daemon)?.name ?? "")) {
    const off = directory.subscribe(() => {
      if (directory.list?.hosts.some((h) => h.id === daemon)) {
        off();
        go();
      }
    });
  } else go();
  history.replaceState(null, "", "/");
}
if (!linkTarget) void registerWorker(openPane);

// M184: the platform page's hosted workspace opens its machine here
// (`#machine=<id>`), and its + Agent Start an agent on it (`&agent`), once
// the machine is in the list; its Sign in with Claude (`&signin`, #2203).
const toMachine = /^#machine=([0-9A-Za-z_-]+)(&agent)?(&signin)?$/.exec(location.hash);
if (toMachine) {
  const [, id, agent, signin] = toMachine;
  const go = () => {
    const host = directory.list?.hosts.find((h) => h.id === id)?.name;
    if (!host) return false;
    directory.select(host);
    if (agent)
      untilShown((c) => {
        if (!c.connected || directory.current !== host) return false;
        startAgent(c, {});
        return true;
      });
    if (signin)
      untilShown((c) => {
        if (!c.connected || directory.current !== host) return false;
        signInWithClaude(c);
        return true;
      });
    return true;
  };
  if (!go()) {
    const off = directory.subscribe(() => {
      if (go()) off();
    });
  }
  history.replaceState(null, "", "/");
}

// A room's link to the multiplexer side (#123): `#chat-block` is team chat in
// a block here, `#chat-block=<room>` (`&msg=N`) on that room. The platform
// page's own `#chat…` links still go to its chat page.
const chatBlockAtHash = () => {
  const m = /^#chat-block(?:=([a-z]{2,3}_[0-9a-f]{4,64})(?:&msg=(-?\d+))?)?$/.exec(location.hash);
  if (!m) return;
  history.replaceState(null, "", location.pathname + location.search);
  untilShown((c) => {
    if (!c.connected || !c.state) return false;
    void openTeamChat(c, { room: m[1], msg: m[2] !== undefined ? Number(m[2]) : undefined, session: c.session ?? undefined });
    return true;
  });
};
chatBlockAtHash();
window.addEventListener("hashchange", chatBlockAtHash);

// The desktop app's notification when control drops this machine, and its
// Daemon menu (#325): Join… and Join again… open Getting started at the
// cloud step, on an open page (the event) or a new one
// (`#getting-started=cloud`).
window.addEventListener("arugula:getting-started", (e) =>
  openGettingStarted((e as CustomEvent<Section>).detail, machines.client),
);
const startAt = /^#getting-started=(\w+)$/.exec(location.hash);
if (startAt) {
  openGettingStarted(startAt[1] as Section, machines.client);
  history.replaceState(null, "", "/");
}

// Developer settings (#665), from the desktop app's Daemon menu: on an open
// page (the event) or a new one (`#developer`). The owner's; the dialog
// says so for anyone else, since the daemon refuses them.
// The flags are the machine's: open them once it's connected, not through
// control's page's stand-in client while the machine list loads.
const developer = () =>
  untilShown((c) => {
    if (!c.connected) return false;
    openDeveloper(c);
    return true;
  });
window.addEventListener("arugula:developer", developer);
const developerAtHash = () => {
  if (location.hash !== "#developer") return;
  developer();
  history.replaceState(null, "", "/");
};
developerAtHash();
window.addEventListener("hashchange", developerAtHash);

// For end-to-end tests.
Object.assign(window, {
  __arugula: {
    get client() {
      return machines.client;
    },
    hosts: directory,
    control: session,
    /** A platform page for this one (control's `/control.json` says it),
     * so the rail's mark has a Machines page to open (machines-at.spec). */
    platform: (origin: string) => {
      setPlatformOrigin(origin);
      machines.client.emit();
    },
    /** M123: control's chat (rooms, messages, the live stream). */
    chat,
    fleet: machines.fleet,
    /** M23: a second connection to the same daemon that only takes
     * summaries (what the swarm and the fleet use). */
    summaries: () => {
      const c = new Client(machines.client.base, machines.client.e2e, true);
      c.connect();
      return c;
    },
    cell,
    text: (pane: number) => machines.client.panes.get(pane)?.view.text() ?? machines.client.blocks.get(pane)?.view.text() ?? "",
    screen: (pane: number) => machines.client.panes.get(pane)?.view.screen() ?? "",
    size: (pane: number) => {
      const v = machines.client.panes.get(pane)?.view;
      return v ? [v.cols, v.rows] : null;
    },
    offset: (pane: number) => machines.client.panes.get(pane)?.offset ?? null,
    /** #1049: whether a terminal draws with WebGL now. */
    webgl: (pane: number) => machines.client.panes.get(pane)?.view.webglOn ?? null,
    selection: (pane: number) => machines.client.panes.get(pane)?.view.selection() ?? "",
  },
});
