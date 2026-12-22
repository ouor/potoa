import {
  CommandError,
  commands,
  type Job,
  type JobKind,
  type Outcome,
  type PhotoId,
  type SaveRun,
  type SaveRunId,
} from "$lib/api";
import { untrack } from "svelte";
import { library } from "./library.svelte";
import { navigation } from "./navigation.svelte";
import { conditionsOf, conditionsText } from "./query";
import { restoreResult, saveResult } from "./save-words";
import { say, sayError } from "./toasts.svelte";

type Kind = Extract<JobKind, "save" | "restore">;
const isSaving = (job: Job): job is Job & { kind: Kind } =>
  job.kind === "save" || job.kind === "restore";

/** Writing tags into files: the job that runs, and what earlier ones did. */
class Saves {
  /** Newest first. */
  runs = $state.raw<SaveRun[] | null>(null);
  error = $state.raw<unknown>(null);
  /** The search of a run in words, by run. */
  searches = $state.raw(new Map<SaveRunId, string>());
  /** What ended last, until the user has seen the result. */
  ended = $state.raw<{ run: SaveRunId; kind: Kind } | null>(null);
  /** Photos chosen on the photos screen, kept until they are saved. */
  photos = $state.raw<PhotoId[]>([]);

  job = $derived(library.jobs?.jobs.find(isSaving) ?? null);
  /** The app ended while it changed files: asked before anything else. */
  interrupted = $derived(this.runs?.find((run) => run.status === "interrupted") ?? null);

  #kind: Kind | null = null;
  #run: SaveRunId | null = null;

  async load() {
    const answer = await commands.listSaveRuns();
    if (answer.status === "error") return void (this.error = new CommandError(answer.error));
    this.error = null;
    this.runs = answer.data;
    const open = answer.data.find((run) => run.status === "running" || run.status === "restoring");
    if (open) this.#run = open.id;
    await Promise.all(answer.data.map((run) => this.#describe(run)));
  }

  /** Inside an effect of the app: notices when a job begins and ends. */
  follow() {
    if (!library.jobs) return;
    const kind = this.job?.kind ?? null;
    untrack(() => void this.#follow(kind));
  }

  async #follow(kind: Kind | null) {
    const before = this.#kind;
    if (kind === before && this.runs) return;
    this.#kind = kind;
    await this.load();
    if (!before || kind) return;
    const run = this.runs?.find((candidate) => candidate.id === this.#run) ?? this.runs?.[0];
    this.#run = null;
    if (!run) return;
    this.ended = { run: run.id, kind: before };
    if (navigation.screen === "save" && !navigation.viewer) return;
    const { title } = before === "save" ? saveResult(run) : restoreResult(run);
    say(title, { label: "결과 보기", run: () => navigation.open("save") });
  }

  /** Runs a command that starts writing files. Returns the error, for the caller to explain. */
  async begin(kind: Kind, run: SaveRunId | null, outcome: Promise<Outcome<unknown>>) {
    const answer = await outcome;
    if (answer.status === "error") return answer.error;
    this.ended = null;
    this.#kind = kind;
    this.#run = run;
    await library.loadJobs();
    await this.load();
    // A short job may be over already.
    void this.#follow(this.job?.kind ?? null);
    return null;
  }

  retry(run: SaveRun) {
    return this.#say(this.begin("save", run.id, commands.retrySave(run.id)));
  }

  restore(run: SaveRun) {
    return this.#say(this.begin("restore", run.id, commands.restoreSave(run.id)));
  }

  async #say(beginning: ReturnType<Saves["begin"]>) {
    const error = await beginning;
    if (!error) return;
    sayError(new CommandError(error));
    await this.load();
  }

  targetText(run: SaveRun): string {
    if (run.target.type === "allChanges") return "바뀐 사진 전체";
    if (run.target.type === "photos") return "고른 사진";
    return this.searches.get(run.id) ?? "검색 결과";
  }

  async #describe(run: SaveRun) {
    if (run.target.type !== "search" || this.searches.has(run.id)) return;
    const { query } = run.target;
    const labels = await commands.describeQuery(query);
    if (labels.status === "error") return;
    const names = { people: new Map(labels.data.people), places: new Map(labels.data.places) };
    const conditions = conditionsOf(query, library.tags, names);
    // What was deleted since has no name any more.
    const known = conditions.filter(({ label }) => label !== "…");
    if (known.length === 0) return;
    this.searches = new Map(this.searches).set(run.id, conditionsText(known));
  }
}

export const saves = new Saves();
