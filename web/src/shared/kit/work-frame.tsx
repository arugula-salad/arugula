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
// conversation: it fills it.
//
// By the window's width (P11, Arugula #2469, ./width): from 1200 px all
// four parts show. From 900 to 1200, with ✦ filling the column, the column
// folds to a strip and the list stays; with anyone else in charge, the list
// folds. Under 900 it's one part at a time: the list alone while it's open,
// else the thing, its list and its agent strips beside it. A folded column's
// strip (or `↵`, or `s`) opens it over the thing, and Esc back to the thing
// folds it again. On a phone the strip goes to the top of the screen
// (platform.css), and until the phone layout (#2477) the column folds as
// the panel did before (Arugula #2480): its collapse button leaves a bar at
// the foot that opens it again, the strip staying at the top. A Doc's
// starts folded.

import { createContext, type ComponentChildren } from "preact";
import { useContext, useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { control } from "../controls";
import { keysChanged, typingIn, useBindings } from "../keys";
import { usePlatformApi } from "../platform-api";
import { ChevronIcon } from "../ui/icons";
import { usePhone } from "../ui/hooks";
import { escapeTaken } from "../ui/menu";
import { dialogUp } from "../ui/modal";
import { Keybar } from "./frame/footer";
import { focusAgent, focusList, focusNext, focusThing, focusedRow, hasList, hasNeed, listFrame, moveInList, nextNeed, openRow, rungOf, step, takeFocus, type Rung } from "./ladder";
import { FrameFoldContext, useAgentFlown, useFold, useFrameFold, type Column } from "./frame-fold";
import { foldList, openList } from "./list-fold";
import { CHIEF_KEY, frontOf, panelKey, usePanel, type PanelTarget } from "./panel";
import { useListFold } from "./work-list";
import { agentFlown, agentFolds, openAgent, shutAgent } from "./width";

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
  const { fold, setColumn } = useFrameFold();
  const flown = useAgentFlown();
  const col = useRef<HTMLDivElement>(null);
  const chargeKey = charge ? panelKey(charge) : undefined;
  const visitorKey = visitor ? panelKey(visitor) : undefined;
  useEffect(() => setOwn(undefined), [chargeKey, visitorKey]);
  const fills = !charge && !visitor;
  // The frame folds its list by who's here (P11).
  useLayoutEffect(() => {
    if (!AgentPanel) return;
    setColumn(fills ? "chief" : "other");
    return () => setColumn("none");
  }, [fills, !!AgentPanel]);
  const strip = agentFolds(fold, fills);
  // Unfolded by the width, it's the column again.
  useEffect(() => void (!strip && agentFlown() && shutAgent()), [strip]);
  // Opened over the thing (its strip, `↵`, `s`), its panel has the keys, once it has drawn.
  useEffect(() => {
    if (!strip || !flown) return;
    let tries = 20;
    let frame = 0;
    const focus = () => {
      const p = col.current?.querySelector<HTMLElement>("[data-kit=panel]");
      if (p) p.focus();
      else if (tries-- > 0) frame = requestAnimationFrame(focus);
    };
    focus();
    return () => cancelAnimationFrame(frame);
  }, [strip, flown]);
  // Open over the thing, a click anywhere else folds it.
  useEffect(() => {
    if (!strip || !flown) return;
    const away = (e: PointerEvent) => !col.current?.contains(e.target as Node) && !(e.target as Element).closest?.(MENUS) && !dialogUp() && shutAgent();
    addEventListener("pointerdown", away, true);
    return () => removeEventListener("pointerdown", away, true);
  }, [strip, flown]);
  const targets = [charge, visitor].filter((t): t is PanelTarget => !!t);
  const pick = (key: string) => (onPick ? onPick(key) : setOwn(key));
  const front = frontOf(charge, visitor, onPick ? current : (own ?? current));
  const open = fills || front === undefined || front === CHIEF_KEY;
  // Back to the visitor while there is one, else whoever is in charge.
  const backTo = visitor ?? charge;
  /** Open the folded column over the thing, `key` in front. */
  const fly = (key?: string) => {
    if (key && !fills) pick(key);
    openAgent();
  };
  // Folded, `s` opens it on ✦ (open, the panel has its own).
  useBindings(strip && !flown ? [{ ...control("panel-staff"), run: () => fly(CHIEF_KEY) }] : [], [strip, flown, fills]);
  if (!AgentPanel) return null;
  // Folded on a phone only: at 700 px and up the column is always open.
  const bar = phone && shut;
  const column = ChiefStrip && (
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
  );
  const panel = bar ? (
    <button type="button" class="k-panel-strip" aria-label="Open the agent panel" title="Open the agent panel" data-panel-open onClick={() => setShut(false)}>
      <ChevronIcon dir="up" size="sm" />
    </button>
  ) : (
    <AgentPanel project={project} strip={!!ChiefStrip} targets={targets} current={open ? CHIEF_KEY : front} onPick={pick} onClose={onClose} onFold={phone ? () => setShut(true) : undefined} />
  );
  if (strip) {
    const who = backTo ? nameOf(backTo) : undefined;
    return (
      <div ref={col} class={flown ? "k-agent-col is-folded is-flown" : "k-agent-col is-folded"} data-agent-column data-agent-charge={charge ? panelKey(charge) : "chief"} data-agent-fold={flown ? "fly" : "strip"} {...data}>
        <div class="k-agent-strip" data-agent-strip>
          <button type="button" class="k-agent-strip-chief" aria-label="Open your chief of staff" title="Your chief of staff (s)" aria-expanded={flown && open} data-agent-strip-chief onClick={() => (flown && open ? shutAgent() : fly(CHIEF_KEY))}>
            <span class="k-chief" aria-hidden="true">
              ✦
            </span>
          </button>
          {backTo && (
            <button type="button" class="k-agent-strip-open" aria-label={who ? `Open ${who}` : "Open the agent panel"} title={`${who ?? "The agent panel"} (↵)`} aria-expanded={flown && !open} data-agent-strip-open onClick={() => (flown && !open ? shutAgent() : fly(panelKey(backTo)))}>
              <ChevronIcon dir="left" size="sm" />
            </button>
          )}
        </div>
        {flown && (
          <div class="k-agent-fly" data-agent-fly>
            {column}
            {panel}
          </div>
        )}
      </div>
    );
  }
  return (
    <div ref={col} class="k-agent-col" data-agent-column data-agent-charge={charge ? panelKey(charge) : "chief"} data-agent-folded={bar ? "" : undefined} {...data}>
      {column}
      {panel}
    </div>
  );
}

const rung = (): Rung | null => rungOf(document.activeElement);
/** Focus is on the thing itself, nothing in it picked: its `↵` is the ladder's. */
const onThing = () => {
  const at = document.activeElement;
  return !at || at === document.body || at.matches("[data-work-frame] > .k-work-thing");
};
/** A menu, a popover or a dialog has Escape. */
const MENUS = ".menu, [role=menu], [data-react-menu], [data-msg-menu], [data-emoji-picker], .mention-pick, .mention-pop, .prompt, [aria-haspopup][aria-expanded='true']";

/** Escape's step out of the ladder (P7), once nothing else took it (a
 * dialog's, a menu's, a field's, the panel's floor and thread, a board's
 * drawer): the agent to the thing, the thing to its list (a folded list
 * opens). From the list, the back stack's (./frame/stack) goes back a
 * place. Whether it took the key. */
export function stepOut(e: KeyboardEvent): boolean {
  if (e.key !== "Escape" || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.isComposing || e.defaultPrevented || escapeTaken(e)) return false;
  const at = document.activeElement;
  if (typingIn(at) || dialogUp() || document.querySelector(MENUS)) return false;
  const on = rung();
  const list = listFrame();
  if (on === "agent") (shutAgent(), focusThing());
  // Folded as the frame draws it: at mid widths a list beside ✦'s column shows through the width's fold.
  else if (on === "thing" && list?.getAttribute("data-list") === "folded") (focusNext("list"), openList());
  else if (on === "thing" && list && at && at !== document.body) focusList();
  else return false;
  e.preventDefault();
  return true;
}

let frames = 0;
const escape = (e: KeyboardEvent) => void stepOut(e);
// The keybar follows focus up and down the ladder.
const moved = () => keysChanged();

/** A frame inside a frame (a Doc in a board's pane): the outer one has the ladder and the keybar. */
const InFrame = createContext(false);

/** The ladder's keys, once for the page however many frames it has; an
 * inner frame's only its `↵` to its agent. */
function useLadder(nested: boolean, enter?: "agent") {
  useEffect(() => {
    if (frames++ === 0) {
      // As the key bubbles out: after the page's own Escapes, as the back stack's.
      addEventListener("keydown", escape);
      addEventListener("focusin", moved);
      addEventListener("focusout", moved);
    }
    return () => {
      if (--frames === 0) {
        removeEventListener("keydown", escape);
        removeEventListener("focusin", moved);
        removeEventListener("focusout", moved);
      }
    };
  }, []);
  const agent = enter === "agent" ? [{ ...control("work.agent"), when: () => rung() === "thing" && onThing(), bar: () => rung() === "thing" && onThing(), run: () => void focusAgent() }] : [];
  useBindings(
    nested ? agent : [
      ...agent,
      {
        ...control("list.open"),
        when: () => rung() === "list" && !!focusedRow(),
        bar: () => rung() === "list",
        run: () => {
          const key = focusedRow()!;
          foldList("zoom");
          // The open one: only the fold and the focus.
          if (document.activeElement?.hasAttribute("aria-current")) return void requestAnimationFrame(focusThing);
          focusNext("thing");
          openRow(key);
        },
      },
      { ...control("list.next"), when: () => rung() === "list", bar: () => rung() === "list", run: () => moveInList(1) },
      { ...control("list.prev"), when: () => rung() === "list", run: () => moveInList(-1) },
      { ...control("work.prev"), when: () => rung() !== null && hasList(), run: () => void step(-1) },
      { ...control("work.next"), when: () => rung() !== null && hasList(), bar: () => rung() === "thing" && hasList(), run: () => void step(1) },
      { ...control("work.need"), when: () => rung() !== null && hasNeed(), bar: () => rung() === "thing" && hasNeed(), run: () => void nextNeed() },
      // Listed and on the keybar: stepOut runs it.
      { ...control("work.out"), when: () => false, bar: () => rung() !== null, run: () => {} },
    ],
    [nested, enter],
  );
}

/** A work section: its list (a `WorkList`), the thing, then its agent
 * column, and the ladder's keys (P7): `↵` a step in, Esc a step out (a
 * folded list opens), `[` `]` and `n` along the list. `enter`: `↵` on the
 * thing goes to its agent (a card's, an issue's, a Doc's: nothing inside to
 * open). `ownFocus`: the thing keeps its own (a board's desk, whose panes
 * say which has the keys), so the frame's thing takes none of a click's.
 * It folds by the window's width (P11): `data-fold` says how, and its
 * agent column (its own, or a board desk's) says who it shows. */
export function WorkFrame(props: { list?: ComponentChildren; agent: ComponentChildren; ownFocus?: boolean; enter?: "agent"; class?: string; children: ComponentChildren } & { [d: `data-${string}`]: unknown }) {
  const fold = useFold();
  const [column, setColumn] = useState<Column>("none");
  return (
    <FrameFoldContext.Provider value={{ fold, column, setColumn }}>
      <WorkFrameParts {...props} fold={fold} />
    </FrameFoldContext.Provider>
  );
}

function WorkFrameParts({ list, agent, ownFocus, enter, fold, class: cls, children, ...data }: { list?: ComponentChildren; agent: ComponentChildren; ownFocus?: boolean; enter?: "agent"; fold: string | null; class?: string; children: ComponentChildren } & { [d: `data-${string}`]: unknown }) {
  const { folded, flies } = useListFold();
  const nested = useContext(InFrame);
  const phone = usePhone();
  useLadder(nested, enter);
  // A row `↵` opened: the thing takes the focus as it draws.
  useLayoutEffect(() => void (!nested && takeFocus("thing") && focusThing()));
  return (
    <div class={["k-work", list ? "has-list" : "", cls].filter(Boolean).join(" ")} data-work-frame data-fold={fold ?? undefined} data-list={list ? (folded ? "folded" : "open") : undefined} data-list-fly={list && flies ? "" : undefined} {...data}>
      {list}
      <div class="k-work-thing" data-work={ownFocus ? undefined : true} tabIndex={ownFocus ? undefined : -1}>
        <InFrame.Provider value={true}>{children}</InFrame.Provider>
      </div>
      {agent}
      {!nested && !phone && <Keybar />}
    </div>
  );
}
