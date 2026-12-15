// Files and images in chat (#107): the composer's chips, the 📎 button, a
// message's pictures, players and file cards, and the viewer a picture opens
// in. Every address is control's own (same-origin, under the page's CSP: a
// `blob:` URL would be blocked, #85), and a file is shown only as its kind
// says it is safe to: pictures, video and audio inline, the rest a card that
// downloads.

import { useEffect, useRef, useState } from "preact/hooks";
import type { ChatFile } from "../proto";
import { keepFiles, keptFiles, kindText, MAX_FILES, pastedName, sizeText, tooBig, type Pending } from "./files";
import { upload } from "./files-upload";
import { Modal } from "../ui/modal";
import { ObjectChip } from "../ui/state-chip";
import { AttachIcon, CloseIcon, DownloadIcon, IconButton } from "../ui/icons";

// ---- the composer's side

/** Files chosen for the next message in `room`, uploading as they arrive.
 * With `draft` (the draft's storage key), the ones that are up are kept
 * beside its text, so leaving the room and coming back finds them still
 * attached, the upload reused (Arugula #2092). */
export function useAttachments(room: string, setError: (e: string | null) => void, draft?: string) {
  const store = draft && `${draft}:files`;
  const [kept] = useState(() => keptFiles(store ? readStore(store) : null));
  const [items, setItems] = useState<Pending[]>(kept.items);
  const aborts = useRef(new Map<string, () => void>());
  const count = useRef(Math.max(0, ...kept.items.map((x) => Number(x.key.slice(1)) || 0)));
  useEffect(() => {
    if (kept.stale.length) setError(`${kept.stale.join(", ")}: kept too long to send, attach ${kept.stale.length > 1 ? "them" : "it"} again`);
    return () => {
      for (const abort of aborts.current.values()) abort();
    };
  }, []);
  useEffect(() => {
    if (store) writeStore(store, keepFiles(items));
  }, [store, items]);
  const patch = (key: string, p: Partial<Pending>) => setItems((xs) => xs.map((x) => (x.key === key ? { ...x, ...p } : x)));

  const add = (files: File[]) => {
    const room_left = MAX_FILES - items.length;
    if (files.length > room_left) setError(`A message carries at most ${MAX_FILES} files`);
    for (const f of files.slice(0, Math.max(0, room_left))) {
      const name = pastedName(f);
      const key = `f${++count.current}`;
      const refused = tooBig(f);
      if (refused) {
        setError(`${name}: ${refused}`);
        continue;
      }
      setItems((xs) => [...xs, { key, name, size: f.size, progress: 0, state: "uploading", at: Date.now() }]);
      const up = upload(room, f, name, (p) => patch(key, { progress: p }));
      aborts.current.set(key, up.abort);
      up.done.then(
        (file) => patch(key, { state: "done", progress: 1, file }),
        (e: Error) => {
          // A cancel already took its chip away.
          if (e.message !== "Cancelled") patch(key, { state: "failed", error: e.message });
        },
      ).finally(() => aborts.current.delete(key));
    }
  };
  const remove = (key: string) => {
    aborts.current.get(key)?.();
    setItems((xs) => xs.filter((x) => x.key !== key));
  };
  return {
    items,
    add,
    remove,
    /** Ids to post: every file is up (none still going or failed). */
    ids: items.every((x) => x.state === "done") ? items.map((x) => x.file!.id) : null,
    busy: items.some((x) => x.state === "uploading"),
    clear: () => setItems([]),
  };
}

function readStore(key: string): string | null {
  try {
    return sessionStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStore(key: string, v: string | null) {
  try {
    if (v) sessionStorage.setItem(key, v);
    else sessionStorage.removeItem(key);
  } catch {
    // storage refused: the files last while the room is open
  }
}

/** Files on a paste or a drop, as a list (a pasted picture is a file). */
export function filesOf(data: DataTransfer | null): File[] {
  return data ? [...data.files] : [];
}

/** Whether a drag carries files, not text or a link. */
export function dragsFiles(e: DragEvent): boolean {
  return !!e.dataTransfer && [...e.dataTransfer.types].includes("Files");
}

/** A drop target for files (#107): the handlers, and whether a drag is
 * over it. The files go to `add`, its own composer's (a thread's reply box
 * or the room's, #1557), and the drop goes no further, so a composer inside
 * a room's list doesn't hand them to the room's too. */
export function dropTarget(over: (v: boolean) => void, add: (files: File[]) => void) {
  return {
    onDragOver: (e: DragEvent) => {
      if (!dragsFiles(e)) return;
      e.preventDefault();
      over(true);
    },
    onDragLeave: (e: DragEvent) => {
      // Moving between the target's children isn't leaving it.
      if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) over(false);
    },
    onDrop: (e: DragEvent) => {
      over(false);
      const dropped = filesOf(e.dataTransfer);
      if (!dropped.length) return;
      e.preventDefault();
      e.stopPropagation();
      add(dropped);
    },
  };
}

const onMac = /Mac|iPhone|iPad/.test(navigator.platform);

/** The key that opens the picker, as a tooltip writes it (#412): ⌘U on a
 * Mac, Ctrl+U elsewhere (on a Mac Ctrl+U is a text field's kill-line). */
export const attachHint = onMac ? "⌘U" : "Ctrl+U";

/** A keydown on a composer's form: the picker's key opens that composer's
 * file picker, so the thread's while a reply is being written and the room's
 * otherwise. The page's own shortcut (view source) is taken only here, with
 * focus in a composer. */
export function attachKey(e: KeyboardEvent) {
  if (e.code !== "KeyU" || e.shiftKey || e.altKey || e.isComposing) return;
  if (onMac ? !e.metaKey || e.ctrlKey : !e.ctrlKey || e.metaKey) return;
  const button = (e.currentTarget as HTMLElement).querySelector<HTMLButtonElement>("[data-attach-button]");
  if (!button) return;
  e.preventDefault();
  button.click();
}

/** The 📎 button: opens the system's file picker. */
export function AttachButton({ add }: { add: (files: File[]) => void }) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <input
        ref={input}
        type="file"
        multiple
        hidden
        data-attach-input
        onChange={(e) => {
          add([...(e.currentTarget.files ?? [])]);
          e.currentTarget.value = "";
        }}
      />
      <button type="button" class="compose-tool bar-btn sq" title={`Attach files (${attachHint})`} aria-label="Attach files" aria-keyshortcuts={onMac ? "Meta+U" : "Control+U"} data-attach-button onClick={() => input.current?.click()}>
        <AttachIcon />
      </button>
    </>
  );
}

/** The chips under the box: each file with its progress and a remove. */
export function AttachChips({ items, remove }: { items: Pending[]; remove: (key: string) => void }) {
  if (!items.length) return null;
  return (
    <ul class="attach-chips" aria-label="Files to send">
      {items.map((x) => (
        <li key={x.key}>
          <ObjectChip class={x.state} data-attach-chip={x.name} title={x.error ?? x.name} onRemove={() => remove(x.key)} removeLabel={`Remove ${x.name}`}>
          {x.file?.kind === "image" ? <img src={x.file.url} alt="" width="28" height="28" /> : <span class="attach-kind">{kindText({ name: x.name, mime: x.file?.mime ?? "" })}</span>}
          <span class="attach-name">{x.name}</span>
          <span class="attach-size">{x.state === "failed" ? x.error : sizeText(x.size)}</span>
          {x.state === "uploading" && <progress max="1" value={x.progress} aria-label={`Uploading ${x.name}`} />}
          </ObjectChip>
        </li>
      ))}
    </ul>
  );
}

// ---- a message's side

/** A message's files: pictures sized to fit (they open full size), players
 * for video and audio, a card for the rest. */
export function MessageFiles({ files }: { files: ChatFile[] }) {
  const [open, setOpen] = useState<ChatFile | null>(null);
  if (!files.length) return null;
  return (
    <div class="msg-files" data-msg-files>
      {files.map((f) => {
        switch (f.kind) {
          case "image":
            return (
              <button key={f.id} type="button" class="msg-image" title={f.name} aria-label={`Open ${f.name}`} data-msg-image onClick={() => setOpen(f)}>
                <img
                  src={f.url}
                  alt={f.name}
                  loading="lazy"
                  width={f.width ?? undefined}
                  height={f.height ?? undefined}
                  style={pictureSize(f)}
                />
              </button>
            );
          case "video":
            return (
              <figure key={f.id} class="msg-media">
                <video src={f.url} controls preload="metadata" playsInline aria-label={f.name} />
                <figcaption>
                  {f.name} · {sizeText(f.size)}
                </figcaption>
              </figure>
            );
          case "audio":
            return (
              <figure key={f.id} class="msg-media audio">
                <audio src={f.url} controls preload="metadata" aria-label={f.name} />
                <figcaption>
                  {f.name} · {sizeText(f.size)}
                </figcaption>
              </figure>
            );
          default:
            return <FileCard key={f.id} f={f} />;
        }
      })}
      {open && <Viewer f={open} close={() => setOpen(null)} />}
    </div>
  );
}

/** The picture's size in the room: its own, shrunk to fit 360 by 320, so
 * the frame is the picture's (UI audit #156: CSS alone sized the frame to
 * the picture's full width, a dark strip beside it) and is there before it
 * loads. A narrower room shrinks it further (`max-width`). */
const PIC_W = 360;
const PIC_H = 320;
function pictureSize(f: ChatFile): { width: string; aspectRatio: string } | undefined {
  if (!f.width || !f.height) return undefined;
  const k = Math.min(1, PIC_W / f.width, PIC_H / f.height);
  return { width: `${Math.max(1, Math.round(f.width * k))}px`, aspectRatio: `${f.width} / ${f.height}` };
}

function FileCard({ f }: { f: ChatFile }) {
  return (
    <div class="msg-file" data-msg-file={f.name}>
      <span class="attach-kind" aria-hidden="true">
        {kindText(f)}
      </span>
      <span class="msg-file-text">
        <b title={f.name}>{f.name}</b>
        <span>
          {sizeText(f.size)} · {kindText(f)}
        </span>
      </span>
      <a class="msg-file-get" href={`${f.url}?download=1`} download={f.name} title="Download" aria-label={`Download ${f.name}`} data-file-download>
        <DownloadIcon />
      </a>
    </div>
  );
}

/** A picture full size over the page; Escape or a click outside closes it. */
function Viewer({ f, close }: { f: ChatFile; close: () => void }) {
  return (
    <Modal
      class="image-viewer"
      backdropClass="image-viewer-backdrop"
      backdropProps={{ "data-image-viewer": "" }}
      label={f.name}
      close={close}
      x={false}
    >
      <img src={f.url} alt={f.name} />
      <div class="image-viewer-bar">
        <span>{f.name}</span>
        <a href={`${f.url}?download=1`} download={f.name}>
          Download
        </a>
        <IconButton label="Close" data-viewer-close onClick={close}>
          <CloseIcon size="sm" />
        </IconButton>
      </div>
    </Modal>
  );
}
