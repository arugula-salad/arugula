// An agent's transcript as an agent block draws it (M6b): its messages,
// thoughts and notes, each tool call a card (its output in a read-only
// terminal if it has colours or redraws its line), and the runs it won't
// remember after Continue folded (#79). The block (./agent.tsx) draws it
// in its log, and the agent panel (app/panel.tsx) draws the same for an
// agent block, a cloud workspace's and Claude Code in a terminal (#1793).

import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import type { PaneId } from "../../shared/proto";
import { palette, TERMINAL_FONT, terminalTheme } from "../../shared/appearance";
import { AgentMessage } from "../../shared/agent-message";
import type { Question } from "../../shared/ask";
import { partsOf } from "../../shared/transcript";

export interface Tool {
  type: "tool";
  id: string;
  /** The agent's name for it (AskUserQuestion), when it says. */
  name?: string;
  title: string;
  kind: string;
  status: string;
  command?: string;
  output: string;
  exit?: number;
  text: string;
  locations: string[];
  questions?: Question[];
  started_ms: number;
  ended_ms?: number;
  forgotten?: boolean;
}

/** #79: an opened conversation's entry off the branch Continue resumes. */
type Mark = { forgotten?: boolean };

export type Entry =
  | ({ type: "user"; text: string; images?: string[]; at_ms: number } & Mark)
  | ({ type: "agent"; text: string; id?: string } & Mark)
  | ({ type: "thought"; text: string; id?: string } & Mark)
  | ({ type: "note"; text: string; at_ms: number } & Mark)
  | Tool;

/** What the block no longer holds, in the agent's and the chat's same
 * words (UI audit #178). */
export function EarlierNote({ n, id }: { n: number; id: PaneId }) {
  return (
    <div class="agent-note">
      {n} earlier {n === 1 ? "entry isn't" : "entries aren't"} shown here: <code>arugula capture %{id}</code> has them.
    </div>
  );
}

export const strip = (s: string) => s.replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, "").replace(/\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g, "");

/** Tool cards older than this many show plain text instead of a terminal. */
const LIVE_TERMINALS = 30;

/** Output only a terminal can draw: escape codes, or a carriage return that
 * overwrites its line. Most has neither (Claude Code's never does), and a
 * `<pre>` draws that for far less: each terminal adds `<style>` tags, which
 * make the browser restyle the whole page, every other block's included. */
const NEEDS_TERMINAL = /\x1b|\r(?!\n)/;

/** A command's output, drawn by a read-only terminal (ANSI and all). */
function Output({ data }: { data: string }) {
  const host = useRef<HTMLDivElement>(null);
  const term = useRef<{ t: Terminal; fit: FitAddon; written: string } | null>(null);
  const lines = Math.min(Math.max(data.split("\n").length, 1), 16);
  useLayoutEffect(() => {
    const t = new Terminal({
      theme: { ...terminalTheme(), background: palette().ui.letterbox },
      disableStdin: true,
      convertEol: true,
      cursorStyle: "underline",
      cursorInactiveStyle: "none",
      fontSize: 12,
      fontFamily: TERMINAL_FONT,
      rows: lines,
      cols: 80,
      scrollback: 2000,
    });
    const fit = new FitAddon();
    t.loadAddon(fit);
    t.open(host.current!);
    term.current = { t, fit, written: "" };
    const resize = () => {
      const d = fit.proposeDimensions();
      if (d && d.cols > 0) t.resize(d.cols, t.rows);
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(host.current!);
    return () => {
      ro.disconnect();
      t.dispose();
      term.current = null;
    };
  }, []);
  useEffect(() => {
    const cur = term.current;
    if (!cur) return;
    if (cur.t.rows !== lines) cur.t.resize(cur.t.cols, lines);
    if (data.startsWith(cur.written)) {
      cur.t.write(data.slice(cur.written.length));
    } else {
      cur.t.reset();
      cur.t.write(data);
    }
    cur.written = data;
  }, [data, lines]);
  return <div class="agent-output" ref={host} />;
}

/** A command's output with no terminal: scrolled to its end, as a terminal
 * is, by the box's reversed column rather than by measuring it. */
function PlainOutput({ data }: { data: string }) {
  return (
    <pre class="agent-tool-text agent-tool-tail">
      <span>{data}</span>
    </pre>
  );
}

function ToolCard({ t, live, openAt, folded }: { t: Tool; live: boolean; openAt?: (path: string) => void; folded?: boolean }) {
  const [open, setOpen] = useState(!folded);
  const icon = t.name === "AskUserQuestion" ? "?" : { execute: "$", edit: "✎", read: "◱", delete: "✕", move: "→", search: "⌕", fetch: "↓", think: "…" }[t.kind] ?? "⚙";
  const body = t.output || t.text;
  // Every update draws every card: look through the output, or strip it, once.
  const terminal = useMemo(() => NEEDS_TERMINAL.test(t.output), [t.output]);
  const plain = useMemo(() => (terminal ? strip(t.output) : t.output), [terminal, t.output]);
  return (
    <div class={`agent-tool ${t.status}${live && terminal ? " agent-tool-term" : ""}`} data-tool={t.id}>
      <button class="agent-tool-head" onClick={() => setOpen(!open)} aria-expanded={open}>
        <span class="agent-tool-icon">{icon}</span>
        <span class="agent-tool-title">{t.title || t.kind || "tool"}</span>
        <span class={`agent-tool-status ${t.status}`}>
          {t.status === "in_progress" ? "running" : t.status}
          {t.exit != null && t.exit !== 0 ? ` (exit ${t.exit})` : ""}
        </span>
      </button>
      {open && (
        <>
          {t.command && t.command !== t.title && <pre class="agent-tool-cmd">$ {t.command}</pre>}
          {t.locations.length > 0 && (
            <div class="agent-tool-locs">
              {t.locations.map((l) => (
                <span key={l} class="agent-tool-loc">
                  {l}
                  {openAt && " "}
                  {openAt && (
                    <button class="link" data-open-file={l} title={`Open ${l}`} onClick={() => openAt(l)}>
                      Open file
                    </button>
                  )}{" "}
                </span>
              ))}
            </div>
          )}
          {t.output ? (
            live && terminal ? <Output data={t.output} /> : <PlainOutput data={plain} />
          ) : body ? (
            <pre class="agent-tool-text">{body}</pre>
          ) : null}
        </>
      )}
    </div>
  );
}

/**
 * The entries, with each run the agent won't remember after Continue (#79)
 * folded under the note the daemon puts before it.
 */
function rows(entries: Entry[], show: (e: Entry, i: number) => ComponentChildren): ComponentChildren[] {
  const out: ComponentChildren[] = [];
  for (let i = 0; i < entries.length; i++) {
    const e = entries[i];
    const next = entries[i + 1];
    if (!e.forgotten && !(e.type === "note" && next?.forgotten)) {
      out.push(show(e, i));
      continue;
    }
    const label = e.forgotten ? "Not in what it remembers" : e.text;
    const run: ComponentChildren[] = [];
    let j = e.forgotten ? i : i + 1;
    for (; j < entries.length && entries[j].forgotten; j++) run.push(show(entries[j], j));
    out.push(
      <details key={`forgotten-${i}`} class="agent-forgotten">
        <summary>
          {label} <span class="agent-forgotten-n">({run.length === 1 ? "1 entry" : `${run.length} entries`})</span>
        </summary>
        {run}
      </details>,
    );
    i = j - 1;
  }
  return out;
}

/** The log of `entries`: `from` earlier ones the block no longer holds
 * (`id`'s), `skip` leaves one out where something else says it, `image`
 * draws a picture sent with a message, `openAt` opens a tool call's file.
 * `folded`: its tool calls start as their one line (the panel's narrow
 * column). `said` (surfacesFor's transcript) leaves the tool calls out. */
export function AgentLog({
  entries,
  from = 0,
  id,
  skip,
  image,
  openAt,
  folded,
  said,
}: {
  entries: Entry[];
  from?: number;
  id: PaneId;
  skip?: (e: Entry, i: number) => boolean;
  image?: (name: string) => ComponentChildren;
  openAt?: (path: string) => void;
  folded?: boolean;
  said?: boolean;
}) {
  const tools = entries.filter((e) => e.type === "tool");
  const liveFrom = tools.length > LIVE_TERMINALS ? (tools[tools.length - LIVE_TERMINALS] as Tool).id : null;
  let live = liveFrom === null;
  return (
    <>
      {from > 0 && <EarlierNote n={from} id={id} />}
      {rows(entries, (e, i) => {
        if (e.type === "tool" && e.id === liveFrom) live = true;
        if (skip?.(e, i)) return null;
        switch (e.type) {
          case "user":
            return (
              <div key={i} class="agent-user">
                {e.text}
                {e.images?.length && image ? <div class="agent-images">{e.images.map(image)}</div> : null}
              </div>
            );
          case "agent":
            return <AgentMessage key={i} text={e.text} />;
          case "thought":
            return <AgentMessage key={i} text={e.text} thought />;
          case "note":
            return (
              <div key={i} class="agent-note">
                {e.text}
              </div>
            );
          case "tool":
            return said ? null : <ToolCard key={e.id} t={e} live={live} openAt={openAt} folded={folded} />;
        }
      })}
    </>
  );
}

/** A tool call's line in an agent block's Markdown: `**Read** \`x.ts\` (completed, exit 0)`. */
const TOOL_LINE = /^\*\*([^*\n]+)\*\* `([^`\n]*)` \(([^,)\n]*)(?:, exit (-?\d+))?\)/;

/** Entries from an agent block's Markdown (`capture --text`'s), where the
 * machine gives no entries (an older one, or a cloud workspace's last
 * answer): its prose as the agent's, each tool call a card. */
export function entriesOf(markdown: string): Entry[] {
  return partsOf(markdown).map((p, i): Entry => {
    if (p.kind === "prose") return { type: "agent", text: p.text };
    const m = TOOL_LINE.exec(p.line);
    const text = p.body.replace(/^ {0,3}(`{3,}|~{3,}).*$/gm, "").trim();
    return { type: "tool", id: `md-${i}`, title: m?.[2] ?? p.line, kind: m?.[1]?.toLowerCase() ?? "", status: m?.[3] ?? "", ...(m?.[4] ? { exit: Number(m[4]) } : {}), output: "", text, locations: [], started_ms: 0 };
  });
}
