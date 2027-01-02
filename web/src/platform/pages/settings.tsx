// Settings (Arugula #1104, Lift 7): one list a scope, You at `/settings`,
// Project and Team, each with a picker for which one (../settings/scopes.tsx).
// Each section is a kit Row with what's set, opening in place
// (shared/ui/settings-list.tsx). The scope, which one and the section are
// the address (../paths.ts), so a link opens a section; an old link's
// `#section` lands on it too. A machine's are a scope too, Machine (Arugula
// #2186): a machine's menu's Settings… opens it at the machine shown.
//
// On a computer, its sections are the list beside it (One layout, Arugula
// #2467): a click there opens one, alone in the thing; none open, the
// thing is the whole list, as on a phone.
//
// Beside it, the work sections' agent column (../../shared/kit/work-frame,
// Arugula #2465): nobody is in charge of a setting, so it's the chief of
// staff, of the project shown or else the one you're in.

import { Tabs } from "../../shared/kit/tabs";
import { AgentColumn, WorkFrame } from "../../shared/kit/work-frame";
import { usePhone, useSubscribe } from "../../shared/ui/hooks";
import { useState } from "preact/hooks";
import { WorkList } from "../../shared/kit/work-list";
import { SettingsList, type SettingsRowSaid } from "../../shared/ui/settings-list";
import { names } from "../links";
import { follow, go, pathOf, type SettingsRoute } from "../router";
import { currentProject } from "../current-project";
import { session } from "../session";
import { choicesOf, scopeRoute, SCOPE_KEYS, SCOPES, type SettingsScope } from "../settings/scopes";
import { useMachines } from "./machine-settings";

export function SettingsPage({ r }: { r: SettingsRoute }) {
  useSubscribe((fn) => session.subscribe(fn));
  const scope = SCOPES[r.scope] as SettingsScope;
  const at = (s: string | null): string => pathOf({ ...r, section: s ?? undefined, ...(r.scope === "project" && s !== "repos" ? { link: undefined } : {}) } as SettingsRoute, names);
  const project = r.scope === "project" ? r.project : currentProject();
  const phone = usePhone();
  const [rows, setRows] = useState<SettingsRowSaid[] | null>(null);
  const siblings = rows?.map((row) => {
    const href = at(row.id);
    return { key: row.id, title: row.title, meta: row.summary ? [row.summary] : undefined, href };
  });
  return (
    <WorkFrame
      class="settings-host"
      data-settings-page={r.scope}
      {...hooksOf(r)}
      // At mid widths ✦ folds, not the list of sections (P11; Aaron, round 5).
      keepOpen
      list={phone ? undefined : <WorkList keepOpen label={scope.title} all={at(null)} items={siblings ?? null} current={r.section} empty="Nothing to set here" go={follow} data-work-list-of="settings" />}
      agent={project ? <AgentColumn project={project} /> : null}
    >
      <SettingsList
        onSections={phone ? undefined : setRows}
        label="Settings"
        section={r.section}
        hrefOf={at}
        go={go}
        header={
          <>
            <h1>Settings</h1>
            <div class="settings-scopes" data-settings-scopes>
              <Tabs
                label="Settings for"
                tabs={SCOPE_KEYS.filter((k) => scopeRoute(k)).map((k) => ({ id: k, title: SCOPES[k].title }))}
                current={r.scope}
                onPick={(k) => {
                  const next = k !== r.scope && scopeRoute(k as SettingsRoute["scope"]);
                  if (next) go(pathOf(next, names));
                }}
              />
            </div>
            {scope.pick && <ScopePick r={r} label={scope.pick} />}
          </>
        }
      >
        {(scope.sections as (r: SettingsRoute) => preact.ComponentChildren)(r)}
      </SettingsList>
    </WorkFrame>
  );
}

/** The `data-*` hooks the scope's page had before it was a scope. */
function hooksOf(r: SettingsRoute): Record<string, string> {
  if (r.scope === "you") return { "data-platform-settings": "" };
  if (r.scope === "project") return { "data-project-settings": r.project };
  if (r.scope === "team") return { "data-owner-settings": r.owner };
  return { "data-machine-settings-page": r.machine ?? "" };
}

/** Which machine, project or team: the scope's picker. */
function ScopePick({ r, label }: { r: SettingsRoute; label: string }) {
  const { machines } = useMachines();
  const choices = r.scope === "machine" ? (machines ?? []) : choicesOf(r);
  const value = r.scope === "machine" ? (r.machine ?? "") : r.scope === "project" ? r.project : r.scope === "team" ? r.owner : "";
  const pick = (id: string) => {
    // The same section in the next one, where it has it; the list falls back to its first.
    const next: SettingsRoute =
      r.scope === "machine"
        ? { page: "settings", scope: "machine", machine: id, section: r.section }
        : r.scope === "project"
          ? { page: "settings", scope: "project", project: id, section: r.section }
          : { page: "settings", scope: "team", owner: id, section: r.section };
    go(pathOf(next, names));
  };
  return (
    <label class="settings-pick">
      <span>{label}</span>
      <select class="field" value={value} data-settings-pick={r.scope} disabled={choices.length === 0} onChange={(e) => pick(e.currentTarget.value)}>
        {!choices.some((c) => c.id === value) && <option value={value}>{r.scope === "machine" && !machines ? "Loading…" : "Choose one"}</option>}
        {choices.map((c) => (
          <option key={c.id} value={c.id}>
            {c.name}
          </option>
        ))}
      </select>
    </label>
  );
}
