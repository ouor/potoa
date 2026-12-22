/** Copying photos into a folder. Nothing is copied. */
import type { CopyRun, CopyTarget, CopyUploads, ErrorCode, PhotoId } from "../bindings";
import { fail, find, job, ok, photos, startJob, whenJobEnds, type Answers } from "./core";
import { search, type Photo } from "./library";
import { copyScene } from "./scenes";

const DESKTOP = "C:\\Users\\me\\Desktop";
const sizeOf = (photo: Photo) => 2_400_000 + (photo.id % 17) * 300_000;

let place = copyScene === "library" ? "D:\\가족사진\\2019" : DESKTOP;
let nextId = 1;
let shown: { id: number; photos: Photo[]; folder: string; uploads: CopyUploads | null } | null =
  null;
let runs: CopyRun[] = [];

const uploadsAt = (folder: string): CopyUploads | null =>
  copyScene === "synced" && folder === DESKTOP ? { service: "OneDrive" } : null;

function targets({ query, photos: chosen }: CopyTarget) {
  const unsure = new Set<PhotoId>(search(photos, query).unsure);
  const all = find(chosen);
  return { all, unsure: all.filter(({ id }) => unsure.has(id)).length };
}

/** Like Windows and the app: no forbidden signs, and no folder twice. */
function freeName(wanted: string): string {
  const cleaned = wanted
    .replace(/[<>:"/\\|?*]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  const name = cleaned || `포토아 사진 ${new Date().toISOString().slice(0, 10)}`;
  const taken = new Set(runs.map(({ folder }) => folder.toLowerCase()));
  for (let n = 1; ; n++) {
    const next = n === 1 ? name : `${name} (${n})`;
    if (!taken.has(`${place}\\${next}`.toLowerCase())) return next;
  }
}

function follow(run: CopyRun, already: number, codes: ErrorCode[]) {
  const end = (done: number) => {
    run.isOpen = false;
    run.copied = already + done - run.failed.length;
    run.retryable = run.photos - run.copied;
  };
  whenJobEnds({
    done: () => {
      const some = photos.slice(0, Math.min(codes.length, run.photos - 1));
      run.failed = some.map((photo, i) => ({
        photo: photo.id,
        file: photo.id,
        path: `D:\\${photo.folder}\\${photo.file}`,
        code: codes[i] ?? "fileMissing",
      }));
      end(run.photos - already);
    },
    cancelled: end,
  });
}

async function begin(run: CopyRun, codes: ErrorCode[]) {
  const already = run.copied;
  Object.assign(run, { isOpen: true, failed: [], retryable: 0 });
  const started = startJob("copy", run.photos - already);
  run.job = job?.id ?? null;
  follow(run, already, codes);
  return started;
}

export const copyAnswers: Answers = {
  previewCopy: (target, wantedPlace, name) => {
    const { all, unsure } = targets(target);
    if (all.length === 0) return fail("invalidInput", "photos");
    place = wantedPlace ?? place;
    const bytes = all.reduce((sum, photo) => sum + sizeOf(photo), 0);
    const fresh = freeName(name ?? "바다 2019년");
    const uploads = uploadsAt(place);
    shown = { id: nextId++, photos: all, folder: `${place}\\${fresh}`, uploads };
    const free = copyScene === "full" && place === DESKTOP ? 1.2e6 : 212e9;
    const inside = photos.some(({ folder }) => place.startsWith(`D:\\${folder.split("\\")[0]}`));
    return ok({
      id: shown.id,
      photos: all.length,
      unsure,
      bytes,
      place,
      name: fresh,
      freeBytes: free,
      uploads,
      problem: inside ? "folderInLibrary" : bytes > free ? "diskFull" : null,
    });
  },
  startCopy: (id) => {
    if (shown?.id !== id) return fail("stale");
    if (copyScene === "readonly" && place === DESKTOP) return fail("folderReadOnly");
    const run: CopyRun = {
      id,
      job: null,
      isOpen: true,
      startedAt: Date.now(),
      folder: shown.folder,
      uploads: shown.uploads,
      photos: shown.photos.length,
      copied: 0,
      undated: 0,
      failed: [],
      retryable: 0,
    };
    runs = [run, ...runs];
    shown = null;
    return begin(run, ["fileMissing", "fileReadOnly", "fileCloudOnly"]);
  },
  retryCopy: (id) => {
    const run = runs.find((candidate) => candidate.id === id);
    if (!run || run.isOpen || run.retryable === 0) return fail("stale");
    return begin(run, []);
  },
  listCopyRuns: () => ok(runs.map((run) => ({ ...run }))),
  openCopyFolder: () => ok(null),
  chooseCopyPlace: () => ok("E:\\보낼 사진"),
};

if (job?.kind === "copy") {
  const run: CopyRun = {
    id: nextId++,
    job: job.id,
    isOpen: true,
    startedAt: Date.now() - 60_000,
    folder: `${DESKTOP}\\바다 2019년`,
    uploads: uploadsAt(DESKTOP),
    photos: job.total ?? 0,
    copied: job.done,
    undated: 0,
    failed: [],
    retryable: 0,
  };
  runs = [run];
  follow(run, 0, ["fileMissing", "folderDisconnected", "fileCloudOnly"]);
}
