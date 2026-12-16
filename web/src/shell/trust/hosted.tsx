// Hosted machines in Machines (M178): the cloud workspaces this account
// reaches, labelled "Hosted: the operator can read". Arugula enrolls them
// into their projects on control's word (aru-141, #2305): there's no
// delegation for an owner to allow or stop here since device keys went
// (#1007).

import { useEffect, useState } from "preact/hooks";
import { api, type ControlSession } from "../control";
import { machineState } from "../ui/hosts";
import { platformFetch } from "../../shared/maintenance";
import { HOSTED_LABEL } from "../../shared/hosted";
import type { PlatformProjects } from "../../shared/proto.gen";
import { Chip } from "../../shared/ui/state-chip";

export function HostedMachines({ s }: { s: ControlSession }) {
  // Whether hosted workspaces are open to this account (the platform's
  // `hosted`): then the section shows even before there's one.
  const [open, setOpen] = useState(false);
  useEffect(() => {
    void api<PlatformProjects>("/api/projects", undefined, platformFetch).then(
      (p) => setOpen(!!p?.hosted),
      () => {},
    );
  }, []);
  const hosted = s.daemons.filter((d) => d.hosted);
  if (!hosted.length && !open) return null;
  return (
    <>
      {/* One noun, and the label as a dim chip (UI audit #184). */}
      <h3 class="control-group">Cloud workspaces</h3>
      <p class="dim">
        Cloud workspaces run Arugula in a box Arugula's operator runs, so they're labelled <Chip kind="tag" class="control-label">{HOSTED_LABEL}</Chip>:
        whoever runs a VM can read its memory. Only a project's people reach its cloud workspaces.
      </p>
      {hosted.length ? (
        <ul class="control-devices" data-hosted-machines>
          {hosted.map((d) => (
            <li key={d.id} data-device={d.id} data-hosted>
              <span>
                {d.name}
                <span class="dim">
                  {" · "}
                  {machineState(d.name)}
                </span>
                <Chip kind="tag" class="control-label" data-hosted-label>
                  {HOSTED_LABEL}
                </Chip>
              </span>
              <span />
            </li>
          ))}
        </ul>
      ) : null}
      <p class="dim control-explain" data-hosted-enrolls>
        Arugula adds cloud workspaces to the projects that use them.
      </p>
    </>
  );
}
