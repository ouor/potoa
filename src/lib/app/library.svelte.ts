import {
  commands,
  onAppEvent,
  unwrap,
  type Folder,
  type JobsOverview,
  type LibrarySummary,
  type Outcome,
  type Tag,
  type TagId,
} from "$lib/api";
import { untrack } from "svelte";
import { sayError } from "./toasts.svelte";

/** What most screens need to know about the library, kept up to date by events. */
class Library {
  summary = $state.raw<LibrarySummary | null>(null);
  folders = $state.raw<Folder[] | null>(null);
  tags = $state.raw<Tag[]>([]);
  jobs = $state.raw<JobsOverview | null>(null);
  /** Unsure photos worth reviewing, and people to name or tell apart, for the menu. */
  toReview = $state(0);
  peopleToDo = $state(0);

  /**
   * Counts every change of photos, dates, tags or people, so that a screen can load again.
   * `own`: the user just did it here and expects to see it.
   */
  change = $state.raw({ count: 0, own: false });

  tag(id: TagId): Tag | undefined {
    return this.tags.find((tag) => tag.id === id);
  }

  /** Loads everything and follows events until the returned function is called. */
  start(): () => void {
    void this.#load();
    void this.loadJobs();
    return onAppEvent((event) => {
      if (event.type === "jobs") this.jobs = event.overview;
      if (event.type === "libraryChanged") this.changed(false);
    });
  }

  /** Right after starting or resuming a job, not to wait for its first event. */
  loadJobs() {
    return this.#read(commands.getJobs(), (jobs) => (this.jobs = jobs));
  }

  changed(own: boolean) {
    this.change = { count: this.change.count + 1, own };
    void this.#load();
  }

  async #load() {
    await Promise.all([
      this.#read(commands.getLibrarySummary(), (summary) => (this.summary = summary)),
      this.#read(commands.listFolders(), (folders) => (this.folders = folders)),
      this.#read(commands.listTags(), (tags) => (this.tags = tags)),
      this.#read(commands.listReviewGroups(), (groups) => {
        this.toReview = groups
          .filter((group) => group.list === "unsure")
          .reduce((sum, group) => sum + group.photos, 0);
      }),
      this.#read(commands.getPeople(), (people) => {
        this.peopleToDo = people.unnamed.length + people.questions;
      }),
    ]);
  }

  /** What cannot be read yet stays as it was; the screen that needs it says why. */
  async #read<T>(outcome: Promise<Outcome<T>>, use: (data: T) => void) {
    const result = await outcome;
    if (result.status === "ok") use(result.data);
  }
}

export const library = new Library();

/**
 * Call while a component is made: runs `load` now and after every change of the library,
 * and when what `also` reads changes. What `load` itself reads never runs it again: it
 * often reads what it is about to set, which would go on for ever.
 * `isCurrent` tells whether an answer is still wanted, or a newer one is on its way.
 */
export function followLibrary(
  load: (isCurrent: () => boolean, own: boolean) => unknown,
  also?: () => unknown,
) {
  $effect(() => {
    const { own } = library.change;
    also?.();
    let current = true;
    untrack(() => void load(() => current, own));
    return () => (current = false);
  });
}

/** Runs a command for a button: errors become a toast and `undefined`. */
export async function attempt<T>(outcome: Promise<Outcome<T>>): Promise<T | undefined> {
  try {
    return await unwrap(outcome);
  } catch (error) {
    sayError(error);
    return undefined;
  }
}
