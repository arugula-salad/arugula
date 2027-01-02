// The work sections' list (One layout, P2, Arugula #2467), the first of
// ./work-frame's parts. The list is the thing's siblings, kit Rows, the open one selected
// and the ones that want you first (P9). It folds to a strip (./list-fold:
// `↵` and the window's width fold it, #2468 and #2469), and a click on the
// strip or Esc opens it again. Its rows are the ladder's (./ladder): `j` `k`
// and `↵` in it, `[` `]` and `n` beside it. Under 900 px, open, it's the one
// part on screen (./width), and a row's click folds it to show the thing.

import { Fragment } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { keysChanged } from "../keys";
import { ChevronIcon } from "../ui/icons";
import { Kbd } from "./kbd";
import { focusList, listRows, takeFocus } from "./ladder";
import { useFrameFold } from "./frame-fold";
import { foldList, listFolded, onListFold, openList, type FoldReason } from "./list-fold";
import { Row } from "./row";
import { inGroups, type Sibling } from "./siblings";
import { Surface } from "./surface";
import { widthFoldsList } from "./width";
import "./kit.css";

export type { Sibling } from "./siblings";

/** Why the frame's list is folded, or null, kept current; and whether,
 * open, it flies over the thing. At mid widths the width's fold is only the
 * list's when someone other than ✦ is in the agent column (P11): with ✦
 * there, or no column, ✦ folds and the list stays (Settings, a plain issue,
 * a Doc nobody writes, an ask from ✦). Opened over that fold (its strip,
 * Esc), it goes over the thing, as the folded column does, and the thing
 * keeps its width. */
export function useListFold(): { folded: FoldReason | null; flies: boolean } {
  const { fold, column } = useFrameFold();
  const [folded, setFolded] = useState(listFolded);
  useEffect(() => {
    setFolded(listFolded());
    return onListFold(() => setFolded(listFolded()));
  }, []);
  const width = widthFoldsList(fold, column);
  return { folded: folded === "width" && !width ? null : folded, flies: fold === "mid" && width && folded === null };
}

/** Why the frame's list is folded, or null (`useListFold`). */
export const useListFolded = () => useListFold().folded;

/** The list column: a head naming the siblings (a link to their own page),
 * then a row each. `go` follows a row's link without a reload. */
export function WorkList({
  label,
  all,
  items,
  current,
  empty,
  go,
  ...data
}: {
  /** What the rows are: "Boards", "Docs", "Open issues". */
  label: string;
  /** The siblings' own page, the head's link. */
  all?: string;
  /** Null while they're read. */
  items: Sibling[] | null;
  /** The open one's key. */
  current?: string;
  /** Said when there are none. */
  empty?: string;
  go: (e: MouseEvent, href: string) => void;
} & { [d: `data-${string}`]: unknown }) {
  const { folded, flies } = useListFold();
  const { fold } = useFrameFold();
  const body = useRef<HTMLDivElement>(null);
  // Over the thing, a click anywhere else folds it again.
  useEffect(() => {
    if (!flies) return;
    const away = (e: PointerEvent) => !body.current?.closest("[data-work-list]")?.contains(e.target as Node) && foldList("width");
    addEventListener("pointerdown", away, true);
    return () => removeEventListener("pointerdown", away, true);
  }, [flies]);
  const groups = items ? inGroups(items) : null;
  const rows = groups?.flatMap((g) => g.rows) ?? null;
  const needs = rows?.filter((r) => r.need).length ?? 0;
  // The open one in view, once the rows are there; focus on it when Esc
  // came up from the thing to a folded list (the ladder, #2468).
  useLayoutEffect(() => {
    if (folded) return;
    if (takeFocus("list")) focusList();
    if (!current) return;
    const el = body.current?.querySelector<HTMLElement>(`[data-work-row="${CSS.escape(current)}"]`);
    el?.scrollIntoView?.({ block: "nearest" });
  }, [folded, current, !!rows]);
  // The rows `[` `]` and `n` walk, and how one opens.
  const order = rows?.map((r) => `${r.key}${r.need ? "!" : ""}`).join() ?? "";
  const now = useRef({ rows, go });
  now.current = { rows, go };
  useLayoutEffect(() => {
    if (!rows) return;
    const open = (r: Sibling) => {
      // The row as it is now: its onOpen may have been drawn since.
      const row = now.current.rows?.find((x) => x.key === r.key) ?? r;
      return row.onOpen ? row.onOpen(new MouseEvent("click")) : now.current.go(new MouseEvent("click"), row.href);
    };
    const off = listRows({ rows, current, open });
    keysChanged();
    return () => (off(), keysChanged());
  }, [order, current]);
  if (folded)
    return (
      <nav class="k-work-list is-folded" aria-label={label} data-work-list="folded" {...data}>
        <button type="button" class="k-work-strip" aria-label={`Open ${label}`} title={`Open ${label} (Esc)`} data-work-strip onClick={() => openList()}>
          <ChevronIcon dir="right" size="sm" />
          <Kbd keys="esc" />
          {needs ? (
            <span class="k-needs k-work-strip-needs" title={`${needs} want you`} data-work-strip-needs={needs}>
              {needs}
            </span>
          ) : null}
        </button>
      </nav>
    );
  return (
    <Surface kind="section" as="section" class="k-work-list" aria-label={label} data-work-list="open" {...data}>
      <div class="k-work-list-head">
        {all ? (
          <a href={all} onClick={(e) => go(e, all)} data-work-list-all>
            {label}
          </a>
        ) : (
          <span>{label}</span>
        )}
        {rows ? <span class="m-meta">{rows.length}</span> : null}
      </div>
      <div ref={body} class="k-work-list-rows">
        {rows === null ? (
          <p class="m-meta">Loading…</p>
        ) : rows.length === 0 ? (
          <p class="m-meta">{empty ?? "Nothing here"}</p>
        ) : (
          groups!.map((g) => (
            <Fragment key={g.group ?? ""}>
              {g.group !== undefined && (
                <p class="k-work-list-group m-meta" data-work-group={g.group}>
                  {g.group}
                </p>
              )}
              {g.rows.map((r) => (
                <div key={r.key}>
                  <Row
                    kind={r.key === current ? "selected" : r.need ? "need" : "plain"}
                    mark={r.mark}
                    label={r.label}
                    title={r.title}
                    meta={r.meta}
                    href={r.href}
                    onClick={(e) => {
                      // One part at a time, or over the thing: the row opens in the thing, the list folded.
                      if (fold === "one" || flies) foldList("width");
                      return r.onOpen ? r.onOpen(e) : go(e, r.href);
                    }}
                    data-work-row={r.key}
                    data-work-need={r.need || undefined}
                  />
                </div>
              ))}
            </Fragment>
          ))
        )}
      </div>
    </Surface>
  );
}
