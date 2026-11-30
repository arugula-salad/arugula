// ForgeRef (kit, Arugula #1629): one pull request, issue or run, wherever
// another surface names it: its mark (a PR's GitHub mark with its checks,
// an issue's in GitHub's colour, a run's state), its id in mono, its title.
// The whole of it is the link; no underline, no outline, nothing said twice.

import { IssueIcon } from "../ui/icons";
import { PrMark, type Checks, type PrState } from "./pr-mark";
import { Mark, type State } from "./state-mark";
import "./kit.css";

export type ForgeRefOf =
  | { kind: "pr"; state: PrState; checks?: Checks }
  | { kind: "issue"; state: "open" | "closed" }
  | { kind: "run"; state: State };

export function ForgeRef({ of, id, title, href, onClick, ...data }: { of: ForgeRefOf; /** `#3071`, or `arugula#3071` off its own repo. */ id: string; title?: string; href?: string; onClick?: (e: MouseEvent) => void; [data: `data-${string}`]: unknown }) {
  const mark =
    of.kind === "pr" ? (
      <PrMark state={of.state} checks={of.checks} size="sm" />
    ) : of.kind === "issue" ? (
      <span class="k-ref-issue" data-issue={of.state} role="img" aria-label={`issue ${of.state}`}>
        <IssueIcon size="sm" />
      </span>
    ) : (
      <Mark state={of.state} />
    );
  const body = (
    <>
      {mark}
      <span class="k-ref-id m-id">{id}</span>
      {title && <span class="k-ref-title">{title}</span>}
    </>
  );
  return href ? (
    <a class="k-ref" href={href} target="_blank" rel="noopener" onClick={onClick} data-kit="ref" {...data}>
      {body}
    </a>
  ) : (
    <span class="k-ref" data-kit="ref" {...data}>
      {body}
    </span>
  );
}
