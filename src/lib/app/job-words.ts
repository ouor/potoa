import type { ErrorCode, Folder, Job, JobsOverview } from "$lib/api";
import { count, leftText, photoCount } from "$lib/text";

/** What the status bar shows for the most important job (DESIGN chapter 2). */
export type JobWords = {
  title: string;
  /** After the bar: how far, and how long still. */
  progress?: string;
  left?: string;
  bar: boolean;
  look: "running" | "done" | "problem" | "plain";
  action?: "pause" | "resume" | "help";
  actionLabel?: string;
};

const DOING: Record<Job["kind"], string> = {
  import: "사진 읽는 중",
  trial: "시험하는 중",
  tags: "태그 분석 중",
  faces: "얼굴 찾는 중",
  save: "파일에 태그 쓰는 중",
  restore: "쓰기 전으로 되돌리는 중",
  copy: "폴더로 복사하는 중",
};

const PROBLEMS: Partial<Record<ErrorCode, string>> = {
  gpuOutOfMemory: "그래픽 메모리 부족",
  gpuUnavailable: "쓸 수 있는 그래픽카드 없음",
  diskFull: "저장 공간 부족",
  modelMissing: "AI를 아직 받지 않음",
  modelFailed: "AI 오류",
  modelTimeout: "AI가 응답하지 않음",
  questionTooLong: "태그의 기준이 너무 긺",
  folderDisconnected: "폴더 연결 끊김",
  folderReadOnly: "폴더에 쓸 수 없음",
  folderInLibrary: "앱에 등록한 사진 폴더 안임",
};

/** All photos are looked at. What comes now has no numbers. */
export const isGrouping = ({ position }: Job) => position?.type === "grouping";

type Folders = Pick<Folder, "connected">[] | null;

/**
 * Photos with a result, once nothing is left to do. `null` when that is not known: photos on
 * a drive that is gone count neither as left to do nor as failed.
 */
export function analyzedPhotos({ photos, failed }: JobsOverview, folders: Folders): number | null {
  return folders?.every(({ connected }) => connected) ? photos - failed : null;
}

export function jobWords(overview: JobsOverview, folders: Folders): JobWords {
  const job = overview.jobs[0];
  if (!job) {
    const done = { bar: false, look: "done" } as const;
    const analyzed = analyzedPhotos(overview, folders);
    switch (overview.idle) {
      case "noFolder":
        return { title: "아직 불러온 사진이 없어요", bar: false, look: "plain" };
      case "imported":
        return { ...done, title: `사진 ${photoCount(overview.photos)} 읽음` };
      case "trialDone":
        return {
          title: "시험 끝남",
          progress: photoCount(trialSize(overview.photos)),
          bar: false,
          look: "running",
        };
      case "photosLeft":
        return {
          title: "분석할 사진",
          progress: photoCount(overview.left),
          bar: false,
          look: "running",
        };
      case "allDone":
        return { ...done, title: `${analyzed ? photoCount(analyzed) : "사진"} 분석 끝남` };
    }
  }

  const copies = job.kind === "copy";
  const files = job.kind === "save" || job.kind === "restore";
  const unit = files ? "개" : "장";
  const counted = typeof job.total === "number";
  /** Only faces are grouped, or nothing is left to look at. */
  const uncounted = isGrouping(job) || job.total === 0;
  const progress = counted
    ? `${count(job.done)} / ${count(job.total ?? 0)}${unit}`
    : `${count(job.done)}${unit} 찾음`;

  switch (job.status) {
    case "pausing":
      return {
        title: "멈추는 중",
        progress: files ? "하던 파일만 마치고 멈춰요" : "하던 사진만 마치고 멈춰요",
        bar: false,
        look: "running",
      };
    case "paused":
    case "interrupted":
      if (job.problem) {
        return {
          title: `멈춤: ${PROBLEMS[job.problem] ?? "문제가 생김"}`,
          progress: uncounted ? undefined : `${progress}까지 ${copies ? "복사됨" : "끝남"}`,
          bar: false,
          look: "problem",
          action: "help",
          actionLabel: "해결 방법 보기",
        };
      }
      return {
        title: "일시정지됨",
        progress: uncounted ? undefined : progress,
        bar: false,
        look: "running",
        action: "resume",
        actionLabel: "이어서 하기",
      };
    case "queued":
    case "preparing":
    case "yielding":
      return {
        title: files
          ? job.kind === "save"
            ? "태그 쓰기 준비 중"
            : "되돌리기 준비 중"
          : copies
            ? "복사 준비 중"
            : job.kind === "import"
              ? "사진 읽기 준비 중"
              : "분석 준비 중",
        bar: false,
        look: "running",
      };
    case "running": {
      const words: JobWords = {
        title: isGrouping(job) ? "비슷한 얼굴을 모으고 있어요" : DOING[job.kind],
        progress: uncounted ? undefined : progress,
        bar: counted && !isGrouping(job),
        look: "running",
        action: "pause",
        actionLabel: files ? "멈추기" : "일시정지",
      };
      if (typeof job.secondsLeft === "number") words.left = leftText(job.secondsLeft);
      else if (job.kind === "tags") words.left = "남은 시간은 시험 후 계산";
      if (job.kind === "import") delete words.action;
      return words;
    }
  }
}

/** How many photos a trial takes of so many. */
export const trialSize = (photos: number) => Math.min(200, photos || 200);

/** For screen readers: changes with the step and at every tenth, not with every photo. */
export function announcement(overview: JobsOverview, folders: Folders): string {
  const words = jobWords(overview, folders);
  const job = overview.jobs[0];
  if (!job?.total || job.status !== "running" || isGrouping(job)) return words.title;
  const tenth = Math.floor((job.done / job.total) * 10) * 10;
  return `${words.title} ${tenth}%`;
}
