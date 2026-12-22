import { vi } from "vitest";
import { commands } from "$lib/api";

type Commands = typeof commands;
type Name = keyof Commands;
type Command = (...args: unknown[]) => Promise<unknown>;

/**
 * Keeps the answers of a command back until the test lets them go, for what a user does
 * before the screen has changed. The command itself runs at once, as Rust would run it.
 * `vi.restoreAllMocks()` ends it.
 */
export function hold<N extends Name>(name: N) {
  const all = commands as unknown as Record<string, Command>;
  const real = commands[name] as unknown as Command;
  const calls: Parameters<Commands[N]>[] = [];
  let waiting: (() => void)[] = [];
  let held = true;
  vi.spyOn(all, name).mockImplementation(async (...args) => {
    calls.push(args as Parameters<Commands[N]>);
    const answer = await real(...args);
    if (held) await new Promise<void>((go) => waiting.push(go));
    return answer;
  });
  /** Lets go what waits, in the order asked. With `true` later answers come at once too. */
  function letGo(forGood = false) {
    if (forGood) held = false;
    const kept = waiting;
    waiting = [];
    kept.forEach((go) => go());
  }
  return {
    calls,
    letGo,
    /** Waits until this many answers are kept back. */
    waits: (count = 1) =>
      vi.waitFor(() => {
        if (waiting.length < count) throw new Error(`${name}: ${waiting.length} of ${count} wait`);
      }),
  };
}
