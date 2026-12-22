import { commands } from "$lib/api";
import { attempt, library } from "./library.svelte";
import { settings } from "./settings.svelte";

/** Keeps the answer to whether faces may be looked for. Returns whether it was kept. */
export async function allowFaces(allowed: boolean): Promise<boolean> {
  const kept = await attempt(commands.setFacesEnabled(allowed));
  await settings.readFaces();
  return kept !== undefined;
}

/** "얼굴 찾기": allows it and starts. Returns whether it has started. */
export async function findFaces(): Promise<boolean> {
  if (!(await allowFaces(true))) return false;
  const started = await attempt(commands.startFaces());
  await library.loadJobs();
  library.changed(true);
  return started !== undefined;
}
