// Settings as one list a scope (Lift 7, #1487): its header (the scopes and
// which one), then each of its sections a kit Row (./settings-section.tsx)
// with its title and what's set, opening in place under its line. The open
// one is the address's, so a link opens it; a click on another opens it
// there, and on the open one closes it. The same list on a phone.
//
// Beside the list, on a computer, the work sections' list of its sections
// (One layout, Arugula #2467): each row tells `onSections` its title and
// what's set, in the page's order. With one open the list shows it alone,
// the rest drawn and hidden; with none, every row.
//
// Every section of the scope is drawn, the open one shown and the rest
// closed, so each keeps reading what it reads and its row's summary stays
// current. One that draws nothing (Claude, until there's something in it)
// has no row.

import type { ComponentChildren } from "preact";
import { useEffect, useMemo, useRef } from "preact/hooks";
import { Surface } from "../kit/surface";
import { SectionListContext, type SectionList } from "./settings-section";

export function SettingsList({
  label,
  header,
  section,
  hrefOf,
  go,
  children,
  onSections,
  ...attrs
}: {
  /** What the list is, for assistive tech: "Settings". */
  label: string;
  /** Over the rows: the page's title, its scopes and picker. */
  header: ComponentChildren;
  /** The section the address names, if it names one. */
  section?: string;
  /** A section's address; `null`, the list's own (none open). */
  hrefOf: (section: string | null) => string;
  /** Going to an address without a reload. */
  go: (href: string) => void;
  /** The scope's sections. */
  children: ComponentChildren;
  /** Told its rows, in order, as they're drawn and change: the list beside it. */
  onSections?: (rows: SettingsRowSaid[]) => void;
  [hook: `data-${string}`]: string | undefined;
}) {
  const rows = useRef(new Map<string, { title: string; summary?: string }>());
  const told = useRef(onSections);
  told.current = onSections;
  const tell = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const note = useMemo(
    () => (id: string, row: { title: string; summary?: string } | null) => {
      if (row) rows.current.set(id, row);
      else rows.current.delete(id);
      // Once a render's rows have all said, in the page's order.
      clearTimeout(tell.current);
      tell.current = setTimeout(() => {
        const inPage = [...rows.current].map(([id, r]) => ({ id, ...r, el: document.getElementById(id) }));
        inPage.sort((a, b) => (a.el && b.el && a.el.compareDocumentPosition(b.el) & Node.DOCUMENT_POSITION_PRECEDING ? 1 : -1));
        told.current?.(inPage.map(({ id, title, summary }) => ({ id, title, summary })));
      });
    },
    [],
  );
  useEffect(() => () => clearTimeout(tell.current), []);
  const list: SectionList = useMemo(() => ({ asked: section ?? null, toggle: (id) => go(hrefOf(id === section ? null : id)), note }), [section, hrefOf, go, note]);
  // A section opened by its address comes into view once it's drawn.
  useEffect(() => {
    if (section) document.getElementById(section)?.scrollIntoView?.({ block: "nearest" });
  }, [section]);
  return (
    <Surface kind="section" as="section" class="settings-list" aria-label={label} data-settings-list data-settings-open={onSections && section ? section : undefined} {...attrs}>
      <header class="settings-head">{header}</header>
      <div class="settings-sections">
        <SectionListContext.Provider value={list}>{children}</SectionListContext.Provider>
      </div>
    </Surface>
  );
}

/** A row of the list, as the list beside it shows it. */
export interface SettingsRowSaid {
  id: string;
  title: string;
  summary?: string;
}
