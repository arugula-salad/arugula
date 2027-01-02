// + Pane on a board and the Overview (Arugula #1589): Open anything
// (#1602, ../open-anything/) over what a place's pane can show, and where
// it goes (right of or below the pane you're in, or a tab of its own),
// said before it opens. What the place has itself comes first in its kind.

import { useState } from "preact/hooks";
import type { LayoutEdge, LayoutNewPane } from "../proto";
import { Choice } from "../kit/field";
import { SideSheet } from "../ui/side-sheet";
import { OpenAnything } from "../open-anything/picker";
import { usePlaceSources, type Own } from "../open-anything/place";

export type { Own };

export type Where = { beside: string | null; edge: LayoutEdge } | { tab: "new" };

type Place = "right" | "below" | "tab";

export function AddPaneSheet({ project, own, here, place: at, near, close, add, tabs = true }: { project: string; own?: Own; /** The board it's on, not offered. */ here?: string; /** The place's layout key: a shell started here is its (Arugula #1863). */ place: string; near: { id: string; title: string } | null; close: () => void; add: (pane: LayoutNewPane, where: Where) => void; /** Whether it offers a tab of its own: not on a computer's Overview, which shows no tabs (Arugula #2475). */ tabs?: boolean }) {
  const [place, setPlace] = useState<Place>("right");
  const sources = usePlaceSources(project, own, here, at);
  const pick = (pane: LayoutNewPane) => {
    add(pane, place === "tab" ? { tab: "new" } : { beside: near?.id ?? null, edge: place === "below" ? "bottom" : "right" });
    close();
  };
  const where = near ? `${place === "below" ? "Below" : "Right of"} ${near.title}` : "Beside what's open";
  const places = [
    { id: "right" as const, label: near ? `Right of ${near.title}` : "Right" },
    { id: "below" as const, label: near ? `Below ${near.title}` : "Below" },
    ...(tabs ? [{ id: "tab" as const, label: "A tab of its own" }] : []),
  ];
  return (
    <SideSheet title="Add a pane" subtitle={place === "tab" ? "In a tab of its own" : where} close={close} class="add-pane-sheet" root={{ "data-add-pane-sheet": true }}>
      <OpenAnything sources={sources} pick={pick}>
        <Choice label="Where it goes" options={places} value={place} onChange={setPlace} />
      </OpenAnything>
    </SideSheet>
  );
}
