import { defineConfig } from "@playwright/test";
import { keyHeaders } from "./e2e/local-token.ts";

// `just screenshots`: screenshots/shots.spec.ts starts its own daemon (it
// restarts it for the "restored" shot) and writes to SHOTS_OUT, the site's
// apps/site/public/img in a checkout of arugula-salad/site. The launch
// recording is recording.config.ts's.
export default defineConfig({
  testDir: "screenshots",
  testIgnore: "recording.spec.ts",
  timeout: 90_000,
  workers: 1,
  use: { channel: "chrome", extraHTTPHeaders: keyHeaders },
});
