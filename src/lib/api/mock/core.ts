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
  PhotoId,
} from "../bindings";
import { countTags, faceCrop, makePhotos, type Photo } from "./library";
import { delay, jobScene, scene, sceneName } from "./scenes";

export type Commands = typeof real;
export type Answers = Partial<Commands>;

const wait = () => new Promise((done) => setTimeout(done, delay));
export const ok = async <T>(data: T) => {
  await wait();
  return { status: "ok" as const, data };
};
export const fail = async (code: ErrorCode, field: string | null = null) => {
  await wait();
  const error: AppError = { code, detail: "mock", field };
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

let idle: IdleState = sceneName === "nofolder" ? "noFolder" : (jobScene.idle ?? "trialDone");

const totals = {
  import: null,
  trial: 200,
  tags: 14_812,
  faces: 14_812,
  save: 11_377,
  restore: 11_354,
};
export let job: Job | null = jobScene.kind
  ? {
      id: 1,
      kind: jobScene.kind,
      status: jobScene.status ?? "running",
      done: { import: 9_120, trial: 86, tags: 4_318, faces: 9_204, save: 4_210, restore: 2_044 }[
        jobScene.kind
      ],
      total: totals[jobScene.kind],
      secondsLeft: jobScene.unmeasured || jobScene.counting ? null : 10_200,
      problem: jobScene.problem ?? null,
      position: { type: "undated" },
    }
  : null;
if (photos.length === 0) job = null;

export const overview = (): JobsOverview => ({
  jobs: job ? [{ ...job }] : [],
  idle,
  photos: photos.length,
});

setInterval(() => {
  if (job?.status !== "running") return;
  job.done += job.kind === "import" ? 37 : 1;
  if (job.secondsLeft) job.secondsLeft -= 1;
  if (job.done === job.total) endJob();
  emit({ type: "jobs", overview: overview() });
}, 1000);

export function setJob(change: Partial<Job>) {
  if (job) Object.assign(job, change);
  emit({ type: "jobs", overview: overview() });
  return ok(null);
}

/** Starts a job that counts up by itself. `then` is called when it is through. */
export function startJob(
  kind: JobKind,
  total: number,
  then?: { idle?: IdleState; done?: () => void },
) {
  job = {
    id: (job?.id ?? 1) + 1,
    kind,
    status: "running",
    done: 0,
    total,
    secondsLeft: null,
    problem: null,
    position: { type: "undated" },
  };
  after = then ?? null;
  emit({ type: "jobs", overview: overview() });
  return ok(job.id);
}

let after: { idle?: IdleState; done?: () => void } | null = null;

/** Also for a cancelled job, with `finished` false. */
export function endJob(finished = true) {
  job = null;
  if (finished) {
    idle = after?.idle ?? idle;
    after?.done?.();
  }
  after = null;
  emit({ type: "jobs", overview: overview() });
}

// Changes, one step back

export let last: { change: Change; back: () => void } | null = null;

/** `extra`: for groups and lists beside the photos. `back` restores them, `count` is shown. */
export function changed(
  kind: ChangeKind,
  targets: Photo[],
  apply: (photo: Photo) => void,
  extra: { back?: () => void; count?: number } = {},
) {
  const before = targets.map((p) => ({
    photo: p,
    human: p.human,
    answers: new Map(p.answers),
    people: new Map(p.people),
  }));
  targets.forEach(apply);
  countTags(photos);
  const change: Change = { kind, count: extra.count ?? targets.length };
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
