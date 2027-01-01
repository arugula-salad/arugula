// First run v2's first conversation (Arugula #2451): the chief of staff's
// chat, as the agent panel's Chat draws it (./panel.tsx), filling the
// window, with nowhere else to go: no rail, no bar, no settings. Its ready
// line (a message of the chief of staff's that says shared/first-run-move.ts'
// `READY`) or the person's "Open the full app" is `onReady`: the page moves it into the Overview's panel, around which
// the full app appears (platform/page.tsx).

import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import { chat } from "../shared/chat-store";
import { MOVES_AS, saysReady } from "../shared/first-run-move";
import { Avatar } from "../shared/kit/avatar";
import { Button } from "../shared/kit/button";
import { StateMark } from "../shared/kit/state-mark";
import { Surface } from "../shared/kit/surface";
import { useSubscribe } from "../shared/ui/hooks";
import type { Fleet } from "../shell/fleet";
import { boot } from "./machine-page";
import { useChiefTab } from "./panel";
import type { AppSession } from "./session";

/** How long the ready line stays in the window before the conversation moves. */
const READ_MS = 1200;

interface Props {
  project: string;
  onReady: () => void;
}

/** The first conversation, with the page's fleet booted, as the panel's is. */
export function FirstRunPlace(props: Props & { session: AppSession | null }) {
  const [b, setB] = useState<Awaited<ReturnType<typeof boot>> | null>(null);
  useEffect(() => {
    let live = true;
    void boot(props.session).then((x) => live && setB(x));
    return () => void (live = false);
  }, []);
  return (
    <FirstRunFrame>
      {b ? (
        <FirstRunChief {...props} fleet={b.machines.fleet} />
      ) : (
        <>
          <header class="k-panel-head">
            <Done onReady={props.onReady} />
          </header>
          <p class="k-panel-body dim">Reaching your chief of staff…</p>
        </>
      )}
    </FirstRunFrame>
  );
}

/** The window: one conversation, a reading column wide, filling it; its
 * padding is the desktop app's to drag the window by, under macOS's
 * buttons. Styled here, not in a sheet: the CSS budget is the design
 * lift's (web/budget.json). Its name carries it into the panel
 * (shared/first-run-move.ts' `moveToPanel`). */
const WINDOW = "position: fixed; inset: 0; display: flex; justify-content: center; padding: 36px 24px 24px; background: var(--canvas)";
const COLUMN = `width: min(880px, 100%); height: 100%; view-transition-name: ${MOVES_AS}`;

function FirstRunFrame({ children }: { children: ComponentChildren }) {
  return (
    <div style={WINDOW} data-tauri-drag-region data-first-run>
      <Surface kind="section" as="section" class="k-panel" style={COLUMN} aria-label="Your chief of staff" data-first-run-chat>
        {children}
      </Surface>
    </div>
  );
}

/** The person's own way on, whatever the chief of staff has said. */
const Done = ({ onReady }: { onReady: () => void }) => (
  <Button style="margin-left: auto" data-first-run-ready onClick={onReady}>
    Open the full app
  </Button>
);

function FirstRunChief({ project, fleet, session, onReady }: Props & { fleet: Fleet; session: AppSession | null }) {
  const chief = useChiefTab(project, fleet, session);
  useSubscribe((fn) => chat.subscribe(fn));
  const r = chief.room;
  // The chief of staff says the full app is ready (#2452's recipe).
  const ready = !!r && !!chat.messages(r.id)?.list.some((m) => m.agent && !m.deleted && saysReady(m.text));
  useEffect(() => {
    if (!ready) return;
    const t = setTimeout(onReady, READ_MS);
    return () => clearTimeout(t);
  }, [ready]);
  const { head } = chief;
  return (
    <>
      <header class="k-panel-head" data-panel-head={head.name} data-panel-state={head.status} data-chief-live={head.chief}>
        <Avatar name={head.name} agent mark="✦" />
        <div class="k-panel-who">
          <b>{head.name}</b>
          <span class="k-panel-meta m-meta">
            {head.state && <StateMark state={head.state} word={head.word} />}
            {[head.rung, head.machine].filter(Boolean).map((x) => (
              <span key={x}>{x}</span>
            ))}
          </span>
        </div>
        <Done onReady={onReady} />
      </header>
      {chief.lede && <div class="k-panel-lede">{chief.lede}</div>}
      <div class={r ? "k-panel-body is-flush" : "k-panel-body"} data-panel-body>
        {chief.body}
      </div>
    </>
  );
}
