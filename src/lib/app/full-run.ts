import { commands } from "$lib/api";
import { attempt, library } from "./library.svelte";
import { setup } from "./setup.svelte";
import { say } from "./toasts.svelte";

/** Analyzes all photos (RUN-5). Ends the first run. Returns whether it has started. */
export async function startFullRun(): Promise<boolean> {
  if ((await attempt(commands.startFullRun())) === undefined) return false;
  await library.loadJobs();
  setup.finish();
  say("분석을 시작했어요. 끝난 사진부터 찾을 수 있어요");
  return true;
}
