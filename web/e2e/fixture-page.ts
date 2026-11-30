// A fixture page (a .tsx beside the specs) built with Vite into one HTML
// document, script and style inline, so no daemon serves it: a spec routes
// its address to it.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const MAIN = new URL("../src/app/main.tsx", import.meta.url);

type Out = { type: string; fileName: string; code?: string; source?: string | Uint8Array };
const built = new Map<string, Promise<string>>();

/** `entry` built: its script and its style. */
async function bundle(entry: string): Promise<{ js: string; css: string }> {
  const out = (await build({
    root: ROOT,
    configFile: false,
    oxc: { jsx: { runtime: "automatic", importSource: "preact" } },
    logLevel: "silent",
    build: {
      write: false,
      target: "es2022",
      lib: { entry, formats: ["es"], fileName: "page" },
      cssCodeSplit: false,
      // The emoji table is a dynamic import: one script has it too.
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  })) as { output: Out[] } | { output: Out[] }[];
  const files = Array.isArray(out) ? out.flatMap((o) => o.output) : out.output;
  return {
    js: files.find((f) => f.type === "chunk")?.code ?? "",
    css: files
      .filter((f) => f.fileName.endsWith(".css"))
      .map((f) => String(f.source))
      .join("\n"),
  };
}

/** The style of the app's own sheets, the ones src/app/main.tsx imports, in its order. */
async function appSheets(): Promise<string> {
  const imports = [...readFileSync(MAIN, "utf8").matchAll(/^import "(\.[^"]+\.css)";$/gm)].map((m) => `import ${JSON.stringify(fileURLToPath(new URL(m[1]!, MAIN)))};`);
  const dir = mkdtempSync(join(tmpdir(), "arugula-sheets-"));
  try {
    writeFileSync(join(dir, "sheets.ts"), imports.join("\n"));
    return (await bundle(join(dir, "sheets.ts"))).css;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/** `entry`'s HTML, built once per worker. `appLast`: the cascade as the
 * built app has it, the app's own sheets (style.css and the rest main.tsx
 * imports) again after everything else. The build puts the kit's and the
 * components' sheets in shared chunks that load first, so a rule of
 * style.css wins a tie there that it loses here (Arugula #1616). */
export function fixturePage(entry: string, { appLast = false }: { appLast?: boolean } = {}): Promise<string> {
  const path = fileURLToPath(new URL(entry, import.meta.url));
  const key = `${path}${appLast ? "#app-last" : ""}`;
  if (!built.has(key)) {
    built.set(
      key,
      (async () => {
        const { js, css } = await bundle(path);
        const last = appLast ? await appSheets() : "";
        return `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><style>${css}</style>${last && `<style>${last}</style>`}</head><body><div id="root"></div><script type="module">${js.replaceAll("</script", "<\\/script")}</script></body></html>`;
      })(),
    );
  }
  return built.get(key)!;
}
