import { commands, type Folder } from "$lib/api";
import { count, josa, photoCount } from "$lib/text";
import { attempt, library } from "./library.svelte";

/** Lets the user choose a folder and starts to read it. Returns whether one was added. */
export async function addFolder(): Promise<boolean> {
  const folder = await attempt(commands.chooseFolder());
  if (folder === undefined || folder === null) return false;
  library.changed(true);
  await library.loadJobs();
  return true;
}

/** "하위 폴더 2개와 사진 3장을 열지 못했어요", or `null` when all could be read. */
export function unreadableText(folders: Folder[]): string | null {
  const sum = (key: "unreadableFolders" | "unreadableFiles") =>
    folders.reduce((total, folder) => total + folder[key], 0);
  const [inside, photos] = [sum("unreadableFolders"), sum("unreadableFiles")];
  const parts = [
    inside > 0 ? `하위 폴더 ${count(inside)}개` : "",
    photos > 0 ? `사진 ${photoCount(photos)}` : "",
  ].filter(Boolean);
  return parts.length > 0 ? `${josa(parts.join("와 "), "을/를")} 열지 못했어요` : null;
}
export const UNREADABLE_HELP =
  "Windows에서 볼 권한이 없으면 그래요. 탐색기에서 열리는지 확인한 뒤 다시 확인을 눌러 주세요";
