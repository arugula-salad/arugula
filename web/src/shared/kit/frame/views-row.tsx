// A phone's views row (Arugula #1610, navigation option A): under the top
// bar, the place you're in's views in one row that scrolls sideways. The
// app's bar holds it (`ViewsRow`); a page with views of its own (a board's
// Lanes | Steps) draws them into it with `InViewsRow`, or in place where
// there's no row (a machine's own page, a computer).

import type { ComponentChildren } from "preact";
import { createPortal } from "preact/compat";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";

let row: HTMLElement | null = null;
const heard = new Set<() => void>();
const put = (el: HTMLElement | null) => {
  row = el;
  heard.forEach((f) => f());
};

/** The row: empty, it takes no room. */
export function ViewsRow({ children }: { children?: ComponentChildren }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    put(el);
    return () => row === el && put(null);
  }, []);
  return (
    <div ref={ref} class="ws-head platform-bar phone-views" data-phone-views>
      {children}
    </div>
  );
}

/** `children` in the row when there is one, else `fallback` where it stands. */
export function InViewsRow({ children, fallback }: { children: ComponentChildren; fallback?: ComponentChildren }) {
  const [at, setAt] = useState(row);
  useEffect(() => {
    // The bar may have put its row after this first drew.
    const f = () => setAt(row);
    f();
    heard.add(f);
    return () => void heard.delete(f);
  }, []);
  return <>{at ? createPortal(<>{children}</>, at) : fallback}</>;
}

/** Scrolls `list` sideways so its current one (`sel`) is in view, as `key` changes. */
export function useCurrentInView(list: { current: HTMLElement | null }, sel: string, key: unknown) {
  useLayoutEffect(() => {
    const el = list.current;
    const on = el?.querySelector<HTMLElement>(sel);
    if (!el || !on) return;
    const s = el.closest<HTMLElement>(".phone-views") ?? el;
    const a = on.getBoundingClientRect();
    const b = s.getBoundingClientRect();
    if (a.left < b.left) s.scrollLeft -= b.left - a.left + 8;
    else if (a.right > b.right) s.scrollLeft += a.right - b.right + 8;
  }, [key]);
}
