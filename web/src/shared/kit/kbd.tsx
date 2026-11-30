// Kbd (kit §4.1, 7): a key, as a small raised chip. `keys` is one key or a
// sequence ("g o" is two chips). A touch-only device hides it until a
// hardware key is pressed (`data-key-chip`, shared/ui/keyboard.ts).

import "./kit.css";

export function Kbd({ keys }: { keys: string }) {
  return (
    <>
      {keys.split(" ").map((k, i) => (
        <kbd key={i} class="k-kbd" data-kit="kbd" data-key-chip>
          {k}
        </kbd>
      ))}
    </>
  );
}
