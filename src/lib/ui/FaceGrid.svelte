<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import { pictureUrl, type FaceId } from "$lib/api";
  import { createVirtualizer } from "@tanstack/svelte-virtual";
  import { tick, untrack } from "svelte";

  /** Square faces of one size to choose from. A press chooses, two presses open the photo. */
  type Props = {
    label: string;
    faces: FaceId[];
    describe: (index: number) => string;
    selected?: ReadonlySet<FaceId>;
    onopen: (index: number) => void;
    /** Room for a bar over the end. */
    inset?: number;
  };
  let {
    label,
    faces,
    describe,
    selected = $bindable(new Set()),
    onopen,
    inset = 0,
  }: Props = $props();

  const GAP = 8;
  const NARROWEST = 124;

  let viewport = $state<HTMLDivElement | null>(null);
  let width = $state(0);
  /** With the scrollbar and without, so that the faces end where everything else does. */
  let [outer, inner] = $state([0, 0]);
  let active = $state(0);
  let anchor = 0;

  const columns = $derived(Math.max(1, Math.floor((width + GAP) / (NARROWEST + GAP))));
  const size = $derived(Math.floor((width - GAP * (columns - 1)) / columns));
  const rows = $derived(Math.ceil(faces.length / columns));
  const current = $derived(Math.min(active, faces.length - 1));

  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => viewport,
    estimateSize: () => 0,
    overscan: 3,
  });
  $effect(() => {
    const [count, row] = [rows, size + GAP];
    if (width === 0) return;
    untrack(() => {
      $virtualizer.setOptions({ count, estimateSize: () => row });
      $virtualizer.measure();
    });
  });

  export async function focusFace(face: FaceId | undefined) {
    const index = face === undefined ? -1 : faces.indexOf(face);
    if (index >= 0) await focusAt(index);
  }

  async function focusAt(index: number) {
    active = Math.max(0, Math.min(faces.length - 1, index));
    if (viewport) {
      const top = Math.floor(active / columns) * (size + GAP);
      const bottom = top + size + GAP * 2 + inset - viewport.clientHeight;
      if (viewport.scrollTop > top) viewport.scrollTop = top;
      else if (viewport.scrollTop < bottom) viewport.scrollTop = bottom;
    }
    await tick();
    await tick();
    viewport?.querySelector<HTMLElement>(`[data-face="${faces[active]}"]`)?.focus({
      preventScroll: true,
    });
  }

  function toggle(index: number) {
    const face = faces[index];
    if (face === undefined) return;
    const next = new Set(selected);
    if (!next.delete(face)) next.add(face);
    selected = next;
    anchor = index;
  }
  function extendTo(index: number) {
    const range = faces.slice(Math.min(anchor, index), Math.max(anchor, index) + 1);
    selected = new Set([...selected, ...range]);
  }

  function keydown(event: KeyboardEvent) {
    const page = columns * Math.max(1, Math.floor((viewport?.clientHeight ?? 0) / (size + GAP)));
    const steps: Record<string, number> = {
      ArrowLeft: -1,
      ArrowRight: 1,
      ArrowUp: -columns,
      ArrowDown: columns,
      PageUp: -page,
      PageDown: page,
      Home: -faces.length,
      End: faces.length,
    };
    const step = steps[event.key];
    if (step !== undefined) {
      const sideways = event.key.startsWith("Arrow");
      const target = current + step;
      if (!sideways || (target >= 0 && target < faces.length)) {
        const index = Math.max(0, Math.min(faces.length - 1, target));
        if (event.shiftKey) extendTo(index);
        void focusAt(index);
      }
    } else if (event.key === " ") toggle(current);
    else if (event.key === "Enter") onopen(current);
    else if (event.ctrlKey && event.code === "KeyA") selected = new Set(faces);
    else return;
    event.preventDefault();
  }
</script>

<!-- The keys move between the faces inside, which have the focus themselves. -->
<div
  class="viewport"
  bind:this={viewport}
  bind:offsetWidth={outer}
  bind:clientWidth={inner}
  style:--bar="{outer - inner}px"
  onkeydown={keydown}
  role="grid"
  tabindex="-1"
  aria-label={label}
  aria-multiselectable="true"
  aria-rowcount={rows}
>
  <div
    class="content"
    bind:clientWidth={width}
    style:height="{rows * (size + GAP) + inset + 24}px"
    role="presentation"
  >
    {#each $virtualizer.getVirtualItems() as row (row.index)}
      <div class="row" role="row" aria-rowindex={row.index + 1} style:top="{row.start}px">
        {#each faces.slice(row.index * columns, (row.index + 1) * columns) as face, i (face)}
          {const index = $derived(row.index * columns + i)}
          <div role="gridcell" aria-selected={selected.has(face)}>
            <button
              type="button"
              class={{ selected: selected.has(face) }}
              data-face={face}
              tabindex={index === current ? 0 : -1}
              aria-label={describe(index)}
              style:width="{size}px"
              style:height="{size}px"
              onclick={(event) => {
                active = index;
                if (event.shiftKey) extendTo(index);
                else toggle(index);
              }}
              ondblclick={() => onopen(index)}
              onfocus={() => (active = index)}
            >
              <img src={pictureUrl("face", face)} alt="" decoding="async" draggable="false" />
              <span class="pick"><Check size={15} strokeWidth={3} /></span>
            </button>
          </div>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .viewport {
    height: 100%;
    overflow: auto;
    padding: 4px calc(var(--page-x) - var(--bar)) 0 var(--page-x);
    outline: 0;
    scrollbar-gutter: stable;
  }

  .content {
    position: relative;
  }

  .row {
    position: absolute;
    left: 0;
    display: flex;
    gap: 8px;
  }

  button {
    position: relative;
    display: block;
    padding: 0;
    border: 0;
    border-radius: var(--r-m);
    background: var(--surface-2);
  }

  button:focus-visible {
    z-index: 2;
    outline-width: 3px;
    outline-offset: 1px;
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    object-fit: cover;
  }

  .selected::after {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 4px var(--accent);
    content: "";
  }

  .pick {
    position: absolute;
    top: 6px;
    left: 6px;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 1.5px solid var(--line-strong);
    border-radius: 50%;
    background: var(--raised);
    color: transparent;
  }

  .selected .pick {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
