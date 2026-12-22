import {
  commands,
  type PersonId,
  type PlaceId,
  type SearchQuery,
  type SearchResult,
  type SuggestionTarget,
  unwrap,
} from "$lib/api";
import { addTarget, conditionsOf, emptyQuery, hasConditions, type Condition } from "./query";
import { library } from "./library.svelte";

/** The search of the photos screen. Other screens use its query: "지금 검색 결과만". */
class Search {
  query = $state.raw<SearchQuery>(emptyQuery);
  result = $state.raw<SearchResult | null>(null);
  /** The query `result` belongs to; the photos of the last one stay while a new one loads. */
  shown = $state.raw<SearchQuery>(emptyQuery);
  error = $state.raw<unknown>(null);
  /** A newer result that would move what the user is looking at. */
  waiting = $state.raw<SearchResult | null>(null);

  people = $state.raw(new Map<PersonId, string>());
  places = $state.raw(new Map<PlaceId, string>());

  active = $derived(hasConditions(this.query));
  conditions: Condition[] = $derived(conditionsOf(this.query, library.tags, this));
  /** Photos that analysis found since, for "새로 찾은 사진 12장 보기". */
  newlyFound = $derived.by(() => {
    if (!this.waiting || !this.result) return 0;
    const shown = new Set(this.result.photos);
    return this.waiting.photos.filter((photo) => !shown.has(photo)).length;
  });

  /** Where the grid was scrolled to, for coming back from another screen. */
  scroll = 0;
  /** The same for the whole library, for the moment all conditions are gone. */
  #browseScroll = 0;

  #request = 0;

  /** Shows the photos of another query, from the top. */
  async open(query: SearchQuery) {
    if (!this.active) this.#browseScroll = this.scroll;
    this.query = query;
    this.scroll = this.active ? 0 : this.#browseScroll;
    await Promise.all([this.#load(true), this.#loadNames()]);
  }

  async add(target: SuggestionTarget, label: string) {
    if (target.type === "person") this.people = new Map(this.people).set(target.id, label);
    if (target.type === "place") this.places = new Map(this.places).set(target.id, label);
    await this.open(addTarget(this.query, target));
  }

  /** After a change in the library. Only `own` changes may move what is on screen. */
  reload(own: boolean) {
    return this.#load(own);
  }

  showWaiting() {
    if (this.waiting) this.result = this.waiting;
    this.waiting = null;
  }

  async #load(show: boolean) {
    const request = ++this.#request;
    const { query } = this;
    try {
      const result = await unwrap(commands.searchPhotos(query));
      if (request !== this.#request) return;
      this.error = null;
      const same =
        this.result?.photos.length === result.photos.length &&
        result.photos.every((photo, i) => photo === this.result?.photos[i]);
      if (show || same || query !== this.shown || !this.result?.photos.length) {
        this.result = result;
        this.shown = query;
        this.waiting = null;
      } else {
        this.waiting = result;
      }
    } catch (error) {
      if (request === this.#request) this.error = error;
    }
  }

  async #loadNames() {
    const known =
      this.query.people.every((id) => this.people.has(id)) &&
      this.query.places.every((id) => this.places.has(id));
    if (known) return;
    const labels = await commands.describeQuery(this.query);
    if (labels.status === "error") return;
    this.people = new Map([...this.people, ...labels.data.people]);
    this.places = new Map([...this.places, ...labels.data.places]);
  }
}

export const search = new Search();
