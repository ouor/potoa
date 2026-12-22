/**
 * Made-up answers for building screens without Rust: `pnpm dev:mock` in a browser.
 * Never part of a build. Commands missing here answer `notImplemented`, like the real
 * ones; add those your screen needs. Types come from the bindings, so a changed contract
 * breaks `pnpm check` and not the app.
 */
import type { AppError, commands as real, Settings } from "./bindings";

type Commands = typeof real;

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

let settings: Settings = {
  theme: "system",
  facesEnabled: true,
  setupStep: null,
  dismissed: [],
};

const answers: Partial<Commands> = {
  getAppVersion: () => Promise.resolve("0.0.0-mock"),
  getSettings: () => ok(settings),
  updateSettings: (next) => {
    settings = next;
    return ok(null);
  },
  getLibrarySummary: () =>
    ok({
      photos: 15_012,
      dates: [
        { source: "capture", photos: 214 },
        { source: "post", photos: 894 },
      ],
      undated: 13_904,
      withPlace: 0,
      newPhotos: 0,
      editQuestions: 0,
    }),
  getJobs: () =>
    ok({
      jobs: [
        {
          id: 1,
          kind: "tags",
          status: "running",
          done: 4_318,
          total: 14_812,
          secondsLeft: 10_200,
          problem: null,
          position: { type: "undated" },
        },
      ],
      idle: "trialDone",
      photos: 15_012,
    }),
};

export const mockCommands = new Proxy(answers, {
  get: (known, name: string) =>
    known[name as keyof Commands] ??
    (() => {
      const error: AppError = { code: "notImplemented", detail: `mock ${name}`, field: null };
      return Promise.resolve({ status: "error" as const, error });
    }),
}) as Commands;
