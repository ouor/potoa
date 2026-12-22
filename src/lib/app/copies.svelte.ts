import {
  CommandError,
  commands,
  type CopyPreview,
  type CopyRun,
  type CopyRunId,
  type CopyTarget,
  type JobId,
} from "$lib/api";
import { untrack } from "svelte";
import { copyResult } from "./copy-words";
import { attempt, library } from "./library.svelte";
import { say, sayError } from "./toasts.svelte";

/** Copying photos into a new folder: the dialog about it, and what earlier copies did. */
class Copies {
  /** What the dialog is about: photos to copy, or how a copy goes or went. */
  shown = $state.raw<{ target: CopyTarget } | { run: CopyRunId } | null>(null);
  /** Newest first. */
  runs = $state.raw<CopyRun[]>([]);
  error = $state.raw<unknown>(null);

  target = $derived(this.shown && "target" in this.shown ? this.shown.target : null);
  run = $derived.by(() => {
    const { shown } = this;
    return shown && "run" in shown ? this.runs.find((run) => run.id === shown.run) : undefined;
  });
  job = $derived(library.jobs?.jobs.find(({ id }) => id === this.run?.job) ?? null);

  /** The copies that were not over when last looked at. */
  #jobs: JobId[] | null = null;

  /** The copy being asked about would go where files are uploaded. */
  asksUpload = $state(false);
  /** The copies that went there, as far as this window knows. */
  #uploaded = $state.raw<ReadonlySet<CopyRunId>>(new Set());
  /** "사진은 이 PC 밖으로 나가지 않아요" would read like a promise about these copies too. */
  mayUpload = $derived(
    this.asksUpload || this.runs.some(({ id, isOpen }) => isOpen && this.#uploaded.has(id)),
  );

  #request = 0;
  #last = Promise.resolve();
  /** Ends when the newest list is here, also for those who asked earlier. */
  load(): Promise<void> {
    return (this.#last = this.#load());
  }
  async #load(): Promise<void> {
    const mine = ++this.#request;
    const answer = await commands.listCopyRuns();
    if (mine !== this.#request) return this.#last;
    this.error = answer.status === "error" ? new CommandError(answer.error) : null;
    if (answer.status === "ok") this.runs = answer.data;
  }

  /** Inside an effect of the app: notices when a copy begins and ends. */
  follow() {
    if (!library.jobs) return;
    const jobs = library.jobs.jobs.flatMap(({ id, kind }) => (kind === "copy" ? [id] : []));
    untrack(() => void this.#follow(jobs));
  }

  async #follow(jobs: JobId[]) {
    const before = this.#jobs;
    if (before?.join() === jobs.join()) return;
    this.#jobs = jobs;
    await this.load();
    const over = before?.filter((id) => !jobs.includes(id)) ?? [];
    const run = this.runs.find(({ job }) => over.some((id) => id === job));
    if (!run || run.id === this.run?.id) return;
    say(
      copyResult(run).title,
      run.retryable === 0
        ? { label: "폴더 열기", run: () => void this.openFolder(run) }
        : { label: "결과 보기", run: () => (this.shown = { run: run.id }) },
    );
  }

  /** Shows how a copy goes, from the job alone. */
  async showJob(id: JobId) {
    if (!this.runs.some(({ job }) => job === id)) await this.load();
    const run = this.runs.find(({ job }) => job === id);
    if (run) this.shown = { run: run.id };
    else if (this.error) sayError(this.error);
  }

  /** Returns the error, for the dialog to explain in place. */
  async start({ id, uploads }: CopyPreview) {
    const asked = this.shown;
    const answer = await commands.startCopy(id);
    if (answer.status === "error") return answer.error;
    await this.#began(answer.data, asked, !!uploads);
    return null;
  }

  async retry({ id }: CopyRun) {
    const asked = this.shown;
    const job = await attempt(commands.retryCopy(id));
    if (job === undefined) return void (await this.load());
    await this.#began(job, asked);
  }

  /** `asked`: the dialog that began it, which the user may have closed since. */
  async #began(job: JobId, asked: Copies["shown"], uploads = false) {
    await Promise.all([library.loadJobs(), this.load()]);
    const run = this.runs.find((candidate) => candidate.job === job);
    if (run && uploads) this.#uploaded = new Set([...this.#uploaded, run.id]);
    if (this.shown !== asked) return;
    // Without it nothing could be told about the copy here; the status bar still shows it.
    this.shown = run ? { run: run.id } : null;
  }

  async openFolder({ id }: CopyRun) {
    const answer = await commands.openCopyFolder(id);
    if (answer.status === "ok") return;
    if (answer.error.code !== "notFound") return sayError(new CommandError(answer.error));
    say("복사한 폴더를 찾을 수 없어요. 지웠거나 옮긴 것 같아요");
  }
}

export const copies = new Copies();
