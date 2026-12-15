// Avatar (kit §4.1, 8): a person is their initials on a disc; an agent is
// the ✻ mark on a rounded square. Each is tinted with its identity color
// (Joy, #1679). The name is its label, so the initials are never the only
// way to tell who.

import "./kit.css";
import { idStyle } from "./identity";

/** Up to two initials: the first letters of the first two words. */
export const initials = (name: string) =>
  name
    .split(/[\s@._-]+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join("");

/** `id`: whose color (an account, an agent's name, a lead's board): the name
 * unless given. `mark`: an agent's other than ✻ (the chief of staff's ✦,
 * which wears Joy on a well of its own rather than an identity tint,
 * Arugula #1880). */
export function Avatar({ name, agent, id, mark }: { name: string; agent?: boolean; id?: string; mark?: string }) {
  const chief = mark === "✦";
  return (
    <span class={agent ? (chief ? "k-avatar is-agent is-chief" : "k-avatar is-agent") : "k-avatar"} style={idStyle(id ?? name)} role="img" aria-label={name} title={name} data-kit="avatar">
      {agent ? chief ? <span class="k-chief">✦</span> : (mark ?? "✻") : initials(name)}
    </span>
  );
}

/** A thing's identity chip (a board's, a project's) before its name: `big`
 * on a page's title. */
export function IdChip({ id, big }: { id: string; big?: boolean }) {
  return <i class={big ? "k-id is-big" : "k-id"} style={idStyle(id)} aria-hidden="true" data-id-chip={id} />;
}
