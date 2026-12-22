/** What the answers of all groups share: the photos, events, the running job and undo. */
import type {
  AppError,
  AppEvent,
  Change,
  ChangeKind,
  commands as real,
  ErrorCode,
  IdleState,
  Job,
  JobKind,
  JobsOverview,
  SkippedPhotos,
  PhotoId,
} from "../bindings";
import { countTags, faceCrop, makePhotos, type Photo } from "./library";
import { delay, jobScene, scene } from "./scenes";

export type Commands = typeof real;
export type Answers = Partial<Commands>;

const wait = () => new Promise((done) => setTimeout(done, delay));
export const ok = async <T>(data: T) => {
  await wait();
  return { status: "ok" as const, data };
};
export const fail = async (code: ErrorCode, field: string | null = null) => {
  await wait();
  const error: AppError = { code, detail: "mock", field, shortage: null };
  return { status: "error" as const, error };
};

export const photos = makePhotos(scene);
export const byId = new Map(photos.map((photo) => [photo.id, photo]));
countTags(photos);
export const find = (ids: PhotoId[]) => ids.flatMap((id) => byId.get(id) ?? []);

// Events

const listeners = new Set<(event: AppEvent) => void>();
export const emit = (event: AppEvent) => listeners.forEach((listener) => listener(event));

export function onMockEvent(listener: (event: AppEvent) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

// Jobs

let idle: IdleState = scene.noFolders ? "noFolder" : (jobScene.idle ?? "trialDone");

/** Photos to analyze, once the whole library was. */
const left = () => (idle === "photosLeft" ? (scene.newPhotos ?? 0) : 0);

const totals = {
  import: null,
  trial: 200,
  tags: 14_812,
  faces: 14_812,
  save: 11_377,
  restore: 11_354,
  copy: 5_000,
};
export let job: Job | null = jobScene.kind
  ? {
      id: 1,
      kind: jobScene.kind,
      status: jobScene.status ?? "running",
      done: {
        import: 9_120,
        trial: 86,
        tags: 4_318,
        faces: 9_204,
        save: 4_210,
        restore: 2_044,
        copy: 1_250,
      }[jobScene.kind],
      total: totals[jobScene.kind],
      secondsLeft:
        jobScene.kind === "trial" || jobScene.counting || jobScene.grouping ? null : 10_200,
      problem: jobScene.problem ?? null,
      shortage: jobScene.problem === "diskFull" ? { drive: "C:", missing: 1.2e9 } : null,
      problemTag: jobScene.problem === "questionTooLong" ? 10 : null,
      position: { type: jobScene.grouping ? "grouping" : "undated" },
      skipped: jobScene.skipped ?? 0,
    }
  : null;
if (photos.length === 0 || scene.noFolders) job = null;

/** Where the job ends, also while its total is not shown, and how fast it gets there. */
let goal: number | null = job?.total ?? null;
let step = job?.kind === "import" ? 37 : 1;

type After = {
  idle?: IdleState;
  done?: () => void;
  /** Instead of `done`, with how far it came. */
  cancelled?: (done: number) => void;
};
let after: After | null = null;
/** Gave way to a more urgent job and goes on after it. */
let waiting: { job: Job; goal: number | null; step: number; after: After | null } | null = null;

let skipped: SkippedPhotos[] =
  jobScene.skipped && !job ? [{ kind: "tags", photos: jobScene.skipped }] : [];

/** While one of these is open, nobody counts what is left to analyze. */
const CHANGES_LEFT = new Set<JobKind>(["import", "trial", "tags"]);

export const overview = (): JobsOverview => ({
  jobs: [
    ...(job ? [{ ...job }] : []),
    ...(waiting ? [{ ...waiting.job, status: "yielding" as const }] : []),
  ],
  idle,
  left: left(),
  isAnalyzed: [job, waiting?.job].some((open) => open && CHANGES_LEFT.has(open.kind))
    ? null
    : idle === "allDone",
  photos: photos.length,
  // The problem files that are photos.
  failed: Math.min(4, photos.length),
  skipped,
});

setInterval(() => {
  if (job?.status !== "running") return;
  job.done = Math.min(job.done + step, goal ?? Infinity);
  // A trial is measured from its 20th photo on.
  if (job.kind === "trial") job.secondsLeft = job.done < 20 ? null : (goal ?? 0) - job.done;
  else if (job.secondsLeft) job.secondsLeft -= 1;
  if (job.done === goal) endJob();
  emit({ type: "jobs", overview: overview() });
}, 1000);

export function setJob(change: Partial<Job>) {
  if (job) Object.assign(job, change);
  emit({ type: "jobs", overview: overview() });
  return ok(null);
}

/**
 * Starts a job that counts up by itself, in half a minute at most. `then.done` is called
 * when it is through. A running job waits and goes on afterwards.
 */
export function startJob(kind: JobKind, total: number, then?: After) {
  if (job && !waiting) waiting = { job, goal, step, after };
  goal = total;
  step = Math.max(1, Math.ceil(total / 30));
  job = {
    id: (job?.id ?? 1) + 1,
    kind,
    status: "running",
    done: 0,
    total: kind === "import" ? null : total,
    secondsLeft: null,
    problem: null,
    shortage: null,
    problemTag: null,
    position: { type: "undated" },
    skipped: 0,
  };
  after = then ?? null;
  skipped = skipped.filter((one) => one.kind !== kind);
  emit({ type: "jobs", overview: overview() });
  return ok(job.id);
}

/** For a job that is there from the start. */
export const whenJobEnds = (then: After) => (after = then);

/** Also for a cancelled job, with `finished` false. */
export function endJob(finished = true) {
  const [ended, reached] = [after, job?.done ?? 0];
  job = waiting?.job ?? null;
  goal = waiting?.goal ?? null;
  step = waiting?.step ?? 1;
  after = waiting?.after ?? null;
  waiting = null;
  if (finished) {
    idle = ended?.idle ?? idle;
    ended?.done?.();
  } else ended?.cancelled?.(reached);
  emit({ type: "jobs", overview: overview() });
}

// Changes, one step back

let changes = 0;
export let last: { change: Change; back: () => void } | null = null;

/**
 * `extra`: for groups and lists beside the photos. `back` restores them, `count` and the
 * name in `about` are shown.
 */
export function changed(
  kind: ChangeKind,
  targets: Photo[],
  apply: (photo: Photo) => void,
  extra: { back?: () => void; count?: number; about?: string } = {},
) {
  const before = targets.map((p) => ({
    photo: p,
    human: p.human,
    answers: new Map(p.answers),
    people: new Map(p.people),
  }));
  targets.forEach(apply);
  countTags(photos);
  const change: Change = {
    id: ++changes,
    kind,
    count: extra.count ?? targets.length,
    about: extra.about ?? null,
  };
  last = {
    change,
    back: () => {
      for (const { photo, ...old } of before) Object.assign(photo, old);
      extra.back?.();
      countTags(photos);
    },
  };
  emit({ type: "libraryChanged" });
  return ok(change);
}

export function undoLast() {
  const undone = last;
  undone?.back();
  last = null;
  if (undone) emit({ type: "libraryChanged" });
  return undone?.change ?? null;
}

/** Face ids are the photo id times ten plus the number of the face. */
export function mockPictureUrl(kind: "tile" | "full" | "face", id: number): string {
  const photo = byId.get(kind === "face" ? Math.floor(id / 10) : id);
  if (!photo || photo.id % 997 === 0) return "/mock-picture/missing";
  const crop = kind === "face" ? `?crop=${faceCrop(photo, id % 10)}` : `?photo=${id}`;
  return `/mock-picture/${photo.picture.name}${crop}`;
}
