<script lang="ts">
  import { pictureUrl, type PhotoId } from "$lib/api";
  import { isTyping } from "$lib/app/keys";
  import { tick } from "svelte";
  import PhotoTile from "./PhotoTile.svelte";
  import { bestFit, fitAll, REVIEW_GAP } from "./review-layout";

  type Props = {
    label: string;
    photos: PhotoId[];
    /** Photos marked as wrong, with what they are instead: "산", "아니오", "보류". */
    wrong: ReadonlyMap<PhotoId, string>;
    /** Photos that were unsure and got an answer. */
    answered?: ReadonlyMap<PhotoId, string>;
    ontoggle: (photo: PhotoId) => void;
    describe: (photo: PhotoId, index: number) => string;
    /** Shows any number of photos and scrolls, for trial results. */
    scroll?: boolean;
    /** How many photos the view holds now. Ask for this many on the next page. */
    capacity?: number;
    active?: PhotoId | null;
  };
  let {
    label,
    photos,
    wrong,
    answered = new Map(),
    ontoggle,
    describe,
    scroll = false,
    capacity = $bindable(0),
    active = $bindable(null),
  }: Props = $props();

  let grid = $state<HTMLDivElement | null>(null);
  let width = $state(0);
  let height = $state(0);
  let large = $state(false);

  const fit = $derived.by(() => {
    if (!scroll) return fitAll(width, height, photos.length);
    const columns = Math.max(
      3,
      Math.min(10, Math.floor((width + REVIEW_GAP) / (158 + REVIEW_GAP))),
    );
    const tile = Math.floor((width - REVIEW_GAP * (columns - 1)) / columns);
    return { columns, width: tile, height: Math.floor(tile * 0.75) };
  });
  $effect(() => {
    capacity = bestFit(width, height).count;
  });

  const activeIndex = $derived(Math.max(0, active === null ? 0 : photos.indexOf(active)));

  async function focusAt(index: number) {
    const photo = photos[Math.max(0, Math.min(photos.length - 1, index))];
    if (photo === undefined) return;
    active = photo;
    await tick();
    grid?.querySelector<HTMLElement>(`[data-photo="${photo}"]`)?.focus();
  }
  export const focus = () => focusAt(activeIndex);

  function keydown(event: KeyboardEvent) {
    const steps: Record<string, number> = {
      ArrowLeft: -1,
      ArrowRight: 1,
      ArrowUp: -fit.columns,
      ArrowDown: fit.columns,
    };
    const step = steps[event.key];
    const photo = photos[activeIndex];
    if (step !== undefined) {
      const next = activeIndex + step;
      if (next >= 0 && next < photos.length) void focusAt(next);
    } else if (event.key === "Home") void focusAt(0);
    else if (event.key === "End") void focusAt(photos.length - 1);
    else if ((event.key === " " || event.code === "KeyX") && !event.ctrlKey) {
      if (photo !== undefined && !event.repeat) ontoggle(photo);
    } else return;
    event.preventDefault();
  }

  function hold(event: KeyboardEvent, down: boolean) {
    if (event.code === "KeyV" && !event.ctrlKey && !isTyping(event)) large = down;
  }
</script>

<svelte:window
  onkeydown={(event) => hold(event, true)}
  onkeyup={(event) => hold(event, false)}
  onblur={() => (large = false)}
/>

<div class={["view", { scroll }]} bind:clientWidth={width} bind:clientHeight={height}>
  <div
    class="grid"
    bind:this={grid}
    role="toolbar"
    tabindex="-1"
    aria-label={label}
    style:grid-template-columns="repeat({fit.columns}, {fit.width}px)"
    style:grid-auto-rows="{fit.height}px"
    onkeydown={keydown}
  >
    {#each photos as photo, index (photo)}
      <PhotoTile
        {photo}
        whole
        data-photo={photo}
        wrong={wrong.get(photo) ?? null}
        answered={answered.get(photo) ?? null}
        tabindex={index === activeIndex ? 0 : -1}
        aria-pressed={wrong.has(photo) || answered.has(photo)}
        aria-label={[describe(photo, index), wrong.get(photo) ?? answered.get(photo)]
          .filter(Boolean)
          .join(", ")}
        onfocus={() => (active = photo)}
        onclick={() => ontoggle(photo)}
      />
    {/each}
  </div>
</div>

{#if large && photos[activeIndex] !== undefined}
  <div class="large"><img src={pictureUrl("full", photos[activeIndex])} alt="" /></div>
{/if}

<style>
  .view {
    height: 100%;
    overflow: hidden;
  }

  .scroll {
    overflow: auto;
    scrollbar-color: var(--surface-3) transparent;
    scrollbar-width: thin;
  }

  .grid {
    outline: 0;
    display: grid;
    gap: 8px;
    padding: var(--sp-1);
    margin: calc(-1 * var(--sp-1));
  }

  /* Without room at the sides, or it could be scrolled sideways. */
  .scroll .grid {
    margin-inline: 0;
    padding-inline: 0;
  }

  .large {
    position: fixed;
    inset: 0;
    z-index: var(--z-dialog);
    display: grid;
    place-items: center;
    padding: var(--sp-6);
    background: var(--scrim);
  }

  .large img {
    max-width: 100%;
    max-height: calc(100vh - 48px);
    border-radius: var(--r-photo);
    object-fit: contain;
  }
</style>
