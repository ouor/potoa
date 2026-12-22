/** The first run: folders and models. The settings screen uses them too. */
import type { Folder } from "../bindings";
import { fail, ok, photos, type Answers } from "./core";
import { scene, sceneName } from "./scenes";

let folders: Folder[] = [
  {
    id: 1,
    path: "D:\\가족사진",
    connected: true,
    photos: Math.round(photos.length * 0.9),
    missing: 0,
    cloudOnly: 0,
    skipped: [
      { extension: "mp4", files: 12 },
      { extension: "pdf", files: 3 },
    ],
  },
  {
    id: 2,
    path: "E:\\예전 사진",
    connected: !scene.disconnected,
    photos: Math.round(photos.length * 0.1),
    missing: 0,
    cloudOnly: 0,
    skipped: [],
  },
];
if (sceneName === "nofolder") folders = [];
if (sceneName === "nophotos") folders = folders.slice(0, 1);

export const setupAnswers: Answers = {
  listFolders: () => ok(folders),
  chooseFolder: () => fail("notImplemented"),
  rescan: () => ok(null),
};
