import {
  commands,
  onAppEvent,
  type AssetId,
  type DiskShortage,
  type ErrorCode,
  type Model,
} from "$lib/api";
import { attempt } from "$lib/app/library.svelte";
import { say } from "$lib/app/toasts.svelte";
import { bytesText } from "$lib/text";

/** Files that are one program to the user. */
export type Program = {
  key: "tags" | "faces" | "drafts";
  does: string;
  models: Model[];
  bytes: number;
  ready: boolean;
};

/** "1.3GB", and "0.04GB" for what would be 0.0. */
export const sizeOf = ({ bytes }: Program) => bytesText(bytes, bytes < 1e8 ? 2 : 1);

const PROGRAMS: { key: Program["key"]; does: string; ids: AssetId[] }[] = [
  { key: "tags", does: "사진 태그 달기", ids: ["decisionModel", "decisionProjector"] },
  { key: "faces", does: "얼굴 찾기", ids: ["faceDetector", "faceRecognizer"] },
  { key: "drafts", does: "새 태그 초안 쓰기", ids: ["draftModel"] },
];

/** The programs to download and how far they are. */
export class Models {
  list = $state.raw<Model[] | null>(null);
  error = $state.raw(false);
  #received = $state.raw(new Map<AssetId, number>());
  /** Bytes in a second, smoothed. */
  #speed = $state<number | null>(null);
  #last: { at: number; total: number } | null = null;

  programs: Program[] = $derived(
    PROGRAMS.flatMap(({ key, does, ids }) => {
      const models = this.list?.filter((model) => ids.includes(model.info.id)) ?? [];
      if (models.length === 0) return [];
      const bytes = models.reduce((sum, model) => sum + model.info.bytes, 0);
      return [{ key, does, models, bytes, ready: models.every((m) => m.state.type === "ready") }];
    }),
  );
  downloading = $derived(this.list?.some((model) => model.state.type === "downloading") ?? false);
  problem: ErrorCode | null = $derived.by(() => {
    if (this.downloading) return null;
    for (const { state } of this.list ?? []) {
      if (state.type === "stopped" && state.problem) return state.problem;
    }
    return null;
  });

  shortage: DiskShortage | null = $derived.by(() => {
    for (const { state } of this.list ?? []) {
      if (state.type === "stopped" && state.shortage) return state.shortage;
    }
    return null;
  });

  /** Bytes here already, of the files in `ids`. */
  received(ids: AssetId[]): number {
    return (this.list ?? [])
      .filter((model) => ids.includes(model.info.id))
      .reduce((sum, { info, state }) => {
        if (state.type === "ready") return sum + info.bytes;
        if (state.type === "missing") return sum;
        return sum + Math.max(state.received, this.#received.get(info.id) ?? 0);
      }, 0);
  }

  secondsLeft(bytes: number): number | null {
    return this.#speed ? bytes / this.#speed : null;
  }

  async load() {
    const answer = await commands.listModels();
    this.error = answer.status === "error";
    if (answer.status !== "ok") return;
    this.list = answer.data;
    this.#received = new Map();
  }

  /** Until the returned function is called. */
  follow(): () => void {
    void this.load();
    return onAppEvent((event) => {
      if (event.type === "modelsChanged") void this.load();
      if (event.type !== "download") return;
      this.#received = new Map(this.#received).set(event.asset, event.received);
      this.#measure();
    });
  }

  #measure() {
    const all = (this.list ?? []).map((model) => model.info.id);
    const now = { at: performance.now(), total: this.received(all) };
    const last = this.#last;
    if (last && now.at - last.at < 1000) return;
    this.#last = now;
    if (!last || now.total <= last.total) return;
    const speed = ((now.total - last.total) / (now.at - last.at)) * 1000;
    this.#speed = this.#speed === null ? speed : this.#speed * 0.7 + speed * 0.3;
  }

  async download(ids: AssetId[]) {
    this.#speed = null;
    this.#last = null;
    await attempt(commands.downloadModels(ids));
    await this.load();
  }

  choosing = $state(false);
  /** Takes a file the user already has. */
  async chooseFile() {
    this.choosing = true;
    const id = await attempt(commands.chooseModelFile());
    this.choosing = false;
    await this.load();
    const program = this.programs.find(({ models }) => models.some(({ info }) => info.id === id));
    if (program) say(`‘${program.does}’에 쓰는 파일이에요. 이제 쓸 수 있어요`);
  }

  async cancel() {
    await attempt(commands.cancelDownloads());
    await this.load();
  }
}
