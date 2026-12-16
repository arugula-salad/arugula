// What the service worker answers notifications to (M29), kept in
// IndexedDB: the worker can't read `localStorage`, where the page keeps
// its directory, so the page copies what it needs here.
//
// The database once held this browser's device keys too (aru-141 retired
// them, #1007): `forgetDeviceKeys` deletes what a browser from before kept.

// Frozen (#504): the name the worker directory has always been kept under.
const DB = "illogical-device";

function open(): Promise<IDBDatabase> {
  return new Promise((res, rej) => {
    const r = indexedDB.open(DB, 1);
    r.onupgradeneeded = () => r.result.createObjectStore("kv");
    r.onsuccess = () => res(r.result);
    r.onerror = () => rej(r.error);
  });
}

async function kv<T>(mode: IDBTransactionMode, fn: (s: IDBObjectStore) => IDBRequest | void): Promise<T | undefined> {
  const db = await open();
  return new Promise((res, rej) => {
    const tx = db.transaction("kv", mode);
    const req = fn(tx.objectStore("kv"));
    tx.oncomplete = () => res(req ? (req.result as T) : undefined);
    tx.onerror = () => rej(tx.error);
  });
}

/** A daemon the service worker may answer a notification to: its Noise
 * key, as control's directory gives it, and how to reach it. */
export interface WorkerDaemon {
  id: string;
  noise: string;
  direct: string[];
  relay: string;
}

export async function saveWorkerDirectory(daemons: WorkerDaemon[]): Promise<void> {
  await kv("readwrite", (s) => void s.put(daemons, "worker-directory"));
}

export async function loadWorkerDirectory(): Promise<WorkerDaemon[]> {
  return (await kv<WorkerDaemon[]>("readonly", (s) => s.get("worker-directory"))) ?? [];
}

/** Delete the device keys and the place in an account that a browser from
 * before aru-141 kept here: nothing uses them now. */
export async function forgetDeviceKeys(): Promise<void> {
  await kv("readwrite", (s) => {
    for (const k of ["keys", "prf", `enrollment:${location.origin}`]) s.delete(k);
  });
}
