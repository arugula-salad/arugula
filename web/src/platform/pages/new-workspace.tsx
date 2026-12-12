// Create a cloud workspace's form (M179): a name and a size, made as
// `arugula cloud create` makes one (`POST /api/projects/{project}/workspaces`);
// then its page, which follows it while its box is made. In the Cloud
// workspaces page's dialog, and in Machines › Add a machine's "In the
// cloud" (Arugula #2200), where it's the way in for someone who can't
// install anything.

import { useState } from "preact/hooks";
import { platformFetch } from "../../shared/maintenance";
import { names } from "../links";
import { go, pathOf } from "../router";
import { session, type PlatformProject } from "../session";
import { FREE_IN_BETA, SIZES, type Size } from "../settings/workspace-size";

/** A cloud workspace's name, as the platform takes it (hosted::good_name). */
export const WORKSPACE_NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;

/** Whether the reader may make one of `p`'s cloud workspaces, as the
 * platform's create route allows: an owner or an editor (not a team's
 * viewer), on the cloud workspaces' list. */
export function makesWorkspaces(p: PlatformProject | undefined): boolean {
  return !!p && session.hosted && (!p.team || p.team.role !== "viewer");
}

/** Why the reader can't make one of `p`'s, when they can't. */
export function whyNoWorkspaces(): string {
  return !session.hosted ? "Cloud machines aren't open to your account yet." : "A team's owners and editors make its cloud workspaces.";
}

/** The form: `title` heads it (the dialog's; Add a machine has its own),
 * `close` is its Cancel, and it closes before going to the new one's page. */
export function NewWorkspaceForm({ project: id, close, title = true, intro }: { project: string; close: () => void; title?: boolean; intro?: string }) {
  const [name, setName] = useState("");
  const [size, setSize] = useState<Size>("small");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const submit = async (e: Event) => {
    e.preventDefault();
    const n = name.trim();
    if (!WORKSPACE_NAME.test(n)) return setErr("A name: letters, digits, '-', '_' and '.', up to 64, starting with a letter or digit.");
    setBusy(true);
    setErr("");
    try {
      const r = await platformFetch(`/api/projects/${encodeURIComponent(id)}/workspaces`, {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name: n, spec: { size } }),
      });
      const v = (await r.json().catch(() => ({}))) as { id?: string; error?: string };
      if (!r.ok || !v.id) throw new Error(v.error ?? `Request failed (${r.status})`);
      close();
      go(pathOf({ page: "workspace", project: id, workspace: v.id }, names));
    } catch (e) {
      setErr((e as Error).message);
      setBusy(false);
    }
  };
  return (
    <form onSubmit={(e) => void submit(e)} data-hosted-new-form>
      {title && <h2>Create a cloud workspace</h2>}
      {intro && <p>{intro}</p>}
      <p class="dim">
        Its box is made now and joins the project in a minute or two. Its repos, packages and setup script come after, with Edit on its page or <code>arugula cloud edit</code>.
      </p>
      <p class="dim" data-hosted-new-price>
        {FREE_IN_BETA}
      </p>
      <label>
        Name
        <input autofocus required value={name} placeholder="dev" data-hosted-new-name onInput={(e) => setName(e.currentTarget.value)} />
      </label>
      <fieldset class="hosted-new-sizes">
        <legend>Size</legend>
        {SIZES.map((s) => (
          <label key={s.size} class="control-check">
            <input type="radio" name="size" value={s.size} checked={size === s.size} data-hosted-new-size={s.size} onChange={() => setSize(s.size)} />
            <span>{s.label}</span>
          </label>
        ))}
      </fieldset>
      {err && (
        <p class="control-error" role="alert" data-hosted-new-error>
          {err}
        </p>
      )}
      <div class="prompt-buttons">
        <button type="button" class="secondary" onClick={close}>
          Cancel
        </button>
        <button type="submit" class="primary" disabled={busy} data-hosted-new-create>
          {busy ? "Creating…" : "Create"}
        </button>
      </div>
    </form>
  );
}
