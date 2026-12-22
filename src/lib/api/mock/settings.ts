/** Settings, versions, licences and backups. */
import type { Settings } from "../bindings";
import { ok, type Answers } from "./core";
import { themeName } from "./scenes";

let settings: Settings = {
  theme: themeName === "light" || themeName === "dark" ? themeName : "system",
  facesEnabled: true,
  setupStep: null,
  dismissed: [],
};

export const settingsAnswers: Answers = {
  getAppVersion: () => Promise.resolve("0.0.0-mock"),
  getSettings: () => ok(settings),
  updateSettings: (next) => {
    settings = next;
    return ok(null);
  },
};
