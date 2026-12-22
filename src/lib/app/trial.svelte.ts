import { CommandError, commands, type TagId, type TrialOverview } from "$lib/api";
import { trialSize } from "./job-words";
import { attempt, library } from "./library.svelte";

/** The trial of 200 photos: the first run, the tags screen and making a tag share it. */
class Trial {
  overview = $state.raw<TrialOverview | null>(null);
  /** Why it could not be read. What was read before stays. */
  error = $state.raw<CommandError | null>(null);
  #request = 0;
  job = $derived(library.jobs?.jobs.find((job) => job.kind === "trial"));
  running = $derived(!!this.job);
  #reads = $derived(library.jobs?.jobs.some((job) => job.kind === "import") ?? false);
  /** Before the photos are drawn: as many as there will be. */
  size = $derived(
    this.overview?.photos || trialSize(this.#reads ? 0 : (library.summary?.photos ?? 0)),
  );
  /** Why it is not 200, which the user has read about. */
  why = $derived(this.size < 200 ? "지금 볼 수 있는 사진이 200장보다 적어 모두 시험해요" : null);

  /** Whether the question of now has been tried. Tags that are off are not told. */
  has(tag: TagId): boolean {
    return this.overview?.tags.some((tried) => tried.tag === tag) ?? false;
  }

  async load() {
    const request = ++this.#request;
    const answer = await commands.getTrial();
    if (request !== this.#request) return;
    this.error = answer.status === "error" ? new CommandError(answer.error) : null;
    if (answer.status === "ok") this.overview = answer.data;
  }

  /**
   * Call while a component is made: keeps `overview` right as long as the component is
   * there. What a running analysis changes once a second does not matter here.
   */
  follow() {
    let wasRunning = true;
    let seen = -1;
    $effect(() => {
      const { count, own } = library.change;
      const ended = wasRunning && !this.running;
      wasRunning = this.running;
      if (this.running || (!ended && count !== seen && !own)) return;
      seen = count;
      void this.load();
    });
  }

  /** `null` tries the built-in tags. Returns whether it has started. */
  async start(tag: TagId | null): Promise<boolean> {
    if ((await attempt(commands.startTrial(tag))) === undefined) return false;
    await library.loadJobs();
    return true;
  }
}

export const trial = new Trial();
