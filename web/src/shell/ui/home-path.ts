// Your work's folders as people say them (Arugula #1396): `~/dev/x` for
// `/home/me/dev/x`, the machine's home guessed from its conversations' paths.

/** `~/dev/x` for `/home/me/dev/x`, with `home` the daemon's home. */
export function tilde(path: string, home: string | null): string {
  return home && (path === home || path.startsWith(home + "/")) ? "~" + path.slice(home.length) : path;
}

/** The home in these folders: the first `home/<name>` anywhere (/var/home on
 * Fedora Atomic, or a home under another folder), else /Users/<name> or /root. */
export function homeOf(cwds: string[]): string | null {
  for (const cwd of cwds) {
    const m = /^(.*?\/home\/[^/]+|\/Users\/[^/]+|\/root)(\/|$)/.exec(cwd);
    if (m) return m[1]!;
  }
  return null;
}
