// Files and images in chat (#107): choosing them, uploading each with its
// progress, and the words for a file's size and kind. A file goes up as soon
// as it's chosen (`POST /api/chat/rooms/{id}/files?name=`, the bytes the
// body), is kept for its uploader, and a message is posted with the ids
// (`ChatPost.files`). The limits are control's; they are checked here only
// to refuse early. A control sets its own file limit (100 MB on the hosted
// one, whose files are in a bucket: Arugula #125; 10 MB on one that keeps
// them in its database) and refuses past it, saying so.

import type { ChatFile } from "../proto";

/** The most any control takes: the hosted one's. */
export const MAX_FILE_BYTES = 100 * 1024 * 1024;
export const MAX_FILES = 10;

/** One file on its way into a message. */
export interface Pending {
  key: string;
  name: string;
  size: number;
  /** 0 to 1 of the bytes sent. */
  progress: number;
  state: "uploading" | "done" | "failed";
  /** Control's row for it, once it's up. */
  file?: ChatFile;
  error?: string;
  /** When it started up (ms): control forgets an upload nobody posts an
   * hour after it (Arugula #2092). */
  at?: number;
}

/** How long a staged upload is kept with its draft: under control's hour
 * (`UNATTACHED_MS`), so a restored chip is never one control has already
 * swept, and its send doesn't fail. */
export const KEPT_MS = 50 * 60 * 1000;

/** The uploads staged in a draft, kept beside its text (`chat.draft:…`)
 * so leaving the room and coming back finds them still attached
 * (Arugula #2092): only the ones that are up, and only while control still
 * has them. What it dropped is said in `stale`. */
export function keptFiles(raw: string | null, now = Date.now()): { items: Pending[]; stale: string[] } {
  let all: Pending[] = [];
  try {
    const v: unknown = raw ? JSON.parse(raw) : [];
    if (Array.isArray(v)) all = v.filter((x): x is Pending => !!x && typeof x === "object" && typeof x.key === "string" && !!x.file?.id);
  } catch {
    // not ours, or cut short: none kept
  }
  const live = (x: Pending) => x.at !== undefined && now - x.at < KEPT_MS;
  return {
    items: all.filter(live).map((x): Pending => ({ ...x, state: "done", progress: 1 })).slice(0, MAX_FILES),
    stale: all.filter((x) => !live(x)).map((x) => x.name),
  };
}

/** What `keptFiles` reads back: the staged files that are up. */
export function keepFiles(items: Pending[]): string | null {
  const done = items.filter((x) => x.state === "done" && x.file);
  return done.length ? JSON.stringify(done.map(({ key, name, size, file, at }) => ({ key, name, size, file, at }))) : null;
}

/** `1.4 MB`, `812 KB`, `37 B`. */
export function sizeText(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  const mb = n / (1024 * 1024);
  return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`;
}

/** The short word on a file's card: its extension, else its type. */
export function kindText(f: Pick<ChatFile, "name" | "mime">): string {
  const ext = /\.([A-Za-z0-9]{1,5})$/.exec(f.name)?.[1];
  if (ext) return ext.toUpperCase();
  const sub = f.mime.split("/")[1];
  return f.mime === "application/octet-stream" || !sub ? "FILE" : sub.toUpperCase().slice(0, 5);
}

/** A pasted picture has a name like "image.png" (or none); give it one that
 * says when, so several don't all read the same. */
export function pastedName(f: File, now = new Date()): string {
  if (f.name && !/^image\.\w+$/i.test(f.name)) return f.name;
  const ext = /^image\/(png|jpeg|gif|webp)$/.exec(f.type)?.[1]?.replace("jpeg", "jpg") ?? "png";
  const p = (n: number) => String(n).padStart(2, "0");
  return `pasted-${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}-${p(now.getHours())}${p(now.getMinutes())}${p(now.getSeconds())}.${ext}`;
}

/** Why `f` can't be sent at all, or null. */
export function tooBig(f: { size: number }): string | null {
  if (f.size === 0) return "That file is empty";
  if (f.size > MAX_FILE_BYTES) return `A file is at most ${sizeText(MAX_FILE_BYTES)}`;
  return null;
}
