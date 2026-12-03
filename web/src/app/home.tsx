// A phone's Home (navigation option B, Arugula #1813; iPhone's PhoneHome):
// the first of the Overview's phone panes (./overview.tsx), one list in
// iPhone's order: the chief of staff, Needs you (answered in the row, the
// Overview's own list), your boards (each its tile, with who leads it),
// the tabs placed on the Overview, then people (the team's channels and
// DMs, unread first). Each row is one tap to its own pane or page; a swipe
// moves on to the chief of staff's, Needs you's and Boards' panes, whole.
// Today's parts only: the kit's sections and rows, the Overview's tiles.

import type { ComponentChildren } from "preact";
import { chat } from "../shared/chat-store";
import { listedInChat } from "../shared/chat/unread";
import { Row } from "../shared/kit/row";
import { Surface } from "../shared/kit/surface";
import { useSubscribe } from "../shared/ui/hooks";
import { roomPath, roomTitle } from "../platform/links";
import { follow } from "../platform/router";

export interface HomeProps {
  /** The chief of staff's row, in a team's project: its unread count, and its pane. */
  chief: { unread: number; open: () => void } | null;
  /** The Overview's Needs you. */
  needs: ComponentChildren;
  /** The open boards' tiles; none, its empty line. */
  boards: ComponentChildren[];
  /** The tabs placed on the Overview, each to its pane. */
  placed: { id: string; title: string; open: () => void }[];
  /** The team whose rooms are people (`null`: Personal, none). */
  team: string | null;
}

/** A Home section: its heading, then its rows, as Needs you draws its own (the kit's). */
function Section({ title, hook, children }: { title: string; hook: string; children: ComponentChildren }) {
  return (
    <div class="k-needs-list" {...{ [`data-home-${hook}`]: "" }}>
      <Surface kind="section" as="section" aria-label={title}>
        <header class="k-needs-head">
          <h2>{title}</h2>
        </header>
        {children}
      </Surface>
    </div>
  );
}

export function PhoneHome({ chief, needs, boards, placed, team }: HomeProps) {
  useSubscribe((fn) => chat.subscribe(fn));
  // People, as iPhone's: the team's channels and DMs (not the staff room), unread first, then the latest.
  const people = team && chat.on ? chat.rooms.filter((r) => r.team === team && (r.kind === "channel" || r.kind === "dm") && !r.staff && listedInChat(r)).sort((a, b) => Number(b.unread > 0) - Number(a.unread > 0) || b.last - a.last) : [];
  return (
    <div class="ov-main" data-home>
      {chief && (
        <Section title="Chief of staff" hook="chief">
          <Row title="Ask your chief of staff" meta={chief.unread ? [String(chief.unread)] : undefined} bold={chief.unread > 0} onClick={chief.open} data-home-chief-open="" />
        </Section>
      )}
      {needs}
      <Section title="Boards" hook="boards">
        {boards.length ? <ul class="ov-boards">{boards}</ul> : <p class="m-meta">No open boards</p>}
      </Section>
      {placed.length > 0 && (
        <Section title="Placed here" hook="placed">
          {placed.map((t) => (
            <Row key={t.id} title={t.title} onClick={t.open} data-home-placed={t.id} />
          ))}
        </Section>
      )}
      {people.length > 0 && (
        <Section title="People" hook="people">
          {people.map((r) => {
            const to = roomPath(r.id);
            return <Row key={r.id} href={to} onClick={(e) => follow(e, to)} title={roomTitle(r.id) ?? r.name} bold={r.unread > 0} meta={r.unread ? [r.mentions ? `@${r.mentions}` : String(r.unread)] : undefined} data-home-room={r.id} />;
          })}
        </Section>
      )}
    </div>
  );
}
