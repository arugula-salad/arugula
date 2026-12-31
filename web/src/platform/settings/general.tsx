// A project's General settings (Arugula #895): its name, archiving it, and
// moving it to another owner, through `PATCH /api/projects/{project}`.
// Anyone who may write it renames it; only its owner archives or moves it,
// and a move needs the reader to own the new owner too. Its owner deletes
// one with nothing in it (Arugula #1826, `DELETE`): the platform refuses
// one that has anything, saying what, and the owner's last project. A move asks first:
// its people change, and the grants over it go. Its owner also moves some of
// its work elsewhere: "Move to project…" (Arugula #971, ../move). Under it,
// the week's moves into and out of it, with their Undo (Arugula #1039).
// A team's project says under its name that the team keeps its own, and
// where it's renamed (Arugula #2435): a team's default project is named
// after it at first, and the two were easy to mix up.

import { useEffect, useState } from "preact/hooks";
import { ConfirmRemove } from "../../shared/ui/confirm";
import { useSubscribe } from "../../shared/ui/hooks";
import { Section } from "../../shared/ui/settings-section";
import { joined } from "./summary";
import { names } from "../links";
import { RecentSplits } from "../move/split-note";
import { makers, ownerKey, owners, PERSONAL } from "../owners";
import { follow, go, pathOf } from "../router";
import { session, type PlatformProject } from "../session";

export function General({ p }: { p: PlatformProject }) {
  useSubscribe((fn) => session.subscribe(fn));
  const all = owners(session.projects);
  const mine = all.find((o) => o.key === ownerKey(p));
  const role = mine?.role ?? "";
  const writes = role === "owner" || role === "editor";
  const owns = role === "owner";
  const elsewhere = makers(all).filter((o) => o.key !== mine?.key);
  const [name, setName] = useState(p.name);
  const [to, setTo] = useState(elsewhere[0]?.key ?? "");
  const [moving, setMoving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);
  // A refusal, said beside what was refused: the rename's under its field
  // (Arugula #2435), the rest under the section.
  const [err, setErr] = useState<{ of: "rename" | "rest"; text: string } | null>(null);
  useEffect(() => setName(p.name), [p.name]);
  const target = elsewhere.find((o) => o.key === to) ?? elsewhere[0];
  const act = async (f: () => Promise<unknown>, of: "rename" | "rest" = "rest") => {
    setBusy(true);
    setErr(null);
    try {
      await f();
    } catch (e) {
      setErr({ of, text: (e as Error).message });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Section id="general" title="General" summary={joined(mine?.name ?? "Just you", p.archived ? "archived" : "active")} lede="Rename, archive, move or delete it." hooks={{ "data-project-general": p.id }}>
      <form
        class="settings-add"
        aria-label="Rename"
        onSubmit={(e) => {
          e.preventDefault();
          const n = name.trim();
          if (n && n !== p.name) void act(() => session.patch(p.id, { name: n }), "rename");
        }}
      >
        <input class="field" aria-label="Name" value={name} maxLength={100} disabled={!writes} data-project-name onInput={(e) => setName(e.currentTarget.value)} />
        {writes && (
          <button class="primary" type="submit" disabled={busy || !name.trim() || name.trim() === p.name} data-project-rename>
            Rename
          </button>
        )}
      </form>
      {err?.of === "rename" && (
        <p class="control-error" role="alert" data-project-rename-error>
          {err.text}
        </p>
      )}
      {mine?.kind === "team" && <TeamKeepsItsName team={mine.key} name={mine.name} />}
      <p class="dim" data-project-owner>
        Owner: {mine?.name ?? "Just you"}
        {p.archived ? " · archived" : ""}
      </p>
      {owns ? (
        <>
          <p>
            <button class="secondary" disabled={busy} data-project-archive={p.archived ? "unarchive" : "archive"} onClick={() => void act(() => session.patch(p.id, { archived: !p.archived }))}>
              {p.archived ? "Unarchive" : "Archive"}
            </button>{" "}
            <span class="dim">{p.archived ? "It's back in the switcher's list." : "It leaves the switcher's list. Its issues, Docs and boards stay."}</span>
          </p>
          <p>
            <button class="secondary danger" disabled={busy} data-project-delete onClick={() => setDeleting(true)}>
              Delete…
            </button>{" "}
            <span class="dim">Only while it's empty. One with anything in it is archived instead.</span>
          </p>
          {target ? (
            <form
              class="settings-add"
              aria-label="Move"
              onSubmit={(e) => {
                e.preventDefault();
                setMoving(true);
              }}
            >
              <select class="field" aria-label="Move to" value={target.key} data-project-move-to onChange={(e) => setTo(e.currentTarget.value)}>
                {elsewhere.map((o) => (
                  <option key={o.key} value={o.key}>
                    {o.name}
                  </option>
                ))}
              </select>
              <button class="secondary" type="submit" disabled={busy} data-project-move>
                Move…
              </button>
            </form>
          ) : (
            <p class="dim">You own no other team to move it to.</p>
          )}
          <p>
            <MoveSome p={p} />{" "}
            <span class="dim">Some of its repos, boards, issues and Docs, into a new project or another one.</span>
          </p>
        </>
      ) : (
        <p class="dim">Its owners archive, move and delete it.</p>
      )}
      <RecentSplits project={p.id} />
      {err?.of === "rest" && (
        <p class="control-error" data-project-general-error>
          {err.text}
        </p>
      )}
      {deleting && (
        <ConfirmRemove
          title={`Delete ${p.name}?`}
          label="Delete"
          cancel={() => setDeleting(false)}
          go={() => {
            setDeleting(false);
            void act(async () => {
              await session.remove(p.id);
              go(pathOf({ page: "home", to: "projects" }, names));
            });
          }}
        >
          <p>It goes for good. Only a project with nothing in it is deleted: no issues, boards, Docs, runs, linked repos or sessions.</p>
          <p>If it's your default, the next one becomes your default, and your machines' sessions move there.</p>
        </ConfirmRemove>
      )}
      {moving && target && (
        <ConfirmRemove
          title={`Move ${p.name} to ${target.name}?`}
          label="Move"
          cancel={() => setMoving(false)}
          go={() => {
            setMoving(false);
            void act(() => session.patch(p.id, { owner: target.key === PERSONAL ? { kind: "personal" } : { kind: "team", id: target.key } }));
          }}
        >
          <p>
            Its issues, Docs, boards, linked repos and workspaces go with it. Who can use it becomes{" "}
            {target.kind === "personal" ? "you alone" : `${target.name}'s people`}.
          </p>
          <p>Every grant over it, machines' and agent tokens', is revoked. Give them again after the move.</p>
        </ConfirmRemove>
      )}
    </Section>
  );
}

/** Under a team's project's name: renaming it isn't renaming the team. */
function TeamKeepsItsName({ team, name }: { team: string; name: string }) {
  const to = pathOf({ page: "settings", scope: "team", owner: team, section: "team-name" }, names);
  return (
    <p class="dim" data-project-rename-note>
      Renames this project. The team <i>{name}</i> keeps its name:{" "}
      <a href={to} data-project-team-settings onClick={(e) => follow(e, to)}>
        rename it in the team's settings
      </a>
      .
    </p>
  );
}

/** "Move to project…": its own page. */
function MoveSome({ p }: { p: PlatformProject }) {
  const to = pathOf({ page: "move", project: p.id }, names);
  return (
    <a class="secondary" href={to} data-project-move-some onClick={(e) => follow(e, to)}>
      Move to project…
    </a>
  );
}
