// An agent's MCP servers that need a sign-in (Arugula #2392), as a strip
// under its block's bar: "needs auth · Sign in". Claude Code over ACP has no
// /mcp screen, so this is where a person signs in. Sign in asks the daemon
// (`mcp_sign_in`), which reopens the agent's session with the server once
// no turn is running; the server's sign-in page then comes as the block's
// ask, which this opens in the browser (at once, when it comes soon enough
// after the click to be let open a window; else by its button). The page
// calls back to localhost on the agent's machine, so it has to be finished
// in a browser there. A claude.ai connector signs in on claude.ai.
//
// One small component on purpose: the sidebar's Agent view (#2387) shows
// the same strip.

import { useEffect, useRef } from "preact/hooks";
import type { Client } from "../client";
import type { PaneId } from "../../shared/proto";
import { Button } from "../../shared/kit/button";
import { ExternalIcon, LockIcon } from "../../shared/ui/icons";

export interface McpAuthServer {
  name: string;
  /** Where it's configured: `user`, `project`, `local`, `claudeai`… */
  source: string | null;
  /** `needs`: Sign in; `after_turn`: asked while the agent works;
   * `starting`: its session reopening; `open`: its page has come (`url`,
   * answered as `ask`); `opened`: the page was opened, and it finishes when
   * the server connects. */
  phase: "needs" | "after_turn" | "starting" | "open" | "opened";
  url: string | null;
  ask: string | null;
  /** A claude.ai connector: `url` is claude.ai's connector settings. */
  claude_ai: boolean;
  /** Why it can't be signed in to from here (an agent on a VM). */
  why_not: string | null;
}

export interface McpAuth {
  servers: McpAuthServer[];
  /** The agent's machine, where a sign-in page has to be finished. */
  machine: string | null;
}

/** A page of the agent's daemon on loopback, so on its machine. Not
 * local-key's `onLoopback`: that module starts the page's key with a
 * top-level await, which a block's view mustn't pull in. */
const onLoopback = (loc: { protocol: string; hostname: string }) =>
  loc.protocol === "http:" && ["127.0.0.1", "localhost", "[::1]"].includes(loc.hostname);

/** How long after Sign in its page may still be opened unasked: a browser
 * lets a page open a window for a few seconds after a click. */
const OPEN_WITHIN_MS = 4500;

/** The servers' strip, or nothing when none needs a sign-in. `owner`: may
 * sign in (the sign-in is kept in the owner's Claude Code). `here`: this
 * page is on the agent's machine (by default, a page of its daemon on
 * loopback). */
export function McpAuthStrip({
  client,
  id,
  auth,
  owner,
  here = onLoopback(location),
}: {
  client: Client;
  id: PaneId;
  auth: McpAuth | null | undefined;
  owner: boolean;
  here?: boolean;
}) {
  // When this page clicked Sign in, by server: its page opens unasked if it
  // comes soon after.
  const clicked = useRef(new Map<string, number>());
  const servers = auth?.servers ?? [];
  const call = (method: string, args: unknown) => client.api(`/api/blocks/${id}/call/${method}`, args, method === "mcp_sign_in" ? "couldn't start the sign-in" : "couldn't open the sign-in page");
  // Opened, it's answered (the agent waits for the server to connect);
  // a window the browser blocked leaves its button.
  const open = (s: McpAuthServer) => {
    if (!s.url) return;
    const w = window.open(s.url, "_blank");
    if (!w) return;
    w.opener = null;
    if (s.phase === "open" && s.ask) void call("answer", { id: s.ask, content: {} });
  };
  useEffect(() => {
    for (const s of servers) {
      const at = clicked.current.get(s.name);
      if (s.phase !== "open" || at === undefined) continue;
      clicked.current.delete(s.name);
      if (Date.now() - at < OPEN_WITHIN_MS) open(s);
    }
  });
  if (!servers.length) return null;
  return (
    <div class="agent-mcp-auth" data-mcp-auth>
      {servers.map((s) => (
        <span key={s.name} class="agent-mcp-auth-server" data-mcp-server={s.name} data-phase={s.phase}>
          <LockIcon size="xs" />{" "}
          <span class="agent-mcp-auth-name" title={s.source ? `MCP server (${s.source === "claudeai" ? "claude.ai connector" : `${s.source} settings`})` : "MCP server"}>
            {s.name}
          </span>{" "}
          <span class="dim">needs auth ·</span>{" "}
          <Action s={s} owner={owner} signIn={() => {
            clicked.current.set(s.name, Date.now());
            void call("mcp_sign_in", { server: s.name });
          }} open={() => open(s)} />
          {!here && !s.claude_ai && !s.why_not && auth?.machine && (
            <span class="dim" data-mcp-elsewhere>
              {" "}
              Finish in a browser on {auth.machine}
            </span>
          )}
        </span>
      ))}
    </div>
  );
}

function Action({ s, owner, signIn, open }: { s: McpAuthServer; owner: boolean; signIn: () => void; open: () => void }) {
  if (s.claude_ai) {
    return (
      <a href={s.url ?? undefined} target="_blank" rel="noopener noreferrer" title="A claude.ai connector: sign in to it in claude.ai's settings">
        Sign in on claude.ai <ExternalIcon size="xs" />
      </a>
    );
  }
  if (s.why_not) return <span class="dim">{s.why_not}</span>;
  if (!owner) return <span class="dim">its owner signs in</span>;
  switch (s.phase) {
    case "needs":
      return (
        <Button kind="primary" data-mcp-sign-in onClick={signIn}>
          Sign in
        </Button>
      );
    case "after_turn":
      return <span class="dim">signs in after this turn</span>;
    case "starting":
      return <span class="dim">starting the sign-in…</span>;
    case "open":
      return (
        <Button kind="primary" data-mcp-open onClick={open}>
          Open the sign-in page <ExternalIcon size="xs" />
        </Button>
      );
    case "opened":
      return (
        <>
          <span class="dim">finish signing in in your browser…</span>{" "}
          <Button data-mcp-open onClick={open} title="Open the sign-in page again">
            Open again <ExternalIcon size="xs" />
          </Button>
        </>
      );
  }
}
