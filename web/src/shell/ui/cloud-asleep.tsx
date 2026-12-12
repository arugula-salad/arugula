// A paused Cloud workspace of the reader's, to wake (Arugula #2198,
// #2208): "dev, your Cloud workspace, is asleep. Wake it". Wake it opens
// the workspace on control (`GET /api/projects/…/workspaces/hw_…`), which
// wakes a paused box as its page does; once its daemon is back, the fleet
// dials it and what asked for this shows the box instead. A box control
// won't wake (its maker past their box-hours, say) says why, and one that
// doesn't come up in time offers Wake it again.

import { useEffect, useState } from "preact/hooks";
import { platformFetch } from "../../shared/maintenance";
import { Button } from "../../shared/kit/button";
import { shortHost } from "../fleet-model";

/** How long a woken box has to come up before Wake it is offered again. */
export const WAKE_WAIT_MS = 90_000;

/** A Cloud workspace's project and id: what wakes its box. */
export interface Workspace {
  project: string;
  workspace: string;
}

/** The line, its `data-<tag>-asleep`, `-wake` and `-wake-failed` for
 * the page that shows it. Without `workspace`, no Wake it. */
export function CloudAsleep({ name, workspace: w, tag }: { name: string; workspace?: Workspace; tag: string }) {
  const [at, setAt] = useState<{ at: "idle" } | { at: "waking" } | { at: "failed"; why: string }>({ at: "idle" });
  useEffect(() => {
    if (at.at !== "waking") return;
    const t = setTimeout(() => setAt({ at: "failed", why: "It didn't wake in time. Try again in a moment." }), WAKE_WAIT_MS);
    return () => clearTimeout(t);
  }, [at.at]);
  async function wake() {
    if (!w) return;
    setAt({ at: "waking" });
    try {
      const r = await platformFetch(`/api/projects/${encodeURIComponent(w.project)}/workspaces/${encodeURIComponent(w.workspace)}`, { credentials: "same-origin" });
      const v = (await r.json().catch(() => ({}))) as { error?: string | null; state?: string };
      if (!r.ok) return setAt({ at: "failed", why: v.error ?? `couldn't wake it (${r.status})` });
      if (v.state === "failed") return setAt({ at: "failed", why: v.error ?? "It didn't wake." });
    } catch (e) {
      setAt({ at: "failed", why: (e as Error).message });
    }
  }
  return (
    <p {...{ [`data-${tag}-asleep`]: name }}>
      <span class="dim">{shortHost(name)}, your Cloud workspace, is asleep.</span>{" "}
      {w && (
        <Button disabled={at.at === "waking"} {...{ [`data-${tag}-wake`]: "" }} onClick={() => void wake()}>
          {at.at === "waking" ? "Waking…" : "Wake it"}
        </Button>
      )}
      {at.at === "failed" && (
        <>
          {" "}
          <span class="dim" {...{ [`data-${tag}-wake-failed`]: "" }}>
            {at.why}
          </span>
        </>
      )}
    </p>
  );
}
