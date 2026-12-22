/** The first run: folders and models. The settings screen uses them too. */
import type { AssetId, ErrorCode, Folder, License, Model, ModelState } from "../bindings";
import { emit, fail, ok, photos, startJob, type Answers } from "./core";
import { modelScene, scene, sceneName } from "./scenes";

// Folders

const known: Folder[] = [
  {
    id: 1,
    path: "D:\\가족사진",
    connected: true,
    photos: Math.round(photos.length * 0.9),
    missing: 0,
    cloudOnly: scene.disconnected ? 86 : 0,
    unreadableFolders: scene.blocked ? 2 : 0,
    unreadableFiles: scene.blocked ? 3 : 0,
    skipped: [
      { extension: "mp4", files: 12 },
      { extension: "pdf", files: 3 },
    ],
  },
  {
    id: 2,
    path: "E:\\예전 사진",
    connected: !scene.disconnected,
    photos: Math.round(photos.length * 0.1),
    missing: 0,
    cloudOnly: 0,
    unreadableFolders: 0,
    unreadableFiles: 0,
    skipped: [],
  },
];
let folders = known;
if (scene.noFolders) folders = [];
if (sceneName === "nophotos") folders = folders.slice(0, 1);

// Models

const model = (
  id: AssetId,
  name: string,
  version: string,
  source: string,
  license: string,
  bytes: number,
): Model => ({
  info: { id, name, version, source, license, bytes, downloaded: true },
  state: { type: "ready" },
});

const D1 = "https://huggingface.co/LiquidAI/d1-2B-GGUF";
const ZOO = "https://github.com/opencv/opencv_zoo";
const QWEN = "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF";
const LFM = "LFM Open License 1.0";
const models: Model[] = [
  model("decisionModel", "d1-2B Q4_K_M", "929bede", D1, LFM, 1_099_636_928),
  model("decisionProjector", "d1-2B mmproj Q8_0", "929bede", D1, LFM, 203_031_872),
  model("faceDetector", "YuNet", "2026may", ZOO, "MIT", 229_738),
  model("faceRecognizer", "SFace", "2021dec", ZOO, "Apache-2.0", 38_696_353),
  model("draftModel", "Qwen3.5-2B Q4_K_M", "f6d5376", QWEN, "Apache-2.0", 1_280_835_840),
];
const PROBLEMS: Partial<Record<typeof modelScene, ErrorCode>> = {
  offline: "downloadFailed",
  full: "diskFull",
  broken: "checksumMismatch",
};
if (modelScene !== "ready") {
  const received = modelScene === "broken" ? 0 : 640_000_000;
  const first: ModelState =
    modelScene === "missing"
      ? { type: "missing" }
      : modelScene === "downloading"
        ? { type: "downloading", received }
        : {
            type: "stopped",
            received,
            problem: PROBLEMS[modelScene] ?? null,
            shortage: modelScene === "full" ? { drive: "C:", missing: 1_150_000_000 } : null,
          };
  models.forEach((each, i) => (each.state = i === 0 ? first : { type: "missing" }));
}

let queue: AssetId[] = [];
let timer: ReturnType<typeof setInterval> | undefined;

/** The files one after the other, 1.3 GB in about twelve seconds. */
function download() {
  clearInterval(timer);
  timer = setInterval(() => {
    const next = models.find((each) => queue.includes(each.info.id) && each.state.type !== "ready");
    if (!next) return clearInterval(timer);
    const before = "received" in next.state ? next.state.received : 0;
    const received = Math.min(next.info.bytes, before + 55_000_000);
    if (received === next.info.bytes) {
      next.state = { type: "ready" };
      return emit({ type: "modelsChanged" });
    }
    next.state = { type: "downloading", received };
    emit({ type: "download", asset: next.info.id, received });
  }, 500);
}
function downloadAll(ids: AssetId[]) {
  queue = ids;
  for (const each of models) {
    if (!ids.includes(each.info.id) || each.state.type === "ready") continue;
    const received = "received" in each.state ? each.state.received : 0;
    each.state = { type: "downloading", received };
  }
  download();
}
if (modelScene === "downloading") {
  downloadAll(models.slice(0, 4).map((each) => each.info.id));
}

export const hasModel = (id: AssetId) =>
  models.some((each) => each.info.id === id && each.state.type === "ready");

const text = "예시예요. 앱에서는 라이선스 전문이 나와요.";
const licenses: License[] = [
  { name: "d1-2B", version: "929bede", license: LFM, text },
  { name: "YuNet", version: "2026may", license: "MIT", text },
  { name: "SFace", version: "2021dec", license: "Apache-2.0", text },
  { name: "Qwen3.5-2B", version: "f6d5376", license: "Apache-2.0", text },
];

export const setupAnswers: Answers = {
  listFolders: () => (scene.unread === "library" ? fail("internal") : ok([...folders])),
  chooseFolder: () => {
    const next = known.find((folder) => !folders.includes(folder));
    if (!next) return ok(null);
    folders = [...folders, next];
    void startJob("import", Math.max(30, next.photos), {
      idle: "imported",
      done: () => emit({ type: "libraryChanged" }),
    });
    emit({ type: "libraryChanged" });
    return ok(next.id);
  },
  removeFolder: (id) => {
    folders = folders.filter((folder) => folder.id !== id);
    emit({ type: "libraryChanged" });
    return ok(null);
  },
  rescan: () => ok(null),

  listModels: () => ok(models.map((each) => ({ ...each }))),
  downloadModels: (ids) => {
    downloadAll(ids);
    emit({ type: "modelsChanged" });
    return ok(null);
  },
  cancelDownloads: () => {
    clearInterval(timer);
    for (const each of models) {
      if (each.state.type !== "downloading") continue;
      each.state = { type: "stopped", received: each.state.received, problem: null };
    }
    emit({ type: "modelsChanged" });
    return ok(null);
  },
  chooseModelFile: () => {
    const next = models.find((each) => each.state.type !== "ready");
    if (!next) return fail("checksumMismatch");
    next.state = { type: "ready" };
    emit({ type: "modelsChanged" });
    return ok(next.info.id);
  },
  listLicenses: () => ok(licenses),
};
