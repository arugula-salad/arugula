// What Needs you lists, as chat draws it (Arugula #2192): the same
// `NeedRow`, always open, in a list of one. An approval's or a to-do's
// card (`./ask-card`) and a board ask's (`./previews`) are each one. Its
// line leads with who it's from, which the row says itself only beside a
// why, and says who it waits on (`data-ask-label`); answered, its receipt.
// The page's keys don't reach chat, so its answers show none.

import type { ComponentProps } from "preact";
import { NeedList, NeedRow, who, type Need } from "../kit/need-row";

export function NeedCard({ need, label, ...row }: { need: Need; /** The list's name, for a screen reader. */ label: string } & Omit<ComponentProps<typeof NeedRow>, "need" | "open" | "keyed" | "meta">) {
  const asks = <span class={need.for === "you" ? "k-needs" : undefined} data-ask-label>{who(need)}</span>;
  const meta = row.receipt ? undefined : need.why || !need.source ? [asks] : [<span class="m-meta">{need.source}</span>, asks];
  return (
    <NeedList label={label}>
      <NeedRow need={need} open keyed={false} meta={meta} {...row} />
    </NeedList>
  );
}
