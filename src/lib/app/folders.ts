import { commands } from "$lib/api";
import { attempt, library } from "./library.svelte";

/** Lets the user choose a folder and starts to read it. Returns whether one was added. */
export async function addFolder(): Promise<boolean> {
  const folder = await attempt(commands.chooseFolder());
  if (folder === undefined || folder === null) return false;
  library.changed(true);
  await library.loadJobs();
  return true;
}
