// The label that follows the pointer while a pane or tab is dragged, on a
// place and in Machines alike (Arugula #1897).

import { len } from "./geometry";
import "../kit.css";

export function DragLabel({ at }: { at: { label: string; x: number; y: number } | null }) {
  if (!at) return null;
  return (
    <div class="k-drag-ghost" style={{ left: len(at.x + 14), top: len(at.y + 14) }}>
      {at.label}
    </div>
  );
}
