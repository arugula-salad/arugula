// File blocks (M11): one file on the block's machine, read-only, in the
// follow view's CodeMirror (highlighting, line numbers, the palette's
// colours), with its line marked. The daemon follows the file while
// someone draws it; edits replace only what changed, so where you've
// scrolled stays put, and the view scrolls to the line only when someone
// moves it there.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Client } from "../client";
import type { CodeView } from "./code";
import { registerView, type ViewProps } from "./view";
import { BlockError, BlockLoading, EmptyState } from "./block-states";
import { editFile } from "./diff";
import { Chip } from "../../shared/ui/state-chip";
import { Bar } from "../../shared/ui/bar";

const KB = (n: number) => (n < 1024 ? `${n} B` : `${Math.round(n / 1024)} KB`);

function FileBlock({ client, id, state: s }: ViewProps<"file"> & { client: Client }) {
  const box = useRef<HTMLDivElement>(null);
  const code = useRef<CodeView | null>(null);
  const shown = useRef({ path: "", rev: -1, jump: -1 });
  const [ready, setReady] = useState(false);

  useEffect(() => {
    let dead = false;
    void import("./code").then(({ CodeView }) => {
      if (dead || !box.current) return;
      code.current = new CodeView(box.current, "read-only");
      setReady(true);
    });
    return () => {
      dead = true;
      code.current?.destroy();
      code.current = null;
    };
  }, []);

  useEffect(() => {
    const c = code.current;
    if (!c || !s || s.error || s.binary) return;
    const path = s.real ?? s.path;
    const was = shown.current;
    if (was.path !== path) c.open(path, s.text);
    else if (was.rev !== s.rev) c.replace(s.text);
    c.mark(s.line);
    if (s.line && (was.jump !== s.jump || was.path !== path)) c.goto(s.line);
    shown.current = { path, rev: s.rev, jump: s.jump };
  }, [ready, s?.rev, s?.jump, s?.line, s?.real, s?.path, s?.error, s?.binary]);

  const machine = client.machine(id);
  const path = s ? (s.real ?? s.path) : "";
  const slash = path.lastIndexOf("/");
  const problem = s?.error ?? (s?.binary ? `A binary file (${KB(s.size)})` : null);
  return (
    <div class="review" data-file-block={id}>
      <Bar sub class="review-bar">
        <span class="review-path" title={path}>
          <b>{path.slice(slash + 1)}</b>
          {s?.line ? <span class="dim">:{s.line}</span> : null} <span class="dim">{path.slice(0, slash)}</span>
        </span>
        {machine && (
          <Chip kind="tag" tone="info" class="chip-gap" title={`On ${machine.name ?? machine.sprite}, a throwaway VM`}>
            VM
          </Chip>
        )}
        {s?.truncated && <span class="dim" title={`${KB(s.size)}: only the start is shown`}>first {KB(s.text.length)}</span>}
        {s && !s.error && !client.state?.roles && (
          <button class="link" data-open-editor title={`Open ${path} in your editor (Settings › Editor)`} onClick={() => editFile(client, id, path, s.line)}>
            Open in editor
          </button>
        )}
        {!s?.error && (
          <span class={`review-live ${s?.watching ? "on" : ""}`} title={s?.watching ? "Updates as the file changes" : "Not watching: nobody's looking"}>
            {s?.watching ? "live" : "paused"}
          </span>
        )}
      </Bar>
      {problem && (
        s?.error ? <BlockError title="Can't show this file" detail={s.error} /> : <EmptyState title={`${problem}.`} />
      )}
      {!s || (s.loading && !s.text) ? <BlockLoading what={s?.name ?? "the file"} /> : null}
      <div class="file-code" ref={box} style={problem || !s || (s.loading && !s.text) ? { display: "none" } : undefined} />
    </div>
  );
}

registerView("file", {
  Body: FileBlock,
  title: (s) => `${s.name}${s.line ? `:${s.line}` : ""}`,
  text: (s) => s.text,
  focus: (host) => host.querySelector<HTMLElement>(".cm-content")?.focus({ preventScroll: true }),
});
