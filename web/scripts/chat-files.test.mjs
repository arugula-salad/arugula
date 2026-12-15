// Chat's files (#107): the words for a file's size and kind, and the name a
// pasted picture gets. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { keepFiles, keptFiles, KEPT_MS, kindText, MAX_FILE_BYTES, pastedName, sizeText, tooBig } from "../src/shared/chat/files.ts";

test("sizes read short", () => {
  assert.equal(sizeText(37), "37 B");
  assert.equal(sizeText(2048), "2 KB");
  assert.equal(sizeText(1.4 * 1024 * 1024), "1.4 MB");
  assert.equal(sizeText(25 * 1024 * 1024), "25 MB");
});

test("a card says what a file is by its extension, else its type", () => {
  assert.equal(kindText({ name: "plan.pdf", mime: "application/pdf" }), "PDF");
  assert.equal(kindText({ name: "Makefile", mime: "text/plain" }), "PLAIN");
  assert.equal(kindText({ name: "blob", mime: "application/octet-stream" }), "FILE");
});

test("a pasted picture is named for when it was pasted; a real name stays", () => {
  const at = new Date(2026, 9, 24, 9, 5, 7);
  assert.equal(pastedName({ name: "image.png", type: "image/png" }, at), "pasted-2026-10-24-090507.png");
  assert.equal(pastedName({ name: "", type: "image/jpeg" }, at), "pasted-2026-10-24-090507.jpg");
  assert.equal(pastedName({ name: "plan.pdf", type: "application/pdf" }, at), "plan.pdf");
});

test("a file over the limit, or empty, is refused before it goes up", () => {
  assert.equal(tooBig({ size: MAX_FILE_BYTES }), null);
  assert.match(tooBig({ size: MAX_FILE_BYTES + 1 }), /at most 100 MB/);
  assert.match(tooBig({ size: 0 }), /empty/);
});

test("a draft keeps its staged files that are up, and drops one control has swept (Arugula #2092)", () => {
  const now = 10 * KEPT_MS;
  const file = (id) => ({ id, name: `${id}.png`, mime: "image/png", kind: "image", size: 8, url: `/f/${id}` });
  const raw = keepFiles([
    { key: "f1", name: "a.png", size: 8, progress: 1, state: "done", file: file("a"), at: now - 60_000 },
    { key: "f2", name: "b.png", size: 8, progress: 0.4, state: "uploading", at: now },
    { key: "f3", name: "c.png", size: 8, progress: 0, state: "failed", error: "no", at: now },
    { key: "f4", name: "old.png", size: 8, progress: 1, state: "done", file: file("old"), at: now - KEPT_MS },
  ]);
  const { items, stale } = keptFiles(raw, now);
  assert.deepEqual(items.map((x) => [x.key, x.state, x.file.id]), [["f1", "done", "a"]]);
  assert.deepEqual(stale, ["old.png"]);
  assert.equal(keepFiles([]), null);
  assert.deepEqual(keptFiles("not json", now), { items: [], stale: [] });
  assert.deepEqual(keptFiles(null, now), { items: [], stale: [] });
});
