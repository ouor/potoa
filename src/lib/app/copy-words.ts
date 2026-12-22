import type { BlockedFile, CopyPreview, CopyRun, ErrorCode, Job } from "$lib/api";
import { photoCount, sizeText } from "$lib/text";
import { diskFullWords, ERROR_WORDS } from "./errors";
import { hintsFor, reasonText } from "./save-words";

type Words = { title: string; text: string };

/** Of a photo that was passed over. Copying only reads it, so "읽기 전용" would be wrong. */
const REASONS: Partial<Record<ErrorCode, string>> = {
  internal: "알 수 없는 이유로 복사하지 못했어요",
  fileReadOnly: "이 파일을 읽을 권한이 없어요",
  fileCorrupt: "파일을 끝까지 읽지 못했어요",
  fileChanged: "앱이 본 뒤에 바뀐 파일이에요",
};
export const copyReason = (code: ErrorCode) => REASONS[code] ?? reasonText(code);

const NO_RIGHT = "읽을 권한은 탐색기에서 파일을 오른쪽 클릭하고 속성의 보안에서 볼 수 있어요";
const CHANGED = "바뀐 사진은 폴더를 다시 확인한 뒤에 지금 모습을 보고 다시 복사해 주세요";
export function copyHints(files: BlockedFile[]): string[] {
  const has = (wanted: ErrorCode) => files.some(({ code }) => code === wanted);
  const others = files.filter(({ code }) => code !== "fileReadOnly");
  return [
    ...hintsFor(others),
    ...(has("fileReadOnly") ? [NO_RIGHT] : []),
    ...(has("fileChanged") ? [CHANGED] : []),
  ];
}

/** `BlockedFile`s for the list. A photo without any file left has no path. */
export const uncopied = (run: CopyRun): BlockedFile[] =>
  run.failed.map(({ photo, file, path, code }) => ({
    file: file ?? null,
    path: path ?? `파일이 없는 사진 ${photo}`,
    code,
  }));

/** Stopped before their turn. */
export const notCopied = (run: CopyRun) => Math.max(0, run.photos - run.copied - run.failed.length);

export function copyResult(run: CopyRun): Words {
  const [failed, left] = [run.failed.length, notCopied(run)];
  const parts = [];
  if (failed > 0) parts.push(`${photoCount(failed)}은 복사하지 못했어요`);
  if (run.undated > 0)
    parts.push(`${photoCount(run.undated)}은 파일의 만든 날짜나 수정한 날짜가 원본과 달라요`);
  if (left > 0) parts.push(`${photoCount(left)}은 복사하기 전에 멈췄어요`);
  return {
    title:
      run.copied > 0
        ? `${photoCount(run.copied)}을 복사했어요`
        : left > 0
          ? "복사하기 전에 멈췄어요"
          : "사진을 복사하지 못했어요",
    text: parts.join(". "),
  };
}

const PLACES: Partial<Record<ErrorCode, Words>> = {
  folderInLibrary: {
    title: ERROR_WORDS.folderInLibrary.title,
    text: "여기에 복사하면 앱에 같은 사진이 또 들어와요. 다른 곳을 골라 주세요",
  },
  folderDisconnected: {
    title: "복사할 곳을 열 수 없어요",
    text: "드라이브를 연결하거나 다른 곳을 골라 주세요",
  },
  folderReadOnly: {
    title: ERROR_WORDS.folderReadOnly.title,
    text: "쓸 권한이 없는 폴더예요. 다른 곳을 골라 주세요",
  },
};

/** Why a copy cannot start where the user wants it. */
export function placeProblem(code: ErrorCode, { bytes, freeBytes }: CopyPreview): Words {
  if (code === "diskFull") {
    return {
      title: "복사할 공간이 모자라요",
      text: `${sizeText(bytes)}가 필요한데 ${typeof freeBytes === "number" ? `${sizeText(freeBytes)} 남았어요` : "그만큼 남지 않았어요"}. 공간을 비우거나 다른 곳을 골라 주세요`,
    };
  }
  const { title, help = "" } = ERROR_WORDS[code];
  return PLACES[code] ?? { title, text: help };
}

/** Nothing is said for `null`: not every service tells Windows what it uploads. */
export function uploadWords({ uploads }: CopyPreview): Words | null {
  if (!uploads) return null;
  return {
    title: uploads.service
      ? `이 폴더는 ${uploads.service}에 있어요`
      : "이 폴더는 인터넷 저장소와 이어져 있어요",
    text: "복사한 사진이 인터넷에 올라갈 수 있어요",
  };
}

const STOPS: Partial<Record<ErrorCode, Words>> = {
  folderDisconnected: {
    title: "복사할 폴더를 찾을 수 없어요",
    text: "드라이브를 다시 연결하면 이어서 복사할 수 있어요. 폴더를 지웠거나 옮겼다면 그만두고 새로 복사해 주세요",
  },
  folderReadOnly: {
    title: "복사할 폴더에 파일을 만들 수 없어요",
    text: "폴더에 쓸 권한을 확인하면 이어서 복사할 수 있어요",
  },
  folderInLibrary: {
    title: "복사할 폴더가 앱의 사진 폴더로 등록됐어요",
    text: "설정에서 그 폴더를 빼면 이어서 복사할 수 있어요",
  },
};

/** Why a copy stopped by itself on its way. */
export function stopWords({ shortage }: Job, code: ErrorCode): Words {
  const { title, help = "" } = code === "diskFull" ? diskFullWords(shortage) : ERROR_WORDS[code];
  return STOPS[code] ?? { title, text: help };
}
