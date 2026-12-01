// ForgeRef (kit, Arugula #1629): one pull request, issue or run, wherever
// another surface names it: its mark (a PR's GitHub mark with its checks,
// an issue's in GitHub's colour, a run's state), its id in mono, its title.
// The whole of it is the link; no underline, no outline, nothing said twice.
// A Doc or a board (Arugula #1749) is its kind's icon and its title: people
// don't say its id.

import { BoardsIcon, DocsIcon, IssueIcon } from "../ui/icons";
import { PrMark, type Checks, type PrState } from "./pr-mark";
import { Mark, type State } from "./state-mark";
import "./kit.css";

export type ForgeRefOf =
  | { kind: "pr"; state: PrState; checks?: Checks }
  | { kind: "issue"; state: "open" | "closed" }
  | { kind: "run"; state: State }
  | { kind: "doc" | "board" };

export function ForgeRef({ of, id, title, href, here, onClick, ...data }: { of: ForgeRefOf; /** `#3071`, or `arugula#3071` off its own repo. */ id?: string; title?: string; href?: string; /** Opens in this tab: a place in the app, not another site. */ here?: boolean; onClick?: (e: MouseEvent) => void; [data: `data-${string}`]: unknown }) {
  const mark =
    of.kind === "pr" ? (
      <PrMark state={of.state} checks={of.checks} size="sm" />
    ) : of.kind === "issue" ? (
      <span class="k-ref-issue" data-issue={of.state} role="img" aria-label={`issue ${of.state}`}>
        <IssueIcon size="sm" />
      </span>
    ) : of.kind === "run" ? (
      <Mark state={of.state} />
    ) : (
      <span class="k-ref-kind" role="img" aria-label={of.kind === "doc" ? "Doc" : "board"}>
        {of.kind === "doc" ? <DocsIcon size="sm" /> : <BoardsIcon size="sm" />}
      </span>
    );
  const body = (
    <>
      {mark}
      {id && <span class="k-ref-id m-id">{id}</span>}
      {title && <span class="k-ref-title">{title}</span>}
    </>
  );
  return href ? (
    <a class="k-ref" href={href} target={here ? undefined : "_blank"} rel={here ? undefined : "noopener"} onClick={onClick} data-kit="ref" {...data}>
      {body}
    </a>
  ) : (
    <span class="k-ref" data-kit="ref" {...data}>
      {body}
    </span>
  );
}
