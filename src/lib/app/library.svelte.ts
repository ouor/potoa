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

/** Milliseconds in which changes count as one. */
const TOGETHER = 50;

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
   * `own`: the user just did it here and expects to see it. Changes that come together, as
   * a command and the event about it, count once.
   */
  change = $state.raw({ count: 0, own: false });
  /**
   * Counts them at once: what is loaded now knows all changes up to `made`. `ownMade` is
   * the last one of the user, which is on screen only with something loaded after it.
   */
  made = 0;
  ownMade = 0;
  /** What kept the summary, the folders or the tags from being read. */
  error = $state.raw<unknown>(null);

  /** Changes are being counted together. */
  #gathers = false;
  #reading = false;
  #readsAgain = false;
  /** The last change that `change` counted. */
  #told = 0;
  /** Requests and events of jobs. */
  #jobs = 0;

  tag(id: TagId): Tag | undefined {
    return this.tags.find((tag) => tag.id === id);
  }

  /** Loads everything and follows events until the returned function is called. */
  start(): () => void {
    void this.#load();
    void this.loadJobs();
    return onAppEvent((event) => {
      if (event.type === "jobs") {
        this.#jobs++;
        this.jobs = event.overview;
      }
      if (event.type === "libraryChanged") this.changed(false);
    });
  }

  /** Right after starting or resuming a job, not to wait for its first event. */
  loadJobs() {
    const asked = ++this.#jobs;
    return this.#read(commands.getJobs(), (jobs) => {
      // An event or a later answer knows better.
      if (asked === this.#jobs) this.jobs = jobs;
    });
  }

  /** After an error. */
  retry() {
    return Promise.all([this.#load(), this.loadJobs()]);
  }

  changed(own: boolean) {
    this.made++;
    if (own) this.ownMade = this.made;
    if (this.#gathers) return;
    this.#gathers = true;
    setTimeout(() => {
      this.#gathers = false;
      this.change = { count: this.change.count + 1, own: this.ownMade > this.#told };
      this.#told = this.made;
      void this.#load();
    }, TOGETHER);
  }

  /** One after another, so that an old answer never replaces a newer one. */
  async #load() {
    this.#readsAgain = true;
    if (this.#reading) return;
    this.#reading = true;
    try {
      while (this.#readsAgain) {
        this.#readsAgain = false;
        await this.#readAll();
      }
    } finally {
      this.#reading = false;
    }
  }

  async #readAll() {
    const [summary, folders, tags] = await Promise.all([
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
    this.error = summary ?? folders ?? tags;
  }

  /** What cannot be read stays as it was. Returns why. */
  async #read<T>(outcome: Promise<Outcome<T>>, use: (data: T) => void): Promise<unknown> {
    try {
      use(await unwrap(outcome));
      return null;
    } catch (error) {
      return error;
    }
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
