/**
 * Situations to look at, chosen by the address: `?scene=undated&job=paused&theme=dark`.
 * The list in the corner of the page changes them; `&panel=0` hides it for pictures.
 */
import type { ErrorCode, IdleState, JobKind, JobStatus } from "../bindings";

export type LibraryScene = {
  label: string;
  photos: number;
  /** Shares from 0 to 1. */
  dated: number;
  posted: number;
  analyzed: number;
  places: boolean;
  newPhotos?: number;
  editQuestions?: number;
  /** The second folder is on a drive that is not there. */
  disconnected?: boolean;
  /** Grouping faces is off, or no photo has a face. */
  faces?: "off" | "none";
  /** `searchPhotos` fails. */
  broken?: boolean;
};

const usual: LibraryScene = {
  label: "날짜가 많은 사진첩",
  photos: 15_012,
  dated: 0.72,
  posted: 0.15,
  analyzed: 0.79,
  places: true,
  newPhotos: 10,
};

export const LIBRARY_SCENES = {
  dated: usual,
  undated: { ...usual, label: "날짜 모름이 많음", dated: 0.074, posted: 0.8, places: false },
  allundated: { ...usual, label: "날짜를 모두 모름", dated: 0, places: false, newPhotos: 0 },
  nofolder: { ...usual, label: "폴더 없음", photos: 0 },
  nophotos: { ...usual, label: "폴더에 사진 없음", photos: 0 },
  notices: { ...usual, label: "연결 끊김, 편집 질문", disconnected: true, editQuestions: 6 },
  fresh: { ...usual, label: "아직 분석 안 함", analyzed: 0 },
  few: { ...usual, label: "사진 40장", photos: 40 },
  facesoff: { ...usual, label: "사람 묶기 꺼짐", faces: "off" },
  nofaces: { ...usual, label: "얼굴 없음", faces: "none" },
  broken: { ...usual, label: "불러오기 오류", broken: true },
} satisfies Record<string, LibraryScene>;

export type JobScene = {
  label: string;
  kind?: JobKind;
  status?: JobStatus;
  problem?: ErrorCode;
  counting?: boolean;
  unmeasured?: boolean;
  idle?: IdleState;
};

export const JOB_SCENES = {
  tags: { label: "태그 분석", kind: "tags", status: "running" },
  import: { label: "사진 읽기", kind: "import", status: "running", counting: true },
  trial: { label: "시험", kind: "trial", status: "running", unmeasured: true },
  preparing: { label: "분석 준비", kind: "tags", status: "preparing" },
  faces: { label: "얼굴 찾기", kind: "faces", status: "running" },
  save: { label: "저장", kind: "save", status: "running" },
  restore: { label: "저장 되돌리기", kind: "restore", status: "running" },
  pausing: { label: "멈추는 중", kind: "tags", status: "pausing" },
  paused: { label: "일시정지", kind: "tags", status: "paused" },
  interrupted: { label: "앱이 꺼졌음", kind: "tags", status: "interrupted" },
  memory: { label: "메모리 부족", kind: "tags", status: "paused", problem: "gpuOutOfMemory" },
  disk: { label: "공간 부족", kind: "tags", status: "paused", problem: "diskFull" },
  imported: { label: "읽기 끝", idle: "imported" },
  trialDone: { label: "시험 끝", idle: "trialDone" },
  allDone: { label: "모두 끝", idle: "allDone" },
} satisfies Record<string, JobScene>;

const address = new URLSearchParams(globalThis.location?.search ?? "");

function chosen<T extends object>(from: T, name: string, fallback: keyof T): keyof T {
  const value = address.get(name);
  return value !== null && value in from ? (value as keyof T) : fallback;
}

export const sceneName = chosen(LIBRARY_SCENES, "scene", "dated");
export const scene: LibraryScene = LIBRARY_SCENES[sceneName];
export const jobName = chosen(JOB_SCENES, "job", "tags");
export const jobScene: JobScene = JOB_SCENES[jobName];
export const themeName = address.get("theme");
/** Milliseconds every answer takes. */
export const delay = Number(address.get("delay") ?? 30);

function choice(name: string, options: Record<string, { label: string }>, value: string) {
  const select = document.createElement("select");
  select.ariaLabel = name;
  for (const [key, { label }] of Object.entries(options)) {
    select.add(new Option(label, key, false, key === value));
  }
  select.onchange = () => {
    address.set(name, select.value);
    location.search = address.toString();
  };
  return select;
}

/** Plain controls outside the app, for whoever builds a screen. */
export function showScenePanel() {
  if (address.get("panel") === "0") return;
  const panel = document.createElement("div");
  panel.style.cssText =
    "position:fixed;right:300px;bottom:8px;z-index:100;display:flex;gap:4px;font-size:12px";
  panel.append(
    choice("scene", LIBRARY_SCENES, sceneName),
    choice("job", JOB_SCENES, jobName),
    choice(
      "theme",
      { system: { label: "Windows" }, light: { label: "밝게" }, dark: { label: "어둡게" } },
      themeName ?? "system",
    ),
  );
  document.body.append(panel);
}
