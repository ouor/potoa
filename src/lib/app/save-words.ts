import type { BlockedFile, ErrorCode, SaveRun } from "$lib/api";
import { count } from "$lib/text";
import { ERROR_WORDS } from "./errors";

const REASONS: Partial<Record<ErrorCode, string>> = {
  internal: "알 수 없는 이유로 쓰지 못했어요",
  // Also when taking back, so it does not say "쓰기".
  formatUnsupported: "사진 안의 다른 정보를 잃을 수 있어 바꾸지 않았어요",
  fileCorrupt: "파일 일부가 깨져 있어 바꾸지 않았어요",
  folderDisconnected: "드라이브가 연결되지 않았어요",
};
export const reasonText = (code: ErrorCode) => REASONS[code] ?? ERROR_WORDS[code].title;

/** What the user can do, then try again. */
const HINTS: Partial<Record<ErrorCode, string>> = {
  fileReadOnly: "읽기 전용은 탐색기에서 파일을 오른쪽 클릭하고 속성에서 풀 수 있어요",
  fileInUse: "사진을 열어 둔 다른 프로그램을 닫아 주세요",
  fileMissing: "옮기거나 이름을 바꾼 파일은 설정의 사진 폴더에서 다시 확인해 주세요",
  fileCloudOnly: "OneDrive에만 있는 파일은 탐색기에서 ‘항상 이 장치에 유지’를 골라 주세요",
  folderDisconnected: "사진이 있는 드라이브를 연결해 주세요",
  folderMissing: "폴더를 옮겼거나 이름을 바꿨다면 제자리로 되돌려 주세요",
  fileTimeout: "드라이브나 네트워크 연결이 느리거나 끊기지 않았는지 확인해 주세요",
  originalLeft:
    "‘.potoa-’로 시작하는 파일은 원본이니 지우지 마세요. ‘바다 원본.jpg’처럼 이름을 바꾸면 다시 사진으로 읽어요",
  diskFull: "사진이 있는 드라이브의 공간을 비워 주세요",
};
const byCode = (files: BlockedFile[]) => {
  const counts = new Map<ErrorCode, number>();
  for (const { code } of files) counts.set(code, (counts.get(code) ?? 0) + 1);
  return [...counts].sort((a, b) => b[1] - a[1]);
};
export const hintsFor = (files: BlockedFile[]): string[] =>
  byCode(files).flatMap(([code]) => HINTS[code] ?? []);

const SHORT: Partial<Record<ErrorCode, string>> = {
  fileReadOnly: "읽기 전용",
  fileInUse: "다른 프로그램이 사용 중",
  fileMissing: "찾을 수 없음",
  fileCloudOnly: "OneDrive에만 있음",
  fileCorrupt: "깨진 파일",
  fileTimeout: "여는 데 너무 오래 걸림",
  folderDisconnected: "드라이브 연결 안 됨",
  folderMissing: "폴더를 찾을 수 없음",
  formatUnsupported: "다른 정보를 잃을 수 있음",
  recordUnreadable: "쓴 기록을 읽을 수 없음",
};

/** "읽기 전용 19개, 다른 프로그램이 사용 중 4개" */
export const reasonCounts = (files: BlockedFile[]): string =>
  byCode(files)
    .map(([code, some]) => `${SHORT[code] ?? "그 밖의 이유"}\u00a0${count(some)}개`)
    .join(", ");

export const failedFiles = (run: SaveRun): BlockedFile[] => [...run.failed, ...run.skipped];
/** Stopped before their turn: they are as they were. */
export const notReached = (run: SaveRun) =>
  Math.max(0, run.planned - run.saved - run.failed.length - run.skipped.length);

const LEFT: Partial<Record<ErrorCode, string>> = {
  fileChanged: "태그를 쓴 뒤에 바뀌어서",
  formatUnsupported: "사진 안의 다른 정보를 잃을 수 있어서",
  fileCorrupt: "사진 안의 다른 정보를 잃을 수 있어서",
  recordUnreadable: "쓴 기록을 읽을 수 없어서",
};
/** "3개는 태그를 쓴 뒤에 바뀌어서 그대로 뒀어요", one line for each reason. */
export function leftAsIs(files: BlockedFile[]): string[] {
  const reasons = new Map<string, number>();
  for (const { code } of files) {
    const reason = LEFT[code] ?? "되돌릴 수 없어서";
    reasons.set(reason, (reasons.get(reason) ?? 0) + 1);
  }
  return [...reasons]
    .sort((a, b) => b[1] - a[1])
    .map(([reason, some]) => `${count(some)}개는 ${reason} 그대로 뒀어요`);
}

const WAITING: Partial<Record<ErrorCode, string>> = {
  fileMissing:
    "파일을 찾을 수 없어요. 지웠다면 그대로 두면 돼요. 옮겼다면 설정의 사진 폴더에서 다시 확인한 뒤 되돌려 주세요",
  folderMissing: "사진이 있던 폴더를 찾을 수 없어요. 폴더를 제자리에 두면 이어서 되돌릴 수 있어요",
  folderDisconnected: "드라이브가 연결되지 않았어요. 연결하면 이어서 되돌릴 수 있어요",
};
/** Why files could not be taken back yet, one line for each reason. */
export function waitingFor(files: BlockedFile[]): string[] {
  const reasons = new Map<string, number>();
  for (const [code, some] of byCode(files)) {
    const reason = WAITING[code] ?? "지금 바꿀 수 없었어요. 이유를 확인하고 다시 되돌려 주세요";
    reasons.set(reason, (reasons.get(reason) ?? 0) + some);
  }
  return [...reasons].map(([reason, some]) => `${count(some)}개는 ${reason}`);
}

type Words = { title: string; text: string };

export function saveResult(run: SaveRun): Words {
  const [failed, left] = [failedFiles(run).length, notReached(run)];
  const parts = [];
  if (failed > 0) parts.push(`${count(failed)}개에는 쓰지 못했어요.`);
  if (left > 0) parts.push(`${count(left)}개는 쓰기 전에 멈췄어요.`);
  return {
    title:
      run.saved > 0
        ? `파일 ${count(run.saved)}개에 태그를 썼어요`
        : failed > 0
          ? "파일에 태그를 쓰지 못했어요"
          : "파일에 쓰기 전에 멈췄어요",
    text:
      parts.length > 0
        ? `${parts.join(" ")} 이 파일들은 바뀌지 않았어요`
        : "이제 다른 프로그램에서도 태그로 찾을 수 있어요",
  };
}

export function restoreResult(run: SaveRun): Words {
  if (run.status !== "restored") {
    return {
      title: "되돌리다가 멈췄어요",
      text: "쓴 기록에서 이어서 되돌릴 수 있어요. 앱 안의 태그는 그대로예요",
    };
  }
  return {
    title: `파일 ${count(run.restored)}개를 쓰기 전으로 되돌렸어요`,
    text: "앱 안의 태그와 이름은 그대로예요",
  };
}
