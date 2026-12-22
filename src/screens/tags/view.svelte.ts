import type { TagId } from "$lib/api";
import { navigation } from "$lib/app/navigation.svelte";

export type View = "list" | "new" | "trial";

/** What the tags screen shows. It stays while another menu is open. */
class TagsView {
  current = $state<View>("list");
  /** The tag whose settings, or whose trial result, is shown. */
  tag = $state<TagId | null>(null);
  /** A question was changed and not tried: ask before it is lost. */
  #unsaved = $state(false);
  #stopsAsking: (() => void) | undefined;
  /** Goes on when the user gives the changes up. */
  pending = $state.raw<(() => void) | null>(null);

  get unsaved() {
    return this.#unsaved;
  }
  set unsaved(unsaved: boolean) {
    this.#unsaved = unsaved;
    this.#stopsAsking?.();
    this.#stopsAsking = unsaved
      ? navigation.askBeforeLeaving((go) => (this.pending = go))
      : undefined;
  }

  /** Runs `go`, after a question if something would be lost. */
  leave(go: () => void) {
    if (this.#unsaved) this.pending = go;
    else go();
  }
  giveUp() {
    const go = this.pending;
    this.unsaved = false;
    this.pending = null;
    go?.();
  }

  openList(tag: TagId | null = this.tag) {
    this.current = "list";
    this.tag = tag;
  }
  openTrial(tag: TagId | null) {
    this.current = "trial";
    this.tag = tag;
  }
  openNew() {
    this.current = "new";
  }
}

export const tagsView = new TagsView();
