// The work sections' frame (One layout, Arugula #2465; Doc
// pdc_890db0d03e973e15d14c5cde9f33fa4e, principles 1, 3, 5 and 8): boards,
// cards, issues, Docs, the Inbox and Settings share one shape, left to
// right: the list (the thing's siblings, #2467's; none yet), the thing, and
// the agent column. The Overview, Chat and Machines keep their own.
//
// The agent column is the same in every one of them: 360 px below a
// 1440 px window and 420 px from 1440 up (kit.css, `--panel-w`), never
// dragged, folded or stepped. It shows whoever is in charge of the thing
// (a board's lead, a card's worker, a Doc's writer, an ask's asker) in
// front, beside the chief of staff's tab, and the chief of staff (✦) when
// nobody is. Its `top` is what sits over the panel: ✦'s strip (#2466).
// Under 1000 px the thing and the column stack, as the panel did; how the
// frame folds by width is #2469's.

import type { ComponentChildren } from "preact";
import { frontOf, panelKey, usePanel, type PanelTarget } from "./panel";

export interface AgentColumnProps {
  /** The project whose chief of staff is the column's first tab. */
  project: string;
  /** Whoever is in charge of the thing: in front. None: the chief of staff. */
  charge?: PanelTarget | null;
  /** One more, peeked beside it (a card's worker from a board, `j`/`k`): in front while it's there. */
  visitor?: PanelTarget | null;
  /** The tab in front when the place keeps its own (a panelKey, or CHIEF_KEY); undefined: the visitor, else whoever is in charge. */
  current?: string;
  onPick?: (key: string) => void;
  /** A visitor's ×. */
  onClose?: (key: string) => void;
  /** Over the panel: ✦'s strip (#2466). */
  top?: ComponentChildren;
}

/** The agent column, where the page has an agent panel (the app's, over its machines); null where it has none. */
export function AgentColumn({ project, charge, visitor, current, onPick, onClose, top, ...data }: AgentColumnProps & { [d: `data-${string}`]: unknown }) {
  const AgentPanel = usePanel();
  if (!AgentPanel) return null;
  const targets = [charge, visitor].filter((t): t is PanelTarget => !!t);
  return (
    <div class="k-agent-col" data-agent-column data-agent-charge={charge ? panelKey(charge) : "chief"} {...data}>
      {top}
      <AgentPanel project={project} targets={targets} current={frontOf(charge, visitor, current)} onPick={onPick} onClose={onClose} />
    </div>
  );
}

/** A work section: its list (none yet), the thing, then its agent column. */
export function WorkFrame({ list, agent, class: cls, children, ...data }: { list?: ComponentChildren; agent: ComponentChildren; class?: string; children: ComponentChildren } & { [d: `data-${string}`]: unknown }) {
  return (
    <div class={["k-work", list ? "has-list" : "", cls].filter(Boolean).join(" ")} data-work-frame {...data}>
      {list && (
        <div class="k-work-list" data-work-list>
          {list}
        </div>
      )}
      <div class="k-work-thing" data-work tabIndex={-1}>
        {children}
      </div>
      {agent}
    </div>
  );
}
