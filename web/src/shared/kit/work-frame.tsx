// The work sections' frame (One layout, Arugula #2465; Doc
// pdc_890db0d03e973e15d14c5cde9f33fa4e, principles 1, 3, 4, 5 and 8):
// boards, cards, issues, Docs, the Inbox and Settings share one shape, left
// to right: the list (the thing's siblings, ./work-list, #2467), the thing,
// and the agent column. The Overview, Chat and Machines keep their own.
//
// The agent column is the same in every one of them: 360 px below a
// 1440 px window and 420 px from 1440 up (kit.css, `--panel-w`), never
// dragged, folded or stepped. At its top is the chief of staff's strip
// (Arugula #2466, `PlatformApi.ChiefStrip`): ✦'s latest line and a badge
// when it needs you, always there, never closed. Under it the panel shows
// whoever is in charge of the thing (a board's lead, a card's worker, a
// Doc's writer, an ask's asker), with no ✦ tab: a click on the strip (or
// `s`) opens ✦'s conversation in the panel, in place, and another goes
// back. When nobody is in charge, the strip heads the column over ✦'s
// conversation: it fills it. Under 1000 px the thing and the column stack,
// as the panel did, and on a phone the strip goes to the top of the screen
// (platform.css); how the frame folds by width is #2469's. Until the phone
// layout (#2477), a phone's column folds as the panel did before (Arugula
// #2480): its collapse button leaves a bar at the foot that opens it again,
// the strip staying at the top. A Doc's starts folded.

import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import { control } from "../controls";
import { useBindings } from "../keys";
import { usePlatformApi } from "../platform-api";
import { ChevronIcon } from "../ui/icons";
import { usePhone } from "../ui/hooks";
import { escapeTaken } from "../ui/menu";
import { dialogUp } from "../ui/modal";
import { openList } from "./list-fold";
import { CHIEF_KEY, frontOf, panelKey, usePanel, type PanelTarget } from "./panel";
import { useListFolded } from "./work-list";

/** The chief of staff's strip (`PlatformApi.ChiefStrip`). */
export interface ChiefStripProps {
  project: string;
  /** Its conversation is what the column's panel shows now. */
  open: boolean;
  /** Nobody else is in charge: the strip heads the column, over its conversation, with nothing to go back to. */
  fills: boolean;
  /** Who is in charge, as the strip says "Back to …" while it's open over them. */
  back?: string;
  /** A click: open it in place, or, open over whoever is in charge, back to them. */
  onToggle: () => void;
}

export interface AgentColumnProps {
  /** The project whose chief of staff heads the column. */
  project: string;
  /** Whoever is in charge of the thing: in front. None: the chief of staff. */
  charge?: PanelTarget | null;
  /** One more, peeked beside it (a card's worker from a board, `j`/`k`): in front while it's there. */
  visitor?: PanelTarget | null;
  /** The tab in front when the place keeps its own (a panelKey, or CHIEF_KEY); undefined: the visitor, else whoever is in charge. */
  current?: string;
  /** A tab picked, or the strip (CHIEF_KEY). Without it the column keeps what's in front itself. */
  onPick?: (key: string) => void;
  /** A visitor's ×. */
  onClose?: (key: string) => void;
  /** On a phone, it starts as the bar at the foot (a Doc's). */
  folded?: boolean;
}

/** What a target's tab is called, for the strip's "Back to …". */
const nameOf = (t: PanelTarget) => (t.kind === "agent" ? (t.label ?? t.title) : t.title) || undefined;

/** The agent column, where the page has an agent panel (the app's, over its machines); null where it has none. */
export function AgentColumn({ project, charge, visitor, current, onPick, onClose, folded, ...data }: AgentColumnProps & { [d: `data-${string}`]: unknown }) {
  const AgentPanel = usePanel();
  const { ChiefStrip } = usePlatformApi();
  // What's in front where the place keeps nothing of its own: reset as who's in charge changes.
  const [own, setOwn] = useState<string | undefined>(undefined);
  const phone = usePhone();
  const [shut, setShut] = useState(!!folded);
  const chargeKey = charge ? panelKey(charge) : undefined;
  const visitorKey = visitor ? panelKey(visitor) : undefined;
  useEffect(() => setOwn(undefined), [chargeKey, visitorKey]);
  if (!AgentPanel) return null;
  const targets = [charge, visitor].filter((t): t is PanelTarget => !!t);
  const pick = (key: string) => (onPick ? onPick(key) : setOwn(key));
  const front = frontOf(charge, visitor, onPick ? current : (own ?? current));
  const fills = targets.length === 0;
  const open = fills || front === undefined || front === CHIEF_KEY;
  // Back to the visitor while there is one, else whoever is in charge.
  const backTo = visitor ?? charge;
  // Folded on a phone only: at 700 px and up the column is always open.
  const bar = phone && shut;
  return (
    <div class="k-agent-col" data-agent-column data-agent-charge={charge ? panelKey(charge) : "chief"} data-agent-folded={bar ? "" : undefined} {...data}>
      {ChiefStrip && (
        <ChiefStrip
          project={project}
          open={open}
          fills={fills}
          back={backTo ? nameOf(backTo) : undefined}
          onToggle={() => {
            setShut(false);
            if (!fills) pick(open && !bar ? panelKey(backTo!) : CHIEF_KEY);
          }}
        />
      )}
      {bar ? (
        <button type="button" class="k-panel-strip" aria-label="Open the agent panel" title="Open the agent panel" data-panel-open onClick={() => setShut(false)}>
          <ChevronIcon dir="up" size="sm" />
        </button>
      ) : (
        <AgentPanel project={project} strip={!!ChiefStrip} targets={targets} current={open ? CHIEF_KEY : front} onPick={pick} onClose={onClose} onFold={phone ? () => setShut(true) : undefined} />
      )}
    </div>
  );
}

/** A work section: its list (a `WorkList`), the thing, then its agent
 * column. Esc opens a folded list, after anything open on the page had it
 * (a menu, a dialog, a field, the page's own) and before the back stack.
 * `ownFocus`: the thing keeps its own (a board's desk, whose panes say
 * which has the keys), so the frame's thing takes none of a click's.
 * `keepOpen`: the window's width doesn't fold its list (Settings, the Inbox). */
export function WorkFrame({ list, agent, ownFocus, keepOpen, class: cls, children, ...data }: { list?: ComponentChildren; agent: ComponentChildren; ownFocus?: boolean; keepOpen?: boolean; class?: string; children: ComponentChildren } & { [d: `data-${string}`]: unknown }) {
  const folded = useListFolded(keepOpen);
  const on = !!list && !!folded;
  useBindings([{ ...control("work.list-open"), when: (e) => on && !escapeTaken(e) && !dialogUp(), run: () => openList() }], [on]);
  return (
    <div class={["k-work", list ? "has-list" : "", cls].filter(Boolean).join(" ")} data-work-frame data-list={list ? (folded ? "folded" : "open") : undefined} {...data}>
      {list}
      <div class="k-work-thing" data-work={ownFocus ? undefined : true} tabIndex={ownFocus ? undefined : -1}>
        {children}
      </div>
      {agent}
    </div>
  );
}
