// A phone's Home (navigation option B, Arugula #1813; iPhone's PhoneHome):
// the first of the Overview's phone panes (./overview.tsx), one list in
// iPhone's order: what needs you as one card (Arugula #2113, H1: "N need
// you", a chip a kind, and Next, answered in its row: the Overview's own
// Needs you, ./needs-list), the chief of staff, New ideas (the project's "Idea: …" issues, newest
// first), your boards (each its tile, with who leads it), then the tabs
// placed on the Overview. New ideas and Boards show their top few rows
// (`HOME_ROWS`), each heading its count, and "Show all" opens the whole
// list: its New ideas, the Boards place (Arugula #2115); a chip opens the
// pager's Needs you at its kind. People are Chat's (Arugula #2116). Each row is one tap to
// its own pane or page; a swipe moves on to the chief of staff's, Needs
// you's and Boards' panes, whole. Today's parts only: the kit's sections
// and rows, the Overview's tiles.

import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { NativeIssue } from "../shared/proto";
import { issues } from "../shared/issues/store";
import { Row } from "../shared/kit/row";
import { Surface } from "../shared/kit/surface";
import { names } from "../platform/links";
import { follow, pathOf } from "../platform/router";

/** The rows Home shows of each long list before "Show all", as the iPhone and Android apps do. */
export const HOME_ROWS = { ideas: 2, boards: 3 } as const;

export interface HomeProps {
  project: string;
  /** The chief of staff's row, in a team's project: its unread count, and its pane. */
  chief: { unread: number; open: () => void } | null;
  /** The Overview's Needs you, as its card (`card`). */
  needs: ComponentChildren;
  /** The New ideas (`useIdeas`), and their whole list. */
  ideas: NativeIssue[];
  allIdeas: () => void;
  /** The open boards' tiles; none, its empty line. */
  boards: ComponentChildren[];
  /** The tabs placed on the Overview, each to its pane. */
  placed: { id: string; title: string; open: () => void }[];
}

/** A Home section: its heading and count, then its rows, as Needs you draws its own (the kit's). */
function Section({ title, hook, count, children }: { title: string; hook: string; count?: number; children: ComponentChildren }) {
  return (
    <div class="k-needs-list" {...{ [`data-home-${hook}`]: "" }}>
      <Surface kind="section" as="section" aria-label={title}>
        <header class="k-needs-head">
          <h2>{title}</h2>
          {count !== undefined && (
            <span class="m-meta" data-home-count>
              {count || ""}
            </span>
          )}
        </header>
        {children}
      </Surface>
    </div>
  );
}

/** The row under a list cut short, to the whole of it. */
export function ShowAll({ hook, open, href }: { hook: string; open: (e: MouseEvent) => void; href?: string }) {
  return <Row title="Show all" href={href} onClick={open} data-home-all={hook} />;
}

/** The project's open New ideas, as the iPhone's: its issues titled "Idea: …", newest first; none without a project. */
export function useIdeas(project: string | null): NativeIssue[] {
  const [list, setList] = useState<NativeIssue[]>([]);
  useEffect(() => {
    if (!project) return;
    let live = true;
    // The words narrow it on the platform; the title says which are ideas.
    issues.list(project, { q: "Idea" }, undefined, 200).then(
      (r) => live && setList(r.issues.filter((i) => i.title.startsWith("Idea: ")).sort((a, b) => b.number - a.number)),
      () => live && setList([]),
    );
    return () => void (live = false);
  }, [project]);
  return project ? list : [];
}

/** New ideas: each its issue, `rows` of them when Home cuts it short. */
export function Ideas({ project, ideas, rows, all }: { project: string; ideas: NativeIssue[]; rows?: number; all?: () => void }) {
  const shown = rows === undefined ? ideas : ideas.slice(0, rows);
  return (
    <Section title="New ideas" hook="ideas" count={ideas.length}>
      {shown.map((i) => {
        const to = pathOf({ page: "issue", project, issue: i.id }, names);
        return <Row key={i.id} href={to} onClick={(e) => follow(e, to)} title={i.title.slice("Idea: ".length)} meta={[`#${i.number}`]} data-home-idea={i.number} />;
      })}
      {all && shown.length < ideas.length && <ShowAll hook="ideas" open={all} />}
    </Section>
  );
}

export function PhoneHome({ project, chief, needs, ideas, allIdeas, boards, placed }: HomeProps) {
  const allBoards = pathOf({ page: "boards", project }, names);
  return (
    <div class="ov-main" data-home>
      {needs}
      {chief && (
        <Section title="Chief of staff" hook="chief">
          <Row title="Ask your chief of staff" meta={chief.unread ? [String(chief.unread)] : undefined} bold={chief.unread > 0} onClick={chief.open} data-home-chief-open="" />
        </Section>
      )}
      {ideas.length > 0 && <Ideas project={project} ideas={ideas} rows={HOME_ROWS.ideas} all={allIdeas} />}
      <Section title="Boards" hook="boards" count={boards.length}>
        {boards.length ? <ul class="ov-boards">{boards.slice(0, HOME_ROWS.boards)}</ul> : <p class="m-meta">No open boards</p>}
        {boards.length > HOME_ROWS.boards && <ShowAll hook="boards" href={allBoards} open={(e) => follow(e, allBoards)} />}
      </Section>
      {placed.length > 0 && (
        <Section title="Placed here" hook="placed">
          {placed.map((t) => (
            <Row key={t.id} title={t.title} onClick={t.open} data-home-placed={t.id} />
          ))}
        </Section>
      )}
    </div>
  );
}
