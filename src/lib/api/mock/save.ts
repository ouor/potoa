/** Saving tags to files. */
import type {
  BlockedFile,
  ErrorCode,
  KeywordCount,
  SaveOptions,
  SaveRun,
  SaveTarget,
} from "../bindings";
import {
  emit,
  endJob,
  fail,
  find,
  job,
  ok,
  photos,
  startJob,
  whenJobEnds,
  type Answers,
} from "./core";
import { PEOPLE, search, TAGS, type Photo } from "./library";
import { toReview } from "./review";
import { saveScene, scene } from "./scenes";

type Shown = { id: number; target: SaveTarget; options: SaveOptions; photos: Photo[] };
const plain: SaveOptions = { humanOnly: false, googleDescription: false, includePeople: false };

const filesOf = (photo: Photo) => (photo.copy ? 2 : 1);
const pathOf = (photo: Photo) => `D:\\${photo.folder}\\${photo.file}`;
const fileCount = (some: Photo[]) => some.reduce((sum, photo) => sum + filesOf(photo), 0);

const keywords = new Map(
  TAGS.filter(({ builtin }) => builtin !== "kind").flatMap((tag) =>
    tag.values.map(({ id, keyword }) => {
      return [id, tag.builtin === "people" && keyword ? `사람 ${keyword}` : keyword] as const;
    }),
  ),
);
function wantedWords(photo: Photo, { humanOnly, includePeople }: SaveOptions): Set<string> {
  const states = humanOnly ? ["human"] : ["human", "auto"];
  const words = new Set<string>();
  for (const { state, value } of photo.answers.values()) {
    const word = value !== null && states.includes(state) ? keywords.get(value) : null;
    if (word) words.add(word);
  }
  for (const [person, state] of includePeople ? photo.people : []) {
    if (state === "yes" || state === "faceless" || (state === "auto" && !humanOnly))
      words.add(PEOPLE.get(person) ?? "");
  }
  return words;
}

const tagOf = (word: string) =>
  TAGS.find((tag) => tag.values.some(({ keyword }) => keyword === word))?.id;

/** What the app wrote into the files of a photo. */
const written = new Map<Photo, Set<string>>();
/** Not at once: other files still make up answers. */
let fillsAll = saveScene === "nothing";
if (saveScene === "usual" || saveScene === "unsafe") {
  // Some were saved before and changed since.
  photos.filter((photo) => photo.id % 700 === 5).forEach((p) => written.set(p, new Set(["산"])));
}

/** Read-only files and files in use, by photo. */
function problemOf(photo: Photo): ErrorCode | null {
  if (photo.id % 790 === 3) return "fileReadOnly";
  return photo.id % 3700 === 6 ? "fileInUse" : null;
}

function targets(target: SaveTarget): Photo[] {
  if (target.type === "allChanges") return photos;
  return find(target.type === "photos" ? target.photos : search(photos, target.query).photos);
}

let shown: Shown | null = null;
let nextId = 1;

function countWords(lists: string[][]): KeywordCount[] {
  const counts = new Map<string, number>();
  for (const word of lists.flat()) counts.set(word, (counts.get(word) ?? 0) + 1);
  return [...counts]
    .map(([keyword, files]) => ({ keyword, files }))
    .sort((a, b) => b.files - a.files);
}

function preview(target: SaveTarget, options: SaveOptions) {
  if (fillsAll) photos.forEach((photo) => written.set(photo, wantedWords(photo, plain)));
  fillsAll = false;
  const some = targets(target);
  const lists = { added: [] as string[][], removed: [] as string[][] };
  const [ready, blocked]: [Photo[], BlockedFile[]] = [[], []];
  for (const photo of some) {
    const [wanted, before] = [wantedWords(photo, options), written.get(photo) ?? new Set()];
    const added = [...wanted].filter((word) => !before.has(word));
    const removed = ([...before] as string[]).filter((word) => !wanted.has(word));
    if (added.length + removed.length === 0) continue;
    const code = problemOf(photo);
    if (code) {
      blocked.push({ file: photo.id, path: pathOf(photo), code });
      continue;
    }
    ready.push(photo);
    for (let i = 0; i < filesOf(photo); i++) {
      lists.added.push(added);
      lists.removed.push(removed);
    }
  }
  shown = { id: nextId++, target, options, photos: ready };
  const having = (state: string) =>
    some.filter((photo) => [...photo.answers.values()].some((a) => a.state === state)).length;
  return ok({
    id: shown.id,
    photos: ready.length,
    files: fileCount(ready),
    // The library here has no RAW, so chosen photos show the screen without one.
    sidecars: target.type === "allChanges" ? 12 : 0,
    added: countWords(lists.added),
    removed: countWords(lists.removed).map((word) => ({
      ...word,
      replacedBy: countWords(
        lists.added
          .filter((_, i) => lists.removed[i]?.includes(word.keyword))
          .map((words) => words.filter((other) => tagOf(other) === tagOf(word.keyword))),
      ),
    })),
    blocked,
    toReview: toReview(some).tags,
    unsure: toReview(some).photos,
    notAnalyzed: having("notAnalyzed"),
    humanDates: some.filter((photo) => photo.human).length,
  });
}

// Runs, newest first

const HOUR = 3_600_000;
function newRun(startedAt: number, target: SaveTarget, planned: number, change: Partial<SaveRun>) {
  const run: SaveRun = {
    id: nextId++,
    startedAt,
    target,
    options: plain,
    status: "done",
    planned,
    saved: planned,
    skipped: [],
    failed: [],
    retryable: 0,
    longDescriptions: 0,
    restored: 0,
    restoredAt: null,
    restoreSkipped: [],
    restoreWaiting: 0,
    restoreBlocked: [],
    canRestore: false,
    ...change,
  };
  return run;
}
const files = (paths: string[], code: ErrorCode): BlockedFile[] =>
  paths.map((path, i) => ({ file: i + 1, path, code }));

let runs: SaveRun[] = [];
/** To take the words back out. */
const before = new Map<number, Map<Photo, Set<string> | undefined>>();

if (saveScene !== "first" && !scene.noFolders) {
  const [now, someone] = [Date.now(), [...PEOPLE.keys()][0] ?? 1];
  const query = {
    people: [someone],
    values: [],
    dates: [{ type: "range" as const, from: "2023", to: "2023" }],
    dateSources: [],
    places: [],
    accounts: [],
    unsure: "hide" as const,
  };
  runs = [
    newRun(now - 43 * HOUR, { type: "search", query }, 132, {}),
    newRun(now - 100 * HOUR, { type: "photos", photos: [1, 2, 3] }, 40, {
      options: { ...plain, includePeople: true },
      status: "restored",
      restored: 33,
      restoredAt: now - 99 * HOUR,
      restoreSkipped: files(["D:\\가족사진\\2019\\IMG_2201.JPG"], "fileChanged").concat(
        files(["D:\\가족사진\\2019\\DSC01188.xmp"], "formatUnsupported"),
      ),
      restoreWaiting: 4,
      restoreBlocked: [
        ...files(
          ["D:\\가족사진\\2019\\IMG_2207.JPG", "D:\\가족사진\\2019\\IMG_2208.JPG"],
          "fileMissing",
        ),
        ...files(["D:\\가족사진\\2019\\여행\\IMG_2301.JPG"], "folderMissing"),
        ...files(["E:\\백업\\2019\\IMG_2402.JPG"], "folderDisconnected"),
      ],
    }),
    newRun(now - 130 * HOUR, { type: "allChanges" }, 2_204, {
      saved: 2_198,
      failed: files(["D:\\가족사진\\2014\\DSC_0192.JPG"], "fileReadOnly"),
    }),
  ];
}
if (job?.kind === "save" || job?.kind === "restore") {
  const [run, restores] = [
    newRun(Date.now() - HOUR / 2, { type: "allChanges" }, 11_377, { saved: 4_210 }),
    job.kind === "restore",
  ];
  const stopped = job.status === "interrupted";
  run.status = stopped ? "interrupted" : restores ? "restoring" : "running";
  if (restores) Object.assign(run, { saved: 11_354, restored: 2_044, restoreWaiting: 9_310 });
  runs = [run, ...runs];
  follow(run, restores, 0);
}

/** What is still open ends with these. */
function follow(run: SaveRun, restores: boolean, already: number) {
  const end = (done: number) => {
    if (restores) {
      run.status = "restored";
      run.restoredAt = Date.now();
      run.restoreSkipped = files(["D:\\가족사진\\2025\\생일\\IMG_8812.HEIC"], "fileChanged");
      run.restored = Math.max(0, run.saved - run.restoreSkipped.length);
      Object.assign(run, { restoreWaiting: 0, restoreBlocked: [] });
      before.get(run.id)?.forEach((words, photo) => {
        if (words) written.set(photo, words);
        else written.delete(photo);
      });
    } else {
      run.status = "done";
      run.saved = already + done - run.failed.length - run.skipped.length;
    }
    emit({ type: "libraryChanged" });
  };
  whenJobEnds({
    done: () => {
      const isRetry = already > 0;
      if (!restores && saveScene === "unsafe") {
        run.skipped = files(
          Array.from(
            { length: Math.min(9, run.planned - 1) },
            (_, i) => `D:\\가족사진\\2016\\여행\\IMG_00${31 + i}.JPG`,
          ),
          "formatUnsupported",
        );
      } else if (!restores && !isRetry && run.planned > 100) {
        run.failed = files(
          Array.from({ length: 17 }, (_, i) => `D:\\가족사진\\2014\\DSC_0${192 + i}.JPG`),
          "fileReadOnly",
        ).concat(files(["D:\\가족사진\\2025\\생일\\IMG_8812.HEIC"], "fileInUse"));
      }
      if (!restores && run.options.googleDescription) run.longDescriptions = 3;
      end(run.planned - already);
    },
    cancelled: (done) => {
      if (restores) Object.assign(run, { status: "done", restored: done, restoreWaiting: 0 });
      else end(done);
    },
  });
}

function begin(run: SaveRun, kind: "save" | "restore", total: number, already = 0) {
  run.status = kind === "save" ? "running" : "restoring";
  const started = startJob(kind, total);
  follow(run, kind === "restore", already);
  return started;
}

const retryable = (run: SaveRun) => {
  const lasting = [...run.failed, ...run.skipped].filter(
    ({ code }) => code === "formatUnsupported" || code === "fileCorrupt",
  );
  return Math.max(0, run.planned - run.saved - lasting.length);
};
const isOpen = (run: SaveRun) => !["done", "restored"].includes(run.status);
function listed(): SaveRun[] {
  const newest = runs.find((run) => isOpen(run) || (run.status === "done" && run.saved > 0));
  return runs.map((run, i) => ({
    ...run,
    canRestore: run === newest && !isOpen(run),
    retryable: i === 0 && run.status === "done" ? retryable(run) : 0,
  }));
}

export const saveAnswers: Answers = {
  previewSave: (target, options) => preview(target, options),
  startSave: (id) => {
    if (shown?.id !== id) return fail("stale");
    const { target, options, photos: ready } = shown;
    const run = newRun(Date.now(), target, fileCount(ready), { options, saved: 0 });
    before.set(run.id, new Map(ready.map((photo) => [photo, written.get(photo)])));
    for (const photo of ready) written.set(photo, wantedWords(photo, options));
    runs = [run, ...runs];
    shown = null;
    return begin(run, "save", run.planned);
  },
  retrySave: (id) => {
    const run = runs[0];
    if (run?.id !== id || run.status !== "done") return fail("stale");
    run.failed = [];
    return begin(run, "save", run.planned - run.saved, run.saved);
  },
  listSaveRuns: () => ok(listed()),
  restoreSave: (id) => {
    const run = runs.find((candidate) => candidate.id === id);
    if (!run) return fail("notFound");
    return begin(run, "restore", run.restoreWaiting || run.saved);
  },
  resolveInterruptedSave: (id, choice) => {
    const run = runs.find((candidate) => candidate.id === id);
    if (run?.status !== "interrupted") return fail("stale");
    const restores = run.restoreWaiting > 0;
    if (choice === "continue") {
      const left = restores ? run.restoreWaiting : run.planned - run.saved;
      endJob(false);
      begin(run, restores ? "restore" : "save", left, restores ? 0 : run.saved);
      return ok(null);
    }
    endJob(false);
    run.status = "done";
    if (choice === "restore") begin(run, "restore", run.saved);
    return ok(null);
  },
};
