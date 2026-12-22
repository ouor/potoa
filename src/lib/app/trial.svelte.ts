import { commands, type PhotoId, type TagId, type TrialOverview, type ValueId } from "$lib/api";
import { attempt, library } from "./library.svelte";

/** The trial of 200 photos: the first run, the tags screen and making a tag share it. */
class Trial {
  overview = $state.raw<TrialOverview | null>(null);
  job = $derived(library.jobs?.jobs.find((job) => job.kind === "trial"));
  running = $derived(!!this.job);
  /** Before the photos are drawn: as many as there will be. */
  size = $derived(this.overview?.photos || Math.min(200, library.summary?.photos ?? 200));

  /** Whether the question of now has been tried. Tags that are off are not told. */
  has(tag: TagId): boolean {
    return this.overview?.tags.some((tried) => tried.tag === tag) ?? false;
  }

  async load() {
    const answer = await commands.getTrial();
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

  /** What a tag said before its question was changed, to show which photos differ now. */
  before = $state.raw(new Map<TagId, Map<PhotoId, ValueId | null>>());

  /** Call before `updateTag`, whose next trial is compared with this one. */
  async remember(tag: TagId) {
    if (!this.has(tag)) return;
    const answer = await commands.getTrialResult(tag);
    if (answer.status === "error") return;
    const values = answer.data.photos.map(({ photo, value }) => [photo, value ?? null] as const);
    this.before = new Map(this.before).set(tag, new Map(values));
  }

  /** `null` tries the built-in tags. Returns whether it has started. */
  async start(tag: TagId | null): Promise<boolean> {
    if ((await attempt(commands.startTrial(tag))) === undefined) return false;
    await library.loadJobs();
    return true;
  }
}

export const trial = new Trial();
