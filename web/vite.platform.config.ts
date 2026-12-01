import { copyFileSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig, type Plugin } from "vite";

// The app (M150, Arugula #989): its own build of app.html (src/app/main.tsx)
// into dist-platform/, which the cloud embeds and serves on app.arugula.io
// through the hub (M151). Its module ids go to dist-platform.modules.json for
// the bundle check (`check-imports.mjs --bundle … --forbid trust`): it may
// hold the shell (aru-141), but not control's trust pages.
//
// `just dev-platform` serves it on 127.0.0.1:7691 next to `just dev-control`
// (7690), with control's paths sent there: the browser's session cookie is
// the same host's, so signing in on control's page signs this page in. The
// relay's sockets (`/api/relay/…`) go there too, for the app's panes.
const control = process.env.DEV_CONTROL_ORIGIN ?? `http://127.0.0.1:${process.env.DEV_CONTROL_PORT ?? 7690}`;

// Installable (Arugula #1694): Android's Chrome installs only a standalone
// app with 192 and 512 PNG icons. Lagoon dark's canvas (kit/tokens.css) for
// the splash and the bar, as appearance.ts sets theme-color once it runs.
const MANIFEST = {
  id: "/",
  name: "Arugula",
  short_name: "Arugula",
  start_url: "/",
  scope: "/",
  display: "standalone",
  background_color: "#051519",
  theme_color: "#051519",
  icons: [
    { src: "/icon.svg", sizes: "any", type: "image/svg+xml" },
    { src: "/icon-192.png", sizes: "192x192", type: "image/png" },
    { src: "/icon-512.png", sizes: "512x512", type: "image/png" },
    { src: "/icon-maskable-512.png", sizes: "512x512", type: "image/png", purpose: "maskable" },
  ],
};

const ICONS = ["favicon.ico", "icon.svg", "icon-192.png", "icon-512.png", "icon-maskable-512.png"];

/** The build's module ids, for the bundle check; app.html as index.html;
 * and the icons, without the shell's other public files (its manifest, the
 * key probe), which aren't the platform page's. */
function platformBuild(): Plugin {
  const here = import.meta.dirname;
  return {
    name: "arugula-platform-build",
    apply: "build",
    generateBundle() {
      writeFileSync(resolve(here, "dist-platform.modules.json"), JSON.stringify([...this.getModuleIds()].sort(), null, 1));
    },
    writeBundle(o) {
      const out = o.dir ?? resolve(here, "dist-platform");
      renameSync(resolve(out, "app.html"), resolve(out, "index.html"));
      for (const f of ICONS) copyFileSync(resolve(here, "public", f), resolve(out, f));
      // Its own manifest (M156): the name and icons, so it looks right when
      // the hub's app opens it. An app to install (#1694), but push stays the
      // hub's app's ("Push stays on the hub's app"), so it has no worker:
      // Chrome installs without one, and the hub's taps open it here.
      writeFileSync(resolve(out, "app.webmanifest"), JSON.stringify(MANIFEST, null, 1));
    },
  };
}

/** This build's version, the workspace's (Cargo.toml), as vite.config.ts
 * reads it: what Send feedback says it was sent from (#1240). */
function version(): string {
  const toml = readFileSync(resolve(import.meta.dirname, "../Cargo.toml"), "utf8");
  const v = toml.match(/^\[workspace\.package\][^[]*?^version = "([^"]+)"/m)?.[1];
  if (!v) throw new Error("Cargo.toml: no [workspace.package] version");
  return v;
}

export default defineConfig({
  plugins: [platformBuild()],
  publicDir: false,
  define: {
    "import.meta.env.VITE_CONTROL_ORIGIN": JSON.stringify(process.env.VITE_CONTROL_ORIGIN ?? ""),
    "import.meta.env.VITE_ARUGULA_VERSION": JSON.stringify(version()),
  },
  // The page serves every route itself: an address Vite doesn't know is app.html.
  appType: "spa",
  server: {
    host: "127.0.0.1",
    port: Number(process.env.DEV_PLATFORM_PORT ?? 7691),
    strictPort: true,
    proxy: {
      // Control checks a session's Origin is its own.
      "/api": { target: control, changeOrigin: true, headers: { origin: control }, ws: true },
    },
  },
  build: {
    outDir: "dist-platform",
    emptyOutDir: true,
    target: "es2022",
    rollupOptions: { input: { app: "app.html" } },
  },
});
