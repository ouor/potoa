import type { FaceStage, Folder, Job, JobsOverview } from "$lib/api";
import { isGrouping, trialSize } from "$lib/app/job-words";
import { count, photoCount } from "$lib/text";

export type Stage = { name: string; is: "done" | "now" | "later" | "unknown"; note: string };

const isStopped = ({ status }: Job) => status === "paused" || status === "interrupted";

/** The way from files to tags and people, and where the app is on it. */
export function stagesOf({ jobs, idle, photos }: JobsOverview, faces: FaceStage | null): Stage[] {
  const find = (kind: Job["kind"]) => jobs.find((job) => job.kind === kind);
  /** `null` when nothing of the kind is open. */
  const open = (name: string, kind: Job["kind"], waits: string): Stage | null => {
    const job = find(kind);
    if (!job) return null;
    if (job.status === "yielding" || job.status === "queued")
      return { name, is: "later", note: waits };
    if (job.status === "running" && isGrouping(job)) return { name, is: "now", note: "모으는 중" };
    const part =
      typeof job.total === "number" && job.total > 0
        ? `${Math.floor((job.done / job.total) * 100)}%`
        : photoCount(job.done);
    return { name, is: "now", note: isStopped(job) ? `${part}에서 멈춤` : part };
  };
  const tried = ["trialDone", "photosLeft", "allDone"].includes(idle) || find("tags") !== undefined;

  function tagged(): Omit<Stage, "name"> {
    if (idle === "allDone") return { is: "done", note: "끝남" };
    if (!tried) return { is: "later", note: "아직 안 함" };
    // Photos left are only counted while nothing runs (requests.md R27).
    if (jobs.length > 0) return { is: "unknown", note: "" };
    return { is: "later", note: "남은 사진 있음" };
  }

  const [reading, trying, tagging, finding] = [
    "사진 불러오기",
    `${photoCount(trialSize(photos))} 먼저 해 보기`,
    "태그 분석",
    "얼굴 찾기",
  ];
  const faceNotes = {
    off: "꺼 뒀어요",
    notStarted: "아직 안 함",
    running: "하는 중",
    done: "끝남",
  };
  return [
    open(reading, "import", "곧 시작") ??
      (idle === "noFolder"
        ? { name: reading, is: "later", note: "아직 안 함" }
        : { name: reading, is: "done", note: photoCount(photos) }),
    open(trying, "trial", "곧 시작") ??
      (tried
        ? { name: trying, is: "done", note: "끝남" }
        : { name: trying, is: "later", note: "아직 안 함" }),
    open(tagging, "tags", "이어서 할 차례") ?? { name: tagging, ...tagged() },
    open(finding, "faces", "이어서 할 차례") ?? {
      name: finding,
      is: faces === "done" ? "done" : "later",
      note: faces ? faceNotes[faces] : "",
    },
  ];
}

/** "MOV 298, MP4 14, 그 밖 48" */
export function skippedText(folders: Pick<Folder, "skipped">[]): string {
  const counts = new Map<string, number>();
  for (const { extension, files } of folders.flatMap((folder) => folder.skipped)) {
    const name = extension.toUpperCase();
    counts.set(name, (counts.get(name) ?? 0) + files);
  }
  const others = counts.get("") ?? 0;
  counts.delete("");
  const sorted = [...counts].sort((a, b) => b[1] - a[1]);
  const rest = sorted.slice(3).reduce((sum, [, files]) => sum + files, others);
  const parts = sorted.slice(0, 3).map(([name, files]) => `${name} ${count(files)}`);
  if (rest > 0) parts.push(`그 밖 ${count(rest)}`);
  return parts.join(", ");
}
