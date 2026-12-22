import type { PhotoId, SaveTarget, TagId } from "$lib/api";

/** Which screen is open. The menu holds six; `jobs` opens from the status bar. */
export type Menu = "photos" | "review" | "people" | "tags" | "save" | "settings";
export type Screen = Menu | "jobs";
export const MENUS: Menu[] = ["photos", "review", "people", "tags", "save", "settings"];

/** A list of photos looked at one by one, above any screen (S3). */
type Viewer = {
  photos: PhotoId[];
  index: number;
  /** Where to put the focus after closing. */
  onclose?: (photo: PhotoId) => void;
};

class Navigation {
  screen = $state<Screen>("photos");
  /** Where the user was before the jobs, which lie outside the menu. */
  #before: Menu = "photos";
  viewer = $state<Viewer | null>(null);
  /** Chosen on another screen for the save screen, which takes it once. */
  saveTarget = $state.raw<SaveTarget | null>(null);
  /** The tag the tags screen should show first. */
  tag = $state<TagId | null>(null);
  /** A text for a new tag, typed in the search. */
  newTag = $state<string | null>(null);

  /** Set by a screen with unfinished work: asks the user and calls `go` to leave anyway. */
  asksBeforeLeaving: ((go: () => void) => void) | null = null;

  open(screen: Screen) {
    if (this.asksBeforeLeaving && screen !== this.screen) {
      return this.asksBeforeLeaving(() => this.#show(screen));
    }
    this.#show(screen);
  }

  #show(screen: Screen) {
    this.asksBeforeLeaving = null;
    this.viewer = null;
    if (this.screen !== "jobs") this.#before = this.screen;
    this.screen = screen;
  }

  closeJobs() {
    this.open(this.#before);
  }

  view(viewer: Viewer) {
    this.viewer = viewer;
  }

  closeViewer() {
    const { viewer } = this;
    const photo = viewer?.photos[viewer.index];
    this.viewer = null;
    if (photo !== undefined) viewer?.onclose?.(photo);
  }
}

export const navigation = new Navigation();
