// Invites to a team, in Needs you (Arugula #1830): an owner invited this
// account by its GitHub login or email, and it joins in one click. They're
// control's (`GET /api/teams`' `invited`), not the Inbox's items, so they're
// rows of their own at the top of the list, each answered in place: Join
// puts the reader in at once and opens the team's settings; Decline drops
// it. Settings › Teams lists the same invites.

import { useState } from "preact/hooks";
import { NeedList, NeedRow, type NeedOption } from "../shared/kit/need-row";
import { expiresIn } from "../shared/team-roster";
import { names } from "../platform/links";
import { go, pathOf } from "../platform/router";
import { session } from "../platform/session";
import { answerInvite, useTeams, type InvitedTeam } from "../platform/settings/teams";

const ROLE_A: Record<string, string> = { owner: "an owner", editor: "an editor", viewer: "a viewer" };

const OPTIONS: NeedOption[] = [
  { id: "join", label: "Join" },
  { id: "decline", label: "Decline" },
];

/** The invites to this account, read with the teams: none until read. */
export function useTeamInvites(): InvitedTeam[] {
  const hub = useTeams();
  return hub && "invited" in hub ? hub.invited : [];
}

export function TeamInviteNeeds({ invites, toast }: { invites: InvitedTeam[]; toast: (text: string) => void }) {
  const [open, setOpen] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  if (!invites.length) return null;
  const answer = async (i: InvitedTeam, o: NeedOption) => {
    if (busy) return;
    setBusy(true);
    try {
      const join = o.id === "join";
      await answerInvite(i.id, join);
      if (join) {
        await session.load();
        go(pathOf({ page: "settings", scope: "team", owner: i.team }, names));
      }
    } catch (e) {
      toast(`Couldn't answer it: ${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  };
  return (
    <NeedList label="Team invites">
      {invites.map((i) => (
        <NeedRow
          key={i.id}
          data-need-team-invite={i.id}
          keyed={false}
          need={{
            kind: "invite",
            title: `Join ${i.name}`,
            from: { name: i.by_name || "An owner" },
            for: "you",
            lines: [`${i.by_name || "An owner"} invited you to ${i.name} as ${ROLE_A[i.role] ?? i.role}.`],
            answer: { via: "card", options: OPTIONS },
            age: expiresIn(i.expires),
          }}
          open={open === i.id}
          onToggle={() => setOpen((o) => (o === i.id ? null : i.id))}
          onAnswer={(o) => void answer(i, o)}
        />
      ))}
    </NeedList>
  );
}
