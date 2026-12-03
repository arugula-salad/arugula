// A Google Doc or Sheet as a block (#1801): crates/daemon/src/embed_block.rs,
// config `{url}`. The provider's own page in a frame on its own origin
// (arugula_proto::embed::PROVIDERS, which also writes the CSP's frame-src):
// sandboxed, credentialless and sent no referrer, so no session of the
// reader's goes with it. Our chrome above it names the provider's domain;
// nothing inside the frame is ours to style.
//
// The first view without `client` (ViewProps alone): all it has is its
// state, which is the shape a sandboxed view of someone else's takes.

import { Button } from "../../shared/kit/button";
import { Row } from "../../shared/kit/row";
import { ExternalIcon } from "../../shared/ui/icons";
import { BlockLoading } from "./block-states";
import { registerView, type ViewProps } from "./view";

/** A link the state names, if it's the provider's https page. */
function onDomain(url: string, domain: string): string | null {
  try {
    const u = new URL(url);
    return u.protocol === "https:" && u.hostname === domain ? u.href : null;
  } catch {
    return null;
  }
}

function EmbedBlock({ state: s }: ViewProps<"embed">) {
  if (!s) return <BlockLoading what="the page" />;
  const src = onDomain(s.src, s.domain);
  const open = onDomain(s.url, s.domain);
  return (
    // The browser block's layout: a column, and a frame painted white for a web page.
    <div class="browser" data-embed={s.provider}>
      <Row
        label={s.domain}
        title={s.provider_name}
        meta={[
          open ? (
            <Button data-embed-open onClick={() => window.open(open, "_blank", "noopener,noreferrer")}>
              Open in {s.provider_name} <ExternalIcon size="xs" />
            </Button>
          ) : null,
        ]}
      />
      <iframe
        class="browser-frame"
        src={src ?? "about:blank"}
        title={`${s.provider_name}, from ${s.domain}`}
        sandbox="allow-scripts allow-same-origin allow-popups allow-forms"
        referrerpolicy="no-referrer"
        // Not in Preact's types yet. Chromium has it as a boolean property,
        // which "" would turn off; elsewhere it's an attribute it ignores.
        {...{ credentialless: true }}
      />
    </div>
  );
}

registerView("embed", {
  Body: EmbedBlock,
  title: (s) => s.provider_name,
  text: (s) => `${s.provider_name}: ${s.url}\n(The page is in a frame from ${s.domain}: it can't be read from here.)`,
});
