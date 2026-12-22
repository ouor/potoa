import { library } from "./library.svelte";

/**
 * Answers the user gave to what is on screen and that it does not show yet. In between
 * nothing takes a second answer: it was meant for whatever comes next.
 */
export class Answers<K> {
  /** What `library.made` was after each answer; `Infinity` while it is being recorded. */
  #given = $state.raw<ReadonlyMap<K, number>>(new Map());

  /** `asOf`: what `library.made` was when that on screen was asked for. */
  isOpen(key: K, asOf: number): boolean {
    return (this.#given.get(key) ?? 0) <= asOf;
  }

  /** `done` says whether the answer was recorded. If not, the question is open again. */
  async give(key: K, done: Promise<boolean>): Promise<boolean> {
    this.#given = new Map(this.#given).set(key, Infinity);
    let worked = false;
    try {
      worked = await done;
    } finally {
      this.#given = new Map(this.#given).set(key, worked ? library.made : 0);
    }
    return worked;
  }
}
