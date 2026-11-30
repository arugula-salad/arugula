// The fixture page for a deploy's card (Arugula #1629): waiting for
// approval, applied and failed, from plain data, so deploy-card.spec.ts
// needs no platform. The waiting one's hash is made up, so its check says
// not to approve it: no passkey is asked for.

import { render } from "preact";
import "../src/shared/style.css";
import "../src/shared/buttons.css";
import "../src/platform/platform.css";
import "../src/platform/swarm.css";
import { apply as applyAppearance } from "../src/shared/appearance";
import { DeployCard, type Deploy } from "../src/platform/pages/deploy";

const at = Date.now() - 3 * 3_600_000;
const deploy = (id: string, state: string, extra: Partial<Deploy> = {}): Deploy =>
  ({
    id,
    project: { id: "prj_fixture", name: "arugula" },
    environment: { id: "env_prod", name: "production", driver: "fly" },
    source: { kind: "commit", ref: "c41e0a2b9d3f7e1a0c5b8d2e4f6a1b3c5d7e9f0a", where: "github.com/arugula-salad/arugula" },
    plan: "sha256:9f2c41e0a2b9d3f7e1a0c5b8d2e4f6a1b3c5d7e9f0a1b2c3d4e5f60718293a4b",
    plan_text: "fly deploy --image registry.fly.io/arugula:c41e0a2b",
    roll_back: null,
    state,
    planned_by: "acc_ada",
    planned_by_name: "Ada",
    agent: null,
    subject: "Forge blocks on the kit",
    created_at: at,
    requested_at: at,
    operation: { body: '{"deploy":"' + id + '"}', hash: "0".repeat(64) },
    planned_event: null,
    stale: null,
    may_approve: true,
    approvals: [],
    events: [],
    log: { verified: 1 },
    ...extra,
  }) as unknown as Deploy;

applyAppearance();
render(
  <main class="platform" style="max-width:760px;margin:24px auto">
    <div class="sw-page" style="display:grid;gap:16px;align-content:start">
      <DeployCard d={deploy("dep_pending", "pending")} link />
      <DeployCard d={deploy("dep_applied", "succeeded")} link />
      <DeployCard d={deploy("dep_failed", "failed")} planOpen />
    </div>
  </main>,
  document.getElementById("root")!,
);
