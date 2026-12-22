<script lang="ts">
  import { createVirtualizer, defaultRangeExtractor } from "@tanstack/svelte-virtual";
  import type { PhotoId } from "$lib/api";
  import { tick, untrack, type Snippet } from "svelte";
  import { itemAt, layOut, neighbour, rowOf, type GridLayout } from "./grid-layout";
  import PhotoTile from "./PhotoTile.svelte";

  type Props = {
    label: string;
    photos: PhotoId[];
    /** Width divided by height, in the order of `photos`. */
    ratios: number[];
    /** How many photos each section has, in order. */
    counts: number[];
    /** Content of a section's title line, which sticks to the top. */
    header: Snippet<[section: number]>;
    /** Something above one section, of a fixed height. */
    lead?: { section: number; size: number; content: Snippet } | null;
    /** Read aloud for a photo. */
    describe: (photo: PhotoId, section: number) => string;

    /** Unsure photos with their mark: "애매" or "모르겠음". */
    unsure?: ReadonlyMap<PhotoId, string>;
    confirmed?: ReadonlySet<PhotoId>;
    posted?: ReadonlySet<PhotoId>;
    /** Buttons over an unsure photo wide enough for them. */
    answers?: Snippet<[photo: PhotoId]>;

    selected?: ReadonlySet<PhotoId>;
    /** Clicks choose photos instead of opening them. */
    selecting?: boolean;
    onopen: (index: number) => void;

    /** A new value shows the grid from `startAt`; otherwise it stays where it is. */
    subject?: unknown;
    startAt?: number;
    /** Covered at the bottom, by the selection bar. */
    inset?: number;
    /** The section at the top of the view. */
    current?: number;
    onscroll?: (top: number) => void;
    /** The photo that has, or had, the focus. */
    active?: PhotoId | null;
  };
  let {
    label,
    photos,
    ratios,
    counts,
    header,
    lead = null,
    describe,
    unsure = new Map(),
    confirmed = new Set(),
    posted = new Set(),
    answers,
    selected = $bindable(new Set()),
    selecting = $bindable(false),
    onopen,
    subject,
    startAt = 0,
    inset = 0,
    current = $bindable(0),
    onscroll,
    active = $bindable(null),
  }: Props = $props();

  const HEADER = 56;
  /** Buttons need this much room; narrower photos are answered in the detail view. */
  const ANSWERS_WIDTH = 120;

  let viewport = $state<HTMLDivElement | null>(null);
  let width = $state(0);
  let windowWidth = $state(0);

  const layout = $derived(
    layOut(ratios, counts, {
      width: Math.floor(width),
      target: windowWidth >= 1600 ? 230 : 180,
      header: HEADER,
      lead,
    }),
  );
  const places = $derived(new Map(photos.map((photo, index) => [photo, index])));
  const activeIndex = $derived((active !== null && places.get(active)) || 0);
  const activeRow = $derived(rowOf(layout.items, activeIndex));

  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => viewport,
    estimateSize: () => 0,
    overscan: 5,
  });

  // The row with the focus stays in the page, or the keyboard would lose its place.
  $effect(() => {
    const row = activeRow;
    untrack(() =>
      $virtualizer.setOptions({
        rangeExtractor: (range) => {
          const indexes = defaultRangeExtractor(range);
          const near = indexes.includes(row) || row < 0 || row >= range.count;
          return near ? indexes : [...indexes, row].sort((a, b) => a - b);
        },
      }),
    );
  });

  let before: { layout: GridLayout; photos: PhotoId[]; subject: unknown } | null = null;

  $effect(() => {
    const now = { layout, photos, subject };
    untrack(() => {
      if (!viewport || width === 0 || now.layout.items.length === 0) return;
      const { items } = now.layout;
      const top = before && before.subject === now.subject ? stay(before, now) : startAt;
      $virtualizer.setOptions({
        count: items.length,
        estimateSize: (index) => items[index]?.size ?? 0,
      });
      $virtualizer.measure();
      viewport.scrollTop = top;
      // Right after the width is known the page has not grown to the new height yet.
      if (viewport.scrollTop < top) {
        void tick().then(() => {
          if (viewport && before === now) viewport.scrollTop = top;
        });
      }
      before = now;
    });
  });

  /** Where to scroll so that the photo at the top stays there in another layout. */
  function stay(old: NonNullable<typeof before>, now: NonNullable<typeof before>): number {
    const top = viewport?.scrollTop ?? 0;
    if (top === 0 || old.layout === now.layout) return top;
    const { items } = old.layout;
    let at = itemAt(items, top + HEADER);
    while (at < items.length - 1 && items[at]?.kind !== "row") at++;
    const row = items[at];
    if (row?.kind !== "row") return top;
    const kept = old.photos.slice(row.start, row.start + 500).find((photo) => places.has(photo));
    if (kept === undefined) return top;
    const target = now.layout.items[rowOf(now.layout.items, places.get(kept) ?? 0)];
    return target ? Math.max(0, target.top - (row.top - top)) : top;
  }

  /** Only sections and rows near the view, as the virtualizer says. */
  const visible = $derived.by(() => {
    const sections = new Map<number, number[]>();
    let leadShown = false;
    for (const { index } of $virtualizer.getVirtualItems()) {
      const item = layout.items[index];
      if (!item) continue;
      if (item.kind === "lead") {
        leadShown = true;
        continue;
      }
      const rows = sections.get(item.section) ?? [];
      if (item.kind === "row") rows.push(index);
      sections.set(item.section, rows);
    }
    return { sections: [...sections], leadShown };
  });

  function scrolled() {
    if (!viewport) return;
    const item = layout.items[itemAt(layout.items, viewport.scrollTop + 1)];
    if (item && item.section !== current) current = item.section;
    onscroll?.(viewport.scrollTop);
  }

  export function scrollToSection(section: number) {
    const place = layout.sections[section];
    if (!viewport || !place) return;
    viewport.scrollTop = place.top - (lead?.section === section ? lead.size : 0);
  }

  function scrollToPhoto(index: number) {
    const row = layout.items[rowOf(layout.items, index)];
    if (!viewport || !row) return;
    const top = row.top - HEADER;
    const bottom = row.top + row.size - viewport.clientHeight + inset;
    if (viewport.scrollTop > top) viewport.scrollTop = top;
    else if (viewport.scrollTop < bottom) viewport.scrollTop = bottom;
  }

  export async function focusPhoto(photo: PhotoId | undefined) {
    const index = photo === undefined ? undefined : places.get(photo);
    if (photo === undefined || index === undefined) return;
    active = photo;
    scrollToPhoto(index);
    // Once for the row, once for what the virtualizer adds after it.
    await tick();
    await tick();
    viewport?.querySelector<HTMLElement>(`[data-photo="${photo}"]`)?.focus({ preventScroll: true });
  }

  let anchor: PhotoId | null = null;
  /** What a range replaces while it grows and shrinks. */
  let kept: ReadonlySet<PhotoId> = new Set();

  function toggle(photo: PhotoId) {
    const next = new Set(selected);
    if (!next.delete(photo)) next.add(photo);
    selected = next;
    selecting = true;
    anchor = photo;
    kept = next;
  }

  function extendTo(index: number) {
    if (anchor === null || !places.has(anchor)) {
      anchor = photos[activeIndex] ?? null;
      kept = selected;
    }
    const from = (anchor !== null && places.get(anchor)) || 0;
    const range = photos.slice(Math.min(from, index), Math.max(from, index) + 1);
    selected = new Set([...kept, ...range]);
    selecting = true;
  }

  function click(event: MouseEvent, photo: PhotoId, index: number) {
    if (event.shiftKey) extendTo(index);
    else if (selecting || event.ctrlKey || event.metaKey) toggle(photo);
    else onopen(index);
    active = photo;
  }

  /** The photo a key goes to, or `null` when the key means something else. */
  function destination(event: KeyboardEvent): number | null {
    const end = photos.length - 1;
    const section = layout.sections.findLastIndex((place) => place.start <= activeIndex);
    const page = () => {
      const row = layout.items[activeRow];
      const step = (viewport?.clientHeight ?? 0) - HEADER - inset;
      const top = (row?.top ?? 0) + (event.key === "PageUp" ? -step : step);
      let at = itemAt(layout.items, top);
      while (at < layout.items.length - 1 && layout.items[at]?.kind !== "row") at++;
      const target = layout.items[at];
      return target?.kind === "row" ? target.start : activeIndex;
    };
    switch (event.key) {
      case "ArrowLeft":
        return Math.max(0, activeIndex - 1);
      case "ArrowRight":
        return Math.min(end, activeIndex + 1);
      case "ArrowUp":
        if (event.ctrlKey) {
          const start = layout.sections[section]?.start ?? 0;
          return start < activeIndex ? start : (layout.sections[section - 1]?.start ?? 0);
        }
        return neighbour(layout.items, activeIndex, -1);
      case "ArrowDown":
        if (event.ctrlKey) return layout.sections[section + 1]?.start ?? activeIndex;
        return neighbour(layout.items, activeIndex, 1);
      case "Home":
        return 0;
      case "End":
        return end;
      case "PageUp":
      case "PageDown":
        return page();
      default:
        return null;
    }
  }

  function keydown(event: KeyboardEvent) {
    // Buttons in headers and over photos keep their own keys.
    if (!(event.target as HTMLElement).hasAttribute("data-photo")) return;
    const photo = photos[activeIndex];
    if (photo === undefined) return;
    const target = destination(event);
    if (target !== null) {
      if (event.shiftKey) extendTo(target);
      void focusPhoto(photos[target]);
    } else if (event.key === "Enter") onopen(activeIndex);
    else if (event.key === " ") toggle(photo);
    else if (event.code === "KeyA" && event.ctrlKey) {
      selected = new Set(photos);
      selecting = true;
    } else return;
    event.preventDefault();
  }
</script>

<svelte:window bind:innerWidth={windowWidth} />

<!-- The keys move between the photos inside, which have the focus themselves. -->
<div
  class="viewport"
  bind:this={viewport}
  onscroll={scrolled}
  onkeydown={keydown}
  role="grid"
  tabindex="-1"
  aria-label={label}
  aria-multiselectable="true"
  aria-rowcount={layout.items.length}
>
  <div
    class="content"
    bind:clientWidth={width}
    style:height="{layout.height + inset + 24}px"
    role="presentation"
  >
    {#if lead && visible.leadShown}
      {const place = $derived(layout.sections[lead.section])}
      <div
        class="lead"
        style:top="{(place?.top ?? 0) - lead.size}px"
        style:height="{lead.size}px"
        role="presentation"
      >
        {@render lead.content()}
      </div>
    {/if}
    {#each visible.sections as [section, rows] (section)}
      {const place = $derived(layout.sections[section])}
      {#if place}
        <div
          class="section"
          style:top="{place.top}px"
          style:height="{place.size}px"
          role="rowgroup"
        >
          <div class="header" role="row">
            <div class="title" role="rowheader">{@render header(section)}</div>
          </div>
          {#each rows as index (index)}
            {const row = $derived(layout.items[index])}
            {#if row?.kind === "row"}
              <div
                class="row"
                style:top="{row.top - place.top}px"
                style:height="{row.size - 4}px"
                role="row"
                aria-rowindex={index + 1}
              >
                {#each row.widths as tileWidth, i (photos[row.start + i])}
                  {const at = $derived(row.start + i)}
                  {const photo = $derived(photos[at])}
                  {#if photo !== undefined}
                    {const asks = $derived(answers && unsure.has(photo) && !selecting)}
                    <div
                      class="cell"
                      style:width="{tileWidth}px"
                      role="gridcell"
                      aria-selected={selecting ? selected.has(photo) : undefined}
                    >
                      <PhotoTile
                        {photo}
                        data-photo={photo}
                        tabindex={at === activeIndex ? 0 : -1}
                        aria-label={describe(photo, section)}
                        unsure={unsure.get(photo) ?? null}
                        confirmed={confirmed.has(photo)}
                        posted={posted.has(photo)}
                        selected={selecting ? selected.has(photo) : null}
                        answers={asks && tileWidth >= ANSWERS_WIDTH ? tileAnswers : undefined}
                        onfocus={() => (active = photo)}
                        onclick={(event) => click(event, photo, at)}
                      />
                      {#snippet tileAnswers()}{@render answers?.(photo)}{/snippet}
                    </div>
                  {/if}
                {/each}
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    {/each}
  </div>
</div>

<style>
  .viewport {
    height: 100%;
    overflow: hidden auto;
    padding: 0 var(--grid-end, var(--page-x)) 0 var(--page-x);
    /* The browser would move the view on its own when rows come and go. */
    overflow-anchor: none;
    scrollbar-color: var(--surface-3) transparent;
    scrollbar-width: thin;
    outline: 0;
  }

  .content {
    position: relative;
    contain: layout style;
  }

  .section,
  .lead {
    position: absolute;
    right: 0;
    left: 0;
  }

  .header {
    position: sticky;
    top: 0;
    z-index: var(--z-sticky);
    height: 56px;
    /* Hides the focus ring of photos below it. */
    margin: 0 calc(-1 * var(--sp-1));
    padding: 0 var(--sp-1);
    background: var(--bg);
  }

  .title {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: 100%;
    padding-top: 6px;
  }

  .row {
    position: absolute;
    left: 0;
    display: flex;
    gap: var(--photo-gap);
  }

  .cell {
    flex: none;
  }
</style>
