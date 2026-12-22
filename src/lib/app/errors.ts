import { CommandError, type DiskShortage, type ErrorCode } from "$lib/api";

type Words = { title: string; help?: string };

/** What to say for each code: what happened, then what can be done (DESIGN chapter 7). */
export const ERROR_WORDS: Record<ErrorCode, Words> = {
  notImplemented: { title: "아직 준비 중인 기능이에요" },
  internal: { title: "하던 일을 마치지 못했어요", help: "사진은 그대로예요. 다시 해 보세요" },
  invalidInput: { title: "입력한 내용을 확인해 주세요" },
  notFound: { title: "찾는 것이 더 이상 없어요" },
  stale: { title: "그사이 내용이 바뀌었어요", help: "바뀐 내용을 확인하고 다시 해 보세요" },
  trialRequired: { title: "먼저 사진 일부로 시험해 주세요" },
  modelMissing: {
    title: "사진을 알아보는 AI가 필요해요",
    help: "사진 보기와 날짜로 찾기는 지금도 할 수 있어요",
  },
  modelFailed: { title: "여러 번 해 봤지만 분석하지 못했어요" },
  gpuUnavailable: {
    title: "쓸 수 있는 그래픽카드가 없어요",
    help: "그래픽카드 없이도 할 수 있지만 훨씬 오래 걸려요",
  },
  gpuOutOfMemory: {
    title: "그래픽 메모리가 부족해서 멈췄어요",
    help: "끝난 결과는 남아 있고 원본 사진은 그대로예요",
  },
  modelTimeout: { title: "시간이 너무 오래 걸려 분석하지 못했어요" },
  questionTooLong: {
    title: "태그의 묻는 말과 기준이 너무 길어요",
    help: "태그 화면에서 글을 줄인 뒤 다시 시도하세요",
  },
  downloadFailed: {
    title: "인터넷이 끊겨 멈췄어요",
    help: "받은 곳부터 이어서 받을 수 있어요",
  },
  checksumMismatch: { title: "받은 파일이 온전하지 않아요", help: "잘못된 파일은 지웠어요" },
  diskFull: { title: "저장 공간이 부족해서 멈췄어요", help: "끝난 결과는 남아 있어요" },
  fileMissing: { title: "파일을 찾을 수 없어요", help: "옮겼다면 옮긴 폴더를 추가하세요" },
  fileInUse: { title: "다른 프로그램이 쓰고 있어요" },
  fileReadOnly: { title: "읽기 전용이에요" },
  fileCloudOnly: {
    title: "OneDrive에만 있는 사진이에요",
    help: "탐색기에서 ‘항상 이 장치에 유지’를 고른 뒤 폴더를 다시 확인하세요",
  },
  fileCorrupt: { title: "파일 일부가 깨져 있어 분석하지 않았어요" },
  fileChanged: { title: "다른 프로그램이 바꾼 파일이에요" },
  fileTimeout: {
    title: "파일을 여는 데 너무 오래 걸렸어요",
    help: "드라이브나 네트워크 연결을 확인하고 다시 시도하세요",
  },
  formatUnsupported: { title: "아직 볼 수 없는 형식이에요" },
  originalLeft: {
    title: "지우지 마세요. 다른 이름으로 남은 원본이에요",
    help: "같은 폴더의 사진과 비교해 보고 이름을 바꾸면 다시 사진으로 읽어요",
  },
  recordUnreadable: { title: "태그를 쓴 기록을 읽을 수 없어요", help: "파일은 바꾸지 않았어요" },
  folderDisconnected: {
    title: "폴더가 연결되지 않았어요",
    help: "작은 그림으로 계속 볼 수 있어요",
  },
  folderMissing: {
    title: "사진이 있던 폴더를 찾을 수 없어요",
    help: "옮겼거나 이름을 바꿨다면 바뀐 폴더를 추가하세요",
  },
  folderReadOnly: { title: "이 폴더에는 파일을 만들 수 없어요", help: "다른 폴더를 골라 주세요" },
  folderInLibrary: {
    title: "앱에 등록한 사진 폴더 안이에요",
    help: "다른 폴더를 골라 주세요",
  },
  databaseDamaged: { title: "앱 정보가 손상됐어요", help: "사진은 그대로예요" },
  databaseTooNew: {
    title: "더 새 버전으로 만든 사진첩이에요",
    help: "앱을 최신 버전으로 업데이트해 주세요. 사진 파일과 사진첩은 그대로예요",
  },
  cancelled: { title: "취소했어요" },
};

/** Names the drive and the space it lacks, as far as they are known. */
export function diskFullWords(shortage: DiskShortage | null | undefined): Words {
  const { drive, missing } = shortage ?? {};
  const lack = missing ? `${(Math.ceil(missing / 1e8) / 10).toFixed(1)}GB 모자라서` : "부족해서";
  const place = drive ? `${drive.replace(":", "")} 드라이브를` : "저장 공간을";
  return { title: `저장 공간이 ${lack} 멈췄어요`, help: `${place} 비운 뒤 다시 시도하세요` };
}

export function errorWords(error: unknown): Words {
  if (!(error instanceof CommandError)) return ERROR_WORDS.internal;
  const { code, shortage } = error.error;
  return code === "diskFull" ? diskFullWords(shortage) : ERROR_WORDS[code];
}
