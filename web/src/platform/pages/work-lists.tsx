// The work sections' lists (One layout, P2, Arugula #2467): beside a card
// its board's cards, beside a Doc the project's Docs and beside a plain
// issue the project's open issues, each the list of the kit's frame
// (../../shared/kit/work-frame). A board's is ./boards' own.

import { useEffect, useState } from "preact/hooks";
import type { BoardView, NativeIssue } from "../../shared/proto";
import { isCard, needsDot, pointerLabel, rowGlyph } from "../../shared/boards/text";
import { LayoutMark } from "../../shared/docs/layout-mark";
import { useProjectDocs } from "../../shared/docs/project-docs";
import { issues } from "../../shared/issues/store";
import { WorkList, type Sibling } from "../../shared/kit/work-list";
import { names } from "../links";
import { follow, pathOf } from "../router";

/** Beside a card: its board's cards, in the board's order, the ones that want you first. */
export function CardSiblings({ view, issue }: { view: BoardView; issue: string }) {
  const b = view.board;
  const items: Sibling[] = view.zones
    .flatMap((z) => z.rows)
    .flatMap((r): Sibling[] => {
      if (r.pointer.kind !== "issue") return [];
      return [
        {
          key: r.pointer.id,
          title: isCard(r.live) ? r.live.title : (r.note.split("\n").find((l) => l.trim()) ?? "A card"),
          label: pointerLabel(r.pointer, r.live),
          mark: (
            <span class="k-work-glyph" aria-hidden="true">
              {rowGlyph(r)}
            </span>
          ),
          href: pathOf({ page: "issue", project: b.project, issue: r.pointer.id }, names),
          need: needsDot(r),
        },
      ];
    });
  return <WorkList label={b.title} all={pathOf({ page: "board", project: b.project, board: b.id }, names)} items={items} current={issue} empty="No cards" go={follow} data-work-list-of="cards" />;
}

/** Beside a Doc: the project's Docs, the newest first. */
export function DocSiblings({ project, doc }: { project: string; doc: string }) {
  const { docs } = useProjectDocs(project);
  const items: Sibling[] | null = docs
    ? [...docs]
        .sort((a, b) => b.updated_at - a.updated_at)
        .map((d) => ({ key: d.id, title: d.title, mark: <LayoutMark layout={d.layout} />, href: pathOf({ page: "doc", project, doc: d.id }, names) }))
    : null;
  return <WorkList label="Docs" all={pathOf({ page: "docs", project }, names)} items={items} current={doc} empty="No Docs" go={follow} data-work-list-of="docs" />;
}

/** How many open issues the list reads: the newest. */
const ISSUES = 100;

/** Beside a plain issue: the project's open issues, the newest first. */
export function IssueSiblings({ project, issue }: { project: string; issue: string }) {
  const [list, setList] = useState<NativeIssue[] | null>(null);
  useEffect(() => {
    let live = true;
    setList(null);
    issues.list(project, {}, undefined, ISSUES).then(
      (r) => live && setList(r.issues),
      () => live && setList([]),
    );
    return () => void (live = false);
  }, [project]);
  const items: Sibling[] | null = list
    ? list.map((i) => ({ key: i.id, title: i.title, label: `#${i.number}`, mark: "idle" as const, href: pathOf({ page: "issue", project, issue: i.id }, names) }))
    : null;
  return <WorkList label="Open issues" all={pathOf({ page: "issues", project }, names)} items={items} current={issue} empty="No open issues" go={follow} data-work-list-of="issues" />;
}
