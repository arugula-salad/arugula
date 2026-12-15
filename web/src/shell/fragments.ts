// Every fragment the shell's address carries (M154, "Secrets stay in
// fragments"), in one place: what it is, why it stays a fragment, and
// where it's read. A fragment never reaches a server, a log or a Referer
// header, which is why secrets ride in them; the shell's own places stay
// fragments because the shell is one page the daemon serves (aru-026).
//
// Only the platform's routes left: `#chat…` is the platform page's paths
// now ("Platform URLs are ids with cosmetic slugs"), and the shell sends an
// old link to its new place. So is most of `#settings` (Arugula #1110),
// which is the app's `/settings`, and control's Machines and Shared Docs
// dialogs (`#devices`, `#shared-docs`), which are the app's Settings and
// Docs. **Keep those redirects forever**: they're in
// old notifications, bookmarks, and messages from old daemons. (`#cloud=…`
// and `#cloud-ws…` went with Managoat's Cloud workspaces, which are gone.)
//
// `scripts/fragments.test.mjs` checks that every file listening for
// `hashchange` is named here, and the redirects.

import { MACHINE_SETTINGS, settingsPath } from "../shared/machine-paths.ts";

export interface Fragment {
  /** The fragment, as it starts. */
  route: string;
  /** Why it stays a fragment. */
  why: string;
  /** Where it's read, under web/src. */
  where: string[];
}

/** The fragments that stay, the secrets first. */
export const FRAGMENTS: Fragment[] = [
  // ---- secrets: never a path
  { route: "#link=", why: "A share link's machine, key and token (S16): whoever has it gets in, so no server may see it.", where: ["shell/main.tsx"] },
  { route: "#join=", why: "A machine's join code with its secret (#760): the secret proves the approval, and control never sees it.", where: ["shell/control.ts", "shell/trust/overlay.tsx"] },
  { route: "#device=", why: "A waiting device's code with its secret (#761), the same way.", where: ["shell/control.ts", "shell/trust/overlay.tsx"] },
  { route: "#pinvite=", why: "A team invite's one-time seed (aru-060): its key admits whoever holds it.", where: ["shell/control.ts", "shell/trust/overlay.tsx"] },
  { route: "#askinvite=", why: "An invite that asks an owner first (#762), with its seed.", where: ["shell/control.ts", "shell/trust/overlay.tsx"] },
  { route: "#invite=", why: "An invite from before #762, with its code.", where: ["shell/control.ts", "shell/trust/overlay.tsx"] },
  { route: "#k=", why: "A Shared Doc's key (#1066), on the docs viewer: control holds the Doc as ciphertext only.", where: ["shell/doc-link.ts", "shell/doc-view.tsx"] },
  { route: "#app-redeem=", why: "The desktop app's sign-in ticket, grant and verifier (M48), handed from the app to the browser.", where: ["shell/control.ts"] },
  { route: "#app=", why: "A desktop app asking to sign in as this account (M48): the request's id, for this page to allow.", where: ["shell/trust/overlay.tsx", "shell/control.ts"] },
  { route: "#platform-signin=", why: "The platform page's sign-in resumed after signing in here (M152): its return address, PKCE challenge and state.", where: ["shell/control.ts"] },
  { route: "#issuer-signin=", why: "A product's sign-in through the hub's issuer resumed after signing in here (M228): the /oauth/authorize, /oauth/hud or /oauth/hud/post (M237) request it came in on.", where: ["shell/control.ts"] },
  // ---- the shell's own places: one page, served by the daemon
  { route: "#swarm", why: "The swarm (M41)'s old links: Swarm went in Lift 6a, and they land on the panes, at the pane named.", where: ["shell/views.tsx", "shell/main.tsx"] },
  { route: "#overview", why: "A machine's sessions at a glance (M111), retired for the Machines page (Arugula #1349): an old link lands there, at the machine shown.", where: ["shell/ui/place-links.ts", "shell/ui/app.tsx"] },
  { route: "#agents", why: "The machine's agents page (#403)'s old links: it went in Lift 6a (#1483), and they land on the panes.", where: ["shell/views.tsx", "shell/main.tsx"] },
  { route: "#docs", why: "The Docs this machine keeps (#1494), retired with the shell's Docs page (Lift 6b, Arugula #1484): an old link lands on the app's Docs, or, on a machine with no app, Go to…, where its Docs are.", where: ["shell/ui/docs-route.ts", "shell/ui/app.tsx"] },
  { route: "#pane=", why: "A pane to show, from a notification or the swarm.", where: ["shell/main.tsx"] },
  { route: "#pop=", why: "A pane popped out into a window of its own (#497): the page shows only it.", where: ["shell/main.tsx", "shell/ui/panes/pop-out.tsx"] },
  { route: "#machine=", why: "A machine to show (M184: a hosted workspace's, from the platform page), and with `&agent` Start an agent on it.", where: ["shell/main.tsx"] },
  { route: "#getting-started=", why: "The getting-started guide at a step.", where: ["shell/main.tsx"] },
  { route: "#developer", why: "The developer settings dialog.", where: ["shell/ui/developer.tsx"] },
  {
    route: "#settings=push",
    why: "Phones and browsers (Arugula #1110): a device turns its notifications on with its own keys, so it stays on control's page. The rest of `#settings` is the app's /settings; a daemon's own page, with no app, keeps it all.",
    where: ["shell/ui/settings-route.ts", "shell/ui/settings-page.tsx", "shell/ui/app.tsx"],
  },
  { route: "#account", why: "Sign-in and account: adding or removing a passkey and linking GitHub take control's own origin until the single origin (aru-141), so the app's Settings links here.", where: ["shell/trust/overlay.tsx"] },
  { route: "#teams", why: "Teams: making or removing an owner, which takes a passkey on control's own origin until the single origin (aru-141), so the app's Settings links here; and Make a team… when the hub doesn't take it from the app's host (Arugula #1709).", where: ["shell/trust/overlay.tsx"] },
  { route: "#lend=", why: "Lending this device to an agent on or off (S33).", where: ["shell/hand.ts"] },
  { route: "#app-done", why: "The desktop app's sign-in finished (M48).", where: ["shell/trust/overlay.tsx"] },
  { route: "#github-link=", why: "Back from linking GitHub to the account signed in (#208): what happened, for Sign-in and account to say.", where: ["shell/trust/overlay.tsx", "shell/trust/account.tsx"] },
  { route: "#email=", why: "Back from an email's verify link (#1609): what happened, for Sign-in and account to say.", where: ["shell/trust/overlay.tsx", "shell/trust/email.tsx"] },
  { route: "#reset", why: "Back from the fresh GitHub sign-in a reset of your devices took (#1582). The device reset ended with aru-141, and nothing reads this now; the passkey reset that stays has no fragment.", where: ["shell/trust/reset.tsx"] },
  { route: "#add-passkey", why: "Back from signing in with GitHub again to add a passkey to an account with none: the page offers it.", where: ["shell/trust/overlay.tsx", "shell/control.ts"] },
];

/** The listeners that aren't a route of their own: they redraw on any
 * route, or note it. */
export const HASH_LISTENERS: { where: string; why: string }[] = [
  { where: "shared/docs/doc-render.tsx", why: "A tabs Doc on its own page follows `#s2` (Arugula #829), the tab it names." },
  { where: "shared/telemetry.ts", why: "Notes which view is open (M103), never the fragment itself." },
  { where: "shell/main.tsx", why: "Reads `#pane=`, `#machine=` and `#link=`, and redirects the platform's old routes." },
  { where: "shell/views.tsx", why: "An old `#swarm` or `#agents`, landing on the panes." },
  { where: "shell/trust/gate.tsx", why: "The sign-in screens follow `#join=`, `#device=` and invites." },
  { where: "shell/trust/machines.tsx", why: "No machines yet: a `#join=` on the page hides the steps to add one and the word on teams (Arugula #2160)." },
  { where: "shell/trust/overlay.tsx", why: "The overlay's prompts follow the secret fragments above." },
  { where: "shell/ui/app.tsx", why: "Redraws on the shell's places." },
  { where: "shell/ui/place-links.ts", why: "Redraws what follows the route (the rail, the chat count)." },
  { where: "shell/ui/shell/rail.tsx", why: "The rail follows the shell's places." },
];

const ID = "[a-z]{2,3}_[0-9a-f]{4,64}";

/** Where an old link of the platform's lands on the platform page, as a
 * path there, or null when `hash` isn't one: `#chat` (and anything else of
 * chat's, like a machine's thread from before M125), `#chat=<room>` with
 * `&msg=N`, `#chat=activity`, `#chat=search/<words>`. */
export function platformPath(hash: string): string | null {
  let m: RegExpExecArray | null;
  if ((m = new RegExp(`^#chat=(${ID})(?:&msg=(-?\\d+))?$`).exec(hash))) return `/chat/${m[1]}${m[2] !== undefined ? `?msg=${m[2]}` : ""}`;
  if (hash === "#chat=activity" || hash === "#chat=saved") return `/chat/${hash.slice(6)}`;
  if ((m = /^#chat=search\/(.*)$/.exec(hash))) {
    let q = m[1];
    try {
      q = decodeURIComponent(q);
    } catch {
      // as it came
    }
    return `/chat/search${q ? `?q=${encodeURIComponent(q)}` : ""}`;
  }
  if (/^#chat(?:=|$)/.test(hash)) return "/chat";
  // Control's Settings (Arugula #1110), but for what stays here and a
  // machine's own sections, which the page sends on once it knows the
  // machine shown (./ui/app.tsx).
  if ((m = /^#settings(?:=([\w-]+))?$/.exec(hash)) && !MACHINE_SETTINGS.has(m[1])) return settingsPath(m[1]);
  // Control's Machines… and Shared Docs… dialogs: your machines in Team
  // and billing (Just you's), and My Docs' Shared by you.
  if (hash === "#devices") return "/settings/team/personal/machines";
  if (hash === "#shared-docs") return "/docs?shared=1";
  return null;
}
