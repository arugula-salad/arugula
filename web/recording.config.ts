import { defineConfig } from "@playwright/test";
import { keyHeaders } from "./e2e/local-token.ts";

// `just recording`: screenshots/recording.spec.ts, one take on its own
// daemon, writes frames to REC_OUT for screenshots/encode.sh.
export default defineConfig({
  testDir: "screenshots",
  testMatch: "recording.spec.ts",
  workers: 1,
  use: { channel: "chrome", extraHTTPHeaders: keyHeaders },
});
