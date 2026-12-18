// A conversation of the owner's that Claude Code runs in a terminal outside
// Arugula on this machine (Terminal, iTerm…), said where they are (Arugula
// #2402): one line over a session's panes, "Waylaid crates… is running in
// Terminal", with Move here (Your work's, #1399: it stops it there, gently,
// and continues it in a new tab of this session) and Your work. Before, only
// Your work's row said so, and a session view never shows Your work. With
// several, how many, and Your work, where each row has its own Move here.
//
// The daemon is asked (`?live=1`) when the line first shows, when the window
// comes back to the front (from that terminal, most likely), and every half
// minute while it's in front. ✕ puts away the ones it names, for good, in
// this browser. Under a test runner it keeps quiet, as the hints do, unless
// a spec asks for it (`__arugulaLiveElsewhere`): the run's Claude directory
// is every spec's, and a conversation one spec holds would show in the next.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Client } from "../client";
import { OPS, opPath } from "../ops";
import { CloseIcon, IconButton } from "../../shared/ui/icons";
import { elsewhere, openYourWork, type Conversation } from "./conversations";

const KEY = "arugula.live-elsewhere-dismissed";
/** How often it's asked again while the window is in front. */
const EVERY_MS = 30_000;

function dismissed(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function dismiss(ids: string[]) {
  try {
    // The newest hundred: an old one's conversation is long over.
    localStorage.setItem(KEY, JSON.stringify([...dismissed().filter((x) => !ids.includes(x)), ...ids].slice(-100)));
  } catch {
    // Gone for this page, then.
  }
}

function quiet(): boolean {
  return !!navigator.webdriver && !(window as { __arugulaLiveElsewhere?: boolean }).__arugulaLiveElsewhere;
}

export function LiveElsewhereNote({ client }: { client: Client }) {
  // Conversations are the owner's (`conversations.list` is), and there's
  // nothing to ask while the link is down.
  const mine = !client.state?.roles && !quiet();
  const on = mine && client.connected;
  const [list, setList] = useState<Conversation[]>([]);
  const [away, setAway] = useState<string[]>(dismissed);
  const [busy, setBusy] = useState(false);
  /** The one Move here couldn't stop, and what the daemon said. */
  const [refused, setRefused] = useState<{ id: string; why: string } | null>(null);
  const loads = useRef(0);

  const load = () => {
    const gen = ++loads.current;
    void client
      .request(OPS["conversations.list"].method, `${opPath("conversations.list")}?live=1&limit=50`)
      .then(async (res) => {
        if (!res.ok) return;
        const got = await res.json<{ conversations: Conversation[] }>();
        if (gen === loads.current) setList(got.conversations);
      })
      .catch(() => {});
  };
  useEffect(() => {
    // Another machine's page: its own list, from nothing.
    setList([]);
    if (!on) return;
    load();
    const front = () => document.visibilityState === "visible" && load();
    const tick = setInterval(front, EVERY_MS);
    document.addEventListener("visibilitychange", front);
    window.addEventListener("focus", front);
    return () => {
      clearInterval(tick);
      document.removeEventListener("visibilitychange", front);
      window.removeEventListener("focus", front);
    };
  }, [on, client]);

  if (!on) return null;
  // Running at a terminal outside Arugula, as Your work's Move here takes
  // them: Claude Code's own CLI, not in a pane or a block here.
  const shown = list.filter((c) => {
    const l = c.live;
    if (!l || l.entrypoint !== "cli" || c.block !== null || away.includes(c.id)) return false;
    return l.pane === undefined || !client.info(l.pane);
  });
  if (shown.length === 0) return null;
  const put = () => {
    const ids = shown.map((c) => c.id);
    dismiss(ids);
    setAway((a) => [...a, ...ids]);
  };
  const move = async (c: Conversation) => {
    setBusy(true);
    setRefused(null);
    const v = await client.continueConversation({
      id: c.id,
      move: true,
      session: client.session ?? undefined,
      refused: (why) => setRefused({ id: c.id, why }),
    });
    setBusy(false);
    if (!v) return load();
    setList((l) => l.filter((x) => x.id !== c.id));
    // Its folder is gone: Your work's row offers home.
    if (v.pane == null) openYourWork(client);
  };

  const one = shown.length === 1 ? shown[0] : null;
  const where = [...new Set(shown.map(elsewhere))];
  const no = one && refused?.id === one.id ? refused : null;
  return (
    <div class="machine-note" role="status" data-live-elsewhere={shown.length}>
      <p data-live-elsewhere-said>
        {!one ? (
          `${shown.length} of your conversations are running in ${where.length === 1 ? where[0] : "other terminals"}.`
        ) : no ? (
          <span data-live-elsewhere-refused>{no.why}</span>
        ) : (
          <>
            <b title={one.first_prompt ?? one.title}>{one.title}</b> is running in {elsewhere(one)}.
          </>
        )}
      </p>
      <div class="machine-note-actions">
        {one && !no && (
          <button
            class="primary small"
            data-live-elsewhere-move
            disabled={busy}
            title="Stop it there (gently, as Ctrl-C would) and continue it here, in a new tab"
            onClick={() => void move(one)}
          >
            Move here
          </button>
        )}
        <button class="secondary small" data-live-elsewhere-your-work title="Your Claude Code and Codex conversations on this machine" onClick={() => openYourWork(client)}>
          Your work
        </button>
        <IconButton label="Dismiss" class="link small" data-live-elsewhere-dismiss onClick={put}>
          <CloseIcon size="sm" />
        </IconButton>
      </div>
    </div>
  );
}
