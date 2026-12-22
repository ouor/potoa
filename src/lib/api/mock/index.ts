/**
 * Made-up answers for building screens without Rust: `pnpm dev:mock` in a browser.
 * Never part of a build. Commands missing here answer `notImplemented`, like the real
 * ones; add those your screen needs to the file of its group. Types come from the
 * bindings, so a changed contract breaks `pnpm check` and not the app.
 */
import { copyAnswers } from "./copy";
import { fail, type Commands } from "./core";
import { jobAnswers } from "./jobs";
import { peopleAnswers } from "./people";
import { photoAnswers } from "./photos";
import { reviewAnswers } from "./review";
import { saveAnswers } from "./save";
import { scene, showScenePanel } from "./scenes";
import { settingsAnswers } from "./settings";
import { setupAnswers } from "./setup";
import { tagAnswers } from "./tags";

export { mockPictureUrl, onMockEvent } from "./core";

const answers: Partial<Commands> = {
  ...photoAnswers,
  ...reviewAnswers,
  ...peopleAnswers,
  ...setupAnswers,
  ...tagAnswers,
  ...saveAnswers,
  ...copyAnswers,
  ...settingsAnswers,
  ...jobAnswers,
};

export const mockCommands = new Proxy(answers, {
  get: (known, name: string) => {
    if (scene.tooNew && !["getAppVersion", "openLogFolder", "quit"].includes(name))
      return () => fail("databaseTooNew");
    if (
      scene.damaged &&
      ![
        "getAppVersion",
        "listBackups",
        "restoreBackup",
        "startNewLibrary",
        "openLogFolder",
        "quit",
      ].includes(name)
    )
      return () => fail("databaseDamaged");
    return known[name as keyof Commands] ?? (() => fail("notImplemented"));
  },
}) as Commands;

if (import.meta.env.MODE === "mock" && !import.meta.env.VITEST) showScenePanel();
