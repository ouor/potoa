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
  /** What `library.made` was when `result` was asked for: later changes are not in it. */
  asOf = $state(0);
  #waitingAsOf = 0;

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
    const known =
      query.people.every((id) => this.people.has(id)) &&
      query.places.every((id) => this.places.has(id));
    await Promise.all([this.#load(), known || this.#loadNames()]);
  }

  async add(target: SuggestionTarget, label: string) {
    if (target.type === "person") this.people = new Map(this.people).set(target.id, label);
    if (target.type === "place") this.places = new Map(this.places).set(target.id, label);
    await this.open(addTarget(this.query, target));
  }

  /** After a change in the library, or an error. */
  async reload() {
    if (this.active) await this.#loadNames();
    await this.#load();
  }

  showWaiting() {
    if (!this.waiting) return;
    [this.result, this.asOf, this.waiting] = [this.waiting, this.#waitingAsOf, null];
  }

  /**
   * Only what the user did may move what is on screen: another query, or a change that the
   * result does not show yet. That holds until it does, also when an analysis asks again.
   */
  async #load() {
    const request = ++this.#request;
    const asOf = library.made;
    const { query } = this;
    try {
      const result = await unwrap(commands.searchPhotos(query));
      if (request !== this.#request) return;
      const asked = query !== this.shown || library.ownMade > this.asOf || this.error !== null;
      this.error = null;
      const same =
        this.result?.photos.length === result.photos.length &&
        result.photos.every((photo, i) => photo === this.result?.photos[i]);
      if (asked || same || !this.result?.photos.length) {
        this.result = result;
        this.shown = query;
        this.asOf = asOf;
        this.waiting = null;
      } else {
        this.waiting = result;
        this.#waitingAsOf = asOf;
      }
    } catch (error) {
      if (request === this.#request) this.error = error;
    }
  }

  /** Names of the conditions, which may have changed. Drops conditions that are gone. */
  async #loadNames() {
    const { query } = this;
    const labels = await commands.describeQuery(query);
    if (labels.status === "error") return;
    const { people, values, places } = labels.data;
    this.people = new Map([...this.people, ...people]);
    this.places = new Map([...this.places, ...places]);
    if (query !== this.query) return;
    // What has no name was deleted or turned off.
    const [person, value, place] = [new Map(people), new Map(values), new Map(places)];
    const left = {
      ...query,
      people: query.people.filter((id) => person.has(id)),
      values: query.values.filter((ref) => value.has(ref.value)),
      places: query.places.filter((id) => place.has(id)),
    };
    const size = ({ people, values, places }: SearchQuery) =>
      people.length + values.length + places.length;
    if (size(left) < size(query)) this.query = left;
  }
}

export const search = new Search();
