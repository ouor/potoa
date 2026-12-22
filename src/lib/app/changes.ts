import { commands, type Change, type Outcome } from "$lib/api";
import { attempt, library } from "./library.svelte";
import { say } from "./toasts.svelte";

/**
 * Runs something the user can take back: shows the result and a toast with "취소".
 * Returns whether it worked.
 */
export async function change(
  outcome: Promise<Outcome<Change>>,
  text: (change: Change) => string,
): Promise<boolean> {
  const done = await attempt(outcome);
  if (!done) return false;
  // Everything was like that already: nothing to say or take back.
  if (done.count === 0) return true;
  library.changed(true);
  say(text(done), { label: "취소", run: () => void undo() });
  return true;
}

/** Takes back the last step of any kind. */
export async function undo() {
  const last = await commands.getLastChange();
  if (last.status === "ok" && !last.data) return say("취소할 것이 없어요");
  if (!(await attempt(commands.undo()))) return;
  library.changed(true);
  say("방금 한 일을 취소했어요");
}
