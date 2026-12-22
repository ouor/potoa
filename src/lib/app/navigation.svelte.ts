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

/** Asks the user, and calls `go` to leave anyway. */
type Ask = (go: () => void) => void;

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

  #asks = new Set<Ask>();
  /**
   * For a part of a screen with unfinished work: `ask` is called before another screen
   * opens. Until the returned function is called, or the screen has changed.
   */
  askBeforeLeaving(ask: Ask): () => void {
    this.#asks.add(ask);
    return () => this.#asks.delete(ask);
  }

  /** The menu leads to the start of a screen. The screen takes this once. */
  toStart = $state(false);
  openMenu(menu: Menu) {
    this.open(menu, true);
  }

  open(screen: Screen, toStart = false) {
    const go = () => {
      this.#show(screen);
      this.toStart = toStart;
    };
    if (screen === this.screen) return go();
    // One after another, each only when the user gave up what the one before asked about.
    [...this.#asks].reduceRight<() => void>((next, ask) => () => ask(next), go)();
  }

  #show(screen: Screen) {
    this.viewer = null;
    if (screen === this.screen) return;
    this.#asks.clear();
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
