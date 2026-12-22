/** Settings, versions, licences and backups. */
import type { Settings } from "../bindings";
import { fail, ok, type Answers } from "./core";
import { scene, SETUP_SCENES, setupName, themeName } from "./scenes";

let settings: Settings = {
  theme: themeName === "light" || themeName === "dark" ? themeName : "system",
  facesEnabled: scene.faces === "off" ? false : scene.analyzed === 0 ? null : true,
  setupStep: SETUP_SCENES[setupName].step,
  dismissed: [],
};

export const mayLookForFaces = () => settings.facesEnabled === true;
/** After all faces were deleted. */
export function askAboutFacesAgain() {
  if (settings.facesEnabled) settings = { ...settings, facesEnabled: null };
}

/** One this morning, and two from the days before. */
let backups = [4, 28, 52].map((hours) => ({ madeAt: Date.now() - hours * 3_600_000 }));
export const onlyNewBackup = () => (backups = [{ madeAt: Date.now() }]);

export const settingsAnswers: Answers = {
  getAppVersion: () => Promise.resolve("0.0.0-mock"),
  getSettings: () => (scene.unread === "settings" ? fail("internal") : ok(settings)),
  updateSettings: (next) => {
    settings = { ...next, facesEnabled: settings.facesEnabled };
    return ok(null);
  },
  setFacesEnabled: (facesEnabled) => {
    settings = { ...settings, facesEnabled };
    return ok(null);
  },
  listBackups: () => ok(scene.noBackups ? [] : backups),
  openLogFolder: () => ok(null),
  startNewLibrary: () => {
    location.search = "?scene=first&setup=folder&job=allDone";
    return ok(null);
  },
  // The app would start again.
  restoreBackup: () => {
    location.search = location.search.replace("scene=damaged", "");
    return ok(null);
  },
  quit: () => {
    document.body.textContent = "종료됨 (가짜 자료)";
    return ok(null);
  },
};
