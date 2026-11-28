// + Pane on a board and the Overview (Arugula #1589), as Machines' Add a
// pane drawer: what it shows, grouped (the place's rooms, its Docs, its PRs,
// its rows, its runs) with a filter, and where it goes (right of or below
// the pane you're in, or a tab of its own), said before it opens.

import { useEffect, useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import type { LayoutEdge, LayoutNewPane } from "../proto";
import { Choice } from "../kit/field";
import { Row } from "../kit/row";
import { SideSheet } from "../ui/side-sheet";

/** One thing + Pane can show. `pane` makes it when it's picked (a board's channel is made the first time). */
export interface PaneChoice {
  id: string;
  label: string;
  meta?: string;
  pane: LayoutNewPane | (() => Promise<LayoutNewPane | null>);
}

/** A group of choices; null while they're read. */
export interface PaneGroup {
  title: string;
  /** The kind word on each of its rows. */
  kind: string;
  choices: PaneChoice[] | null;
  /** Said when it has none. */
  none: string;
}

export type Where = { beside: string | null; edge: LayoutEdge } | { tab: "new" };

type Place = "right" | "below" | "tab";

export function AddPaneSheet({ groups, near, close, add }: { groups: PaneGroup[]; near: { id: string; title: string } | null; close: () => void; add: (pane: LayoutNewPane, where: Where) => void }) {
  const [q, setQ] = useState("");
  const [place, setPlace] = useState<Place>("right");
  const [busy, setBusy] = useState(false);
  useEffect(() => setBusy(false), [groups]);
  const match = (c: PaneChoice) => !q.trim() || `${c.label} ${c.meta ?? ""}`.toLowerCase().includes(q.trim().toLowerCase());
  const pick = async (c: PaneChoice) => {
    setBusy(true);
    const pane = typeof c.pane === "function" ? await c.pane() : c.pane;
    if (pane) add(pane, place === "tab" ? { tab: "new" } : { beside: near?.id ?? null, edge: place === "below" ? "bottom" : "right" });
    close();
  };
  const where = near ? `${place === "below" ? "Below" : "Right of"} ${near.title}` : "Beside what's open";
  const places = [
    { id: "right" as const, label: near ? `Right of ${near.title}` : "Right" },
    { id: "below" as const, label: near ? `Below ${near.title}` : "Below" },
    { id: "tab" as const, label: "A tab of its own" },
  ];
  const body: ComponentChildren[] = groups.map((g) => {
    const shown = (g.choices ?? []).filter(match);
    return (
      <section key={g.title} class="add-pane-group" data-add-pane-group={g.kind}>
        <h3 class="m-meta">{g.title}</h3>
        {g.choices === null ? (
          <p class="m-meta">Reading…</p>
        ) : shown.length === 0 ? (
          <p class="m-meta">{g.choices.length ? "None match." : g.none}</p>
        ) : (
          shown.map((c) => <Row key={c.id} label={g.kind} title={c.label} meta={c.meta ? [c.meta] : undefined} inert={busy} onClick={() => void pick(c)} data-board-add-pane={c.id} />)
        )}
      </section>
    );
  });
  return (
    <SideSheet title="Add a pane" subtitle={place === "tab" ? "In a tab of its own" : where} close={close} class="add-pane-sheet" root={{ "data-add-pane-sheet": true }}>
      <input type="search" value={q} placeholder="Filter" aria-label="Filter what to show" autoFocus data-add-pane-filter onInput={(e) => setQ(e.currentTarget.value)} />
      <Choice label="Where it goes" options={places} value={place} onChange={setPlace} />
      {body}
    </SideSheet>
  );
}
