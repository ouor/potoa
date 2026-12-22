/**
 * Situations to look at, chosen by the address: `?scene=undated&job=paused&theme=dark`.
 * The list in the corner of the page changes them; `&panel=0` hides it for pictures.
 */
import type { ErrorCode, IdleState, JobKind, JobStatus, SetupStep } from "../bindings";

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
  /** Folders, tags and the summary cannot be read, or the settings. */
  unread?: "library" | "settings";
  /** The database cannot be read. */
  damaged?: boolean;
  noBackups?: boolean;
  /** A newer version of the app made the database. */
  tooNew?: boolean;
  /** Folders and photos that Windows keeps closed, and originals a lost save left. */
  blocked?: boolean;
  /** Not chosen yet. */
  noFolders?: boolean;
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
  nofolder: { ...usual, label: "폴더 없음", photos: 0, noFolders: true },
  nophotos: { ...usual, label: "폴더에 사진 없음", photos: 0 },
  notices: { ...usual, label: "연결 끊김, 편집 질문", disconnected: true, editQuestions: 6 },
  fresh: { ...usual, label: "아직 분석 안 함", analyzed: 0 },
  first: { ...usual, label: "처음 켬", analyzed: 0, noFolders: true },
  few: { ...usual, label: "사진 40장", photos: 40 },
  facesoff: { ...usual, label: "얼굴 찾기 꺼짐", faces: "off" },
  nofaces: { ...usual, label: "얼굴 없음", faces: "none" },
  broken: { ...usual, label: "불러오기 오류", broken: true },
  unread: { ...usual, label: "폴더와 태그 오류", unread: "library" },
  toonew: { ...usual, label: "더 새 버전의 사진첩", tooNew: true },
  blocked: { ...usual, label: "열지 못한 폴더, 남은 원본", blocked: true },
  nosettings: { ...usual, label: "설정 오류", unread: "settings" },
  damaged: { ...usual, label: "앱 정보 손상", damaged: true },
  lost: { ...usual, label: "앱 정보 손상, 백업 없음", damaged: true, noBackups: true },
} satisfies Record<string, LibraryScene>;

export type JobScene = {
  label: string;
  kind?: JobKind;
  status?: JobStatus;
  problem?: ErrorCode;
  counting?: boolean;
  grouping?: boolean;
  /** Some faces are grouped already. */
  groups?: boolean;
  idle?: IdleState;
  /** Photos passed over, by the job that runs or by those that ended. */
  skipped?: number;
};

export const JOB_SCENES = {
  tags: { label: "태그 분석", kind: "tags", status: "running" },
  import: { label: "사진 읽기", kind: "import", status: "running", counting: true },
  trial: { label: "시험", kind: "trial", status: "running" },
  trialmemory: {
    label: "시험 중 메모리",
    kind: "trial",
    status: "paused",
    problem: "gpuOutOfMemory",
  },
  trialgpu: {
    label: "그래픽카드 없음",
    kind: "trial",
    status: "paused",
    problem: "gpuUnavailable",
  },
  preparing: { label: "분석 준비", kind: "tags", status: "preparing" },
  faces: { label: "얼굴 찾기", kind: "faces", status: "running" },
  naming: { label: "얼굴 찾는 중, 모인 얼굴 있음", kind: "faces", status: "running", groups: true },
  grouping: { label: "얼굴 묶기", kind: "faces", status: "running", grouping: true },
  save: { label: "저장", kind: "save", status: "running" },
  restore: { label: "저장 되돌리기", kind: "restore", status: "running" },
  copy: { label: "폴더로 복사", kind: "copy", status: "running" },
  copyDisk: { label: "복사 중 공간 부족", kind: "copy", status: "paused", problem: "diskFull" },
  copyGone: {
    label: "복사할 폴더 끊김",
    kind: "copy",
    status: "paused",
    problem: "folderDisconnected",
  },
  copyInterrupted: { label: "복사 중 꺼졌음", kind: "copy", status: "interrupted" },
  savePaused: { label: "저장 멈춤", kind: "save", status: "paused" },
  saveDisk: { label: "저장 중 공간 부족", kind: "save", status: "paused", problem: "diskFull" },
  saveInterrupted: { label: "저장 중 꺼졌음", kind: "save", status: "interrupted" },
  restoreInterrupted: { label: "되돌리다 꺼졌음", kind: "restore", status: "interrupted" },
  pausing: { label: "멈추는 중", kind: "tags", status: "pausing" },
  paused: { label: "일시정지", kind: "tags", status: "paused" },
  interrupted: { label: "앱이 꺼졌음", kind: "tags", status: "interrupted" },
  memory: { label: "메모리 부족", kind: "tags", status: "paused", problem: "gpuOutOfMemory" },
  disk: { label: "공간 부족", kind: "tags", status: "paused", problem: "diskFull" },
  imported: { label: "읽기 끝", idle: "imported" },
  trialDone: { label: "시험 끝", idle: "trialDone" },
  photosLeft: { label: "새 사진 남음", idle: "photosLeft" },
  allDone: { label: "모두 끝", idle: "allDone" },
  skipping: { label: "건너뛰는 중", kind: "tags", status: "running", skipped: 12 },
  skipped: { label: "건너뛴 사진", idle: "trialDone", skipped: 30 },
  tooLong: { label: "기준이 너무 긺", kind: "tags", status: "paused", problem: "questionTooLong" },
} satisfies Record<string, JobScene>;

/** How far the first run has come: `?setup=folder&scene=fresh&job=imported`. */
export const SETUP_SCENES = {
  done: { label: "첫 실행 끝남", step: null },
  folder: { label: "1 폴더", step: "folder" },
  models: { label: "2 분석 프로그램", step: "models" },
  tags: { label: "3 태그", step: "tags" },
  trial: { label: "4 시험", step: "trial" },
  apply: { label: "5 적용", step: "apply" },
} satisfies Record<string, { label: string; step: SetupStep | null }>;

export const MODEL_SCENES = {
  ready: { label: "프로그램 있음" },
  missing: { label: "프로그램 없음" },
  downloading: { label: "받는 중" },
  cancelled: { label: "받다 취소함" },
  offline: { label: "인터넷 끊김" },
  full: { label: "공간 부족" },
  broken: { label: "파일 손상" },
};

/** What was saved to the files before. */
export const SAVE_SCENES = {
  usual: { label: "저장 기록 있음" },
  first: { label: "저장한 적 없음" },
  nothing: { label: "저장할 것 없음" },
  unsafe: { label: "다시 해도 안 되는 파일" },
};

/** The place a copy would go to first. Another one is always fine. */
export const COPY_SCENES = {
  usual: { label: "복사할 수 있음" },
  readonly: { label: "쓸 수 없는 폴더" },
  library: { label: "등록한 폴더 안" },
  full: { label: "복사할 공간 부족" },
  synced: { label: "OneDrive 안" },
};

const address = new URLSearchParams(globalThis.location?.search ?? "");

function chosen<T extends object>(from: T, name: string, fallback: keyof T): keyof T {
  const value = address.get(name);
  return value !== null && value in from ? (value as keyof T) : fallback;
}

export const sceneName = chosen(LIBRARY_SCENES, "scene", "dated");
export const scene: LibraryScene = LIBRARY_SCENES[sceneName];
export const jobName = chosen(JOB_SCENES, "job", "tags");
export const jobScene: JobScene = JOB_SCENES[jobName];
export const setupName = chosen(SETUP_SCENES, "setup", "done");
export const modelScene = chosen(
  MODEL_SCENES,
  "models",
  setupName === "folder" || setupName === "models" ? "missing" : "ready",
);
export const saveScene = chosen(SAVE_SCENES, "save", "usual");
export const copyScene = chosen(COPY_SCENES, "copy", "usual");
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
    choice("setup", SETUP_SCENES, setupName),
    choice("models", MODEL_SCENES, modelScene),
    choice("save", SAVE_SCENES, saveScene),
    choice("copy", COPY_SCENES, copyScene),
    choice(
      "theme",
      { system: { label: "Windows" }, light: { label: "밝게" }, dark: { label: "어둡게" } },
      themeName ?? "system",
    ),
  );
  document.body.append(panel);
}
