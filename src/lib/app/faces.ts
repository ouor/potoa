import { commands } from "$lib/api";
import { attempt, library } from "./library.svelte";
import { settings } from "./settings.svelte";

/** Said wherever the user is asked about it. */
export const FACES_STAY = "얼굴 정보는 이 PC에만 있고 설정에서 모두 지울 수 있어요";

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
