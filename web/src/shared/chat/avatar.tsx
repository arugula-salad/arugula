// A person's picture in chat: their GitHub avatar as control serves it
// (never github's own host), or their initials on their identity tint
// (kit/identity.ts) while it loads and when they have none. An agent shows
// the agent mark on a rounded square, with its owner's picture in a
// teal-ringed circle on its corner (#2019). A dot says who's around (#110),
// and on an agent's message in a room, what it's doing (Arugula #2185).

import { useEffect, useState } from "preact/hooks";
import type { ChatAgent } from "../proto";
import { useSubscribe } from "../ui/hooks";
import { chat } from "../chat-store";
import { presence } from "./presence";
import { agentsLive } from "./agents-live";
import { MachineIcon } from "../ui/icons";
import { idStyle } from "../kit/identity";

/** A steady colour per person: the shell's presence outlines (people.tsx). */
export function colorOf(who: string): string {
  let h = 0;
  for (const c of who) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return `hsl(${h % 360} 70% 68%)`;
}

/** Where control serves an account's picture (404 for one the reader
 * doesn't share a team with, or that has none). 128 px, so it stays sharp
 * at 3x on the biggest avatar. */
export function avatarUrl(account: string): string {
  return `/api/chat/avatar/${encodeURIComponent(account)}`;
}

/** An agent's face when its role isn't known: the agent mark. */
const AGENT: { glyph: string; id?: string } = { glyph: "✻" };

/** Accounts control had no picture for, so a list of them doesn't ask again. */
const none = new Set<string>();

function initialsOf(name: string): string {
  return name
    .split(/[\s@]+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join("");
}

/** What an agent's dot says it's doing: the kit's word and its state's
 * colour (kit.css's StateMark: working's accent, which breathes, idle's
 * faint ink, and the needs colour for what asks you). */
const DOING = {
  working: { word: "working", colour: "var(--accent)" },
  idle: { word: "idle", colour: "var(--ink-faint)" },
  needs_you: { word: "needs you", colour: "var(--needs)" },
} as const;

/** An agent's message in a room: whose, so its dot says what it's doing. */
export type LiveAgent = { room: string; agent: ChatAgent };

/** The dot on an avatar: a person's state, or an agent's: what it's doing
 * (`live`), else whether its machine is connected. */
function Dot({ account, machine, live }: { account?: string; machine?: string; live?: LiveAgent }) {
  useSubscribe((fn) => presence.subscribe(fn));
  useSubscribe((fn) => agentsLive.subscribe(fn));
  const room = live?.room;
  // Each message that mounts asks again soon: a new one may say it's done.
  useEffect(() => {
    if (!room) return;
    const stop = agentsLive.watch(room);
    agentsLive.soon(room);
    return stop;
  }, [room]);
  const up = machine ? presence.machine(machine) : false;
  const now = live && up ? agentsLive.of(live.room, live.agent) : null;
  if (now === "working" || now === "idle" || now === "needs_you")
    return <span class="presence-dot" style={{ background: DOING[now].colour }} data-agent-state={now} title={DOING[now].word} role="img" aria-label={DOING[now].word} />;
  const state = machine ? (up ? "online" : "offline") : account ? presence.of(account) : null;
  if (!state) return null;
  return <span class={`presence-dot presence-${state}`} data-presence={state} title={state} role="img" aria-label={state} />;
}

/** A message's picture: the account's (`account`; none for a deleted one),
 * or their initials on their color. `agent` is the machine of an agent's
 * message: its mark on its color, the owner's picture in the corner, and
 * the machine's dot. `face` is the mark by its role (../agent-name.ts
 * `agentFace`, Arugula #1715); without it ✻, never the owner's picture
 * (#2019). `dot` shows presence (a person's; an agent's machine's), or
 * with `live` what the agent is doing (Arugula #2185). */
export function MsgAvatar({
  who,
  name,
  account,
  agent,
  face: mark,
  dot,
  live,
}: {
  who: string;
  name: string;
  /** Whose picture. None: letters only. */
  account?: string;
  agent?: string;
  face?: { glyph: string; id?: string };
  dot?: boolean;
  live?: LiveAgent;
}) {
  // The picture sits over the letters and shows once it has loaded, so the
  // letters are what shows while it loads and when control has none.
  const [shown, setShown] = useState(false);
  const [failed, setFailed] = useState(() => !!account && none.has(account));
  const img = (cls: string) =>
    account &&
    !failed && (
      <img
        class={cls}
        src={avatarUrl(account)}
        alt=""
        loading="lazy"
        decoding="async"
        referrerpolicy="no-referrer"
        onLoad={() => setShown(true)}
        onError={() => {
          // Not asked for again this session: control said it has none.
          if (account) none.add(account);
          setFailed(true);
        }}
      />
    );
  const role = agent ? (mark ?? AGENT) : null;
  // The chief of staff's ✦ wears Joy on a well, not its owner's tint, so
  // it stands apart from a lead's ✻ (Arugula #1880).
  const chief = role?.glyph === "✦";
  const pic = (
    <span class={chief ? "msg-avatar is-chief" : "msg-avatar"} style={chief ? undefined : idStyle(role ? (role.id ?? account ?? who) : who)} aria-hidden="true">
      {chief ? <span class="k-chief">✦</span> : role ? role.glyph : initialsOf(name)}
      {!role && img(shown ? "loaded" : "")}
    </span>
  );
  if (!dot && !agent) return pic;
  return (
    <span class={agent ? "avatar-wrap by-agent" : "avatar-wrap"} data-agent-face={role?.glyph}>
      {pic}
      {agent && (
        // A role's corner is its person's picture, over the robot for one with none.
        <span class="avatar-mark" data-agent-mark data-agent-person={role ? account : undefined} title="An agent" aria-hidden="true">
          <MachineIcon size="xs" />
          {role && img("account-picture")}
        </span>
      )}
      {dot && <Dot account={agent ? undefined : account} machine={agent} live={live} />}
    </span>
  );
}

/** Whose picture last loaded on the account button, in this browser: shown
 * while chat is still starting, so the button doesn't go from the picture
 * to its letter and back from one load to the next (UI audit #162). */
const SEEN = "arugula.account-picture";

function seen(): string | null {
  try {
    return localStorage.getItem(SEEN);
  } catch {
    return null;
  }
}

/** The signed-in person's own picture on the account button, over its
 * letter: while chat is on (control serves pictures to chat's people), or
 * while it's starting where it loaded before, and not when it has none. */
export function AccountPicture() {
  useSubscribe((fn) => chat.subscribe(fn));
  const [failed, setFailed] = useState(false);
  const who = chat.on === true ? chat.me : chat.on === null ? seen() : null;
  if (!who || failed || none.has(who)) return null;
  return (
    <img
      class="account-picture"
      src={avatarUrl(who)}
      alt=""
      decoding="async"
      referrerpolicy="no-referrer"
      onLoad={() => {
        try {
          localStorage.setItem(SEEN, who);
        } catch {
          // A private window keeps nothing: the letter shows until chat starts.
        }
      }}
      onError={() => {
        none.add(who);
        try {
          if (seen() === who) localStorage.removeItem(SEEN);
        } catch {
          // As above.
        }
        setFailed(true);
      }}
    />
  );
}
