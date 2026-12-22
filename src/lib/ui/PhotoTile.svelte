<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import CircleHelp from "@lucide/svelte/icons/circle-question-mark";
  import FileX from "@lucide/svelte/icons/file-x";
  import X from "@lucide/svelte/icons/x";
  import { pictureUrl, type PhotoId } from "$lib/api";
  import { onDestroy, type Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Props = HTMLButtonAttributes & {
    photo: PhotoId;
    /** The whole photo inside the tile instead of filling it. */
    whole?: boolean;
    /** The mark of an unsure photo: "애매" or "모르겠음". */
    unsure?: string | null;
    confirmed?: boolean;
    posted?: boolean;
    /** Set while several photos can be chosen. */
    selected?: boolean | null;
    /** Marked as wrong, with the right value or "보류". */
    wrong?: string | null;
    /** The value the user gave a photo the AI was unsure about. `wrong` wins over it. */
    answered?: string | null;
    /** Buttons over the photo while it has the pointer or the focus. */
    answers?: Snippet;
  };
  let {
    photo,
    whole = false,
    unsure = null,
    confirmed = false,
    posted = false,
    selected = null,
    wrong = null,
    answered = null,
    answers,
    ...rest
  }: Props = $props();

  /**
   * Rust sends a picture away when many others were asked for after it. A tile that is
   * still there a moment later asks again.
   */
  const TRIES = 3;
  const PAUSE_MS = 400;
  let failures = $state<{ photo: PhotoId; times: number } | null>(null);
  const failed = $derived(failures?.photo === photo ? failures.times : 0);
  let pause: ReturnType<typeof setTimeout> | undefined;
  function fail() {
    const now = { photo, times: failed + 1 };
    clearTimeout(pause);
    pause = setTimeout(() => (failures = now), now.times < TRIES ? PAUSE_MS : 0);
  }
  onDestroy(() => clearTimeout(pause));

  let tile = $state<HTMLDivElement | null>(null);
  /** The buttons are made only for the photo that needs them, and stay while a menu is open. */
  let near = $state(false);
  const leave = () => {
    if (!tile?.querySelector("[data-state=open]")) near = false;
  };
</script>

<div
  bind:this={tile}
  class={["tile", { whole, unsure, selected, wrong, answered, asks: answers }]}
  onpointerenter={() => (near = true)}
  onpointerleave={leave}
  onfocusin={() => (near = true)}
  onfocusout={leave}
  role="presentation"
>
  <button type="button" {...rest}>
    {#if failed === TRIES}
      <span class="missing"><FileX size={24} strokeWidth={1.75} /></span>
    {:else}
      <img
        src="{pictureUrl('tile', photo)}{failed ? `?again=${failed}` : ''}"
        alt=""
        decoding="async"
        draggable="false"
        onerror={fail}
      />
    {/if}
    {#if wrong}
      <span class="dim"></span>
      <span class="cross"><X size={16} strokeWidth={2.5} /></span>
      <span class="mark">{wrong}</span>
    {:else if answered}
      <span class="mark">{answered}</span>
      <span class="mine"><Check size={13} strokeWidth={3} /></span>
    {:else if unsure}
      <span class="mark guess"><CircleHelp size={14} strokeWidth={1.75} />{unsure}</span>
    {:else if confirmed}
      <span class="mine"><Check size={13} strokeWidth={3} /></span>
    {/if}
    {#if posted}<span class="mark post">게시일</span>{/if}
    {#if selected !== null}
      <span class="pick"><Check size={15} strokeWidth={3} /></span>
    {/if}
  </button>
  {#if answers && near}<div class="answers">{@render answers()}</div>{/if}
</div>

<style>
  .tile {
    position: relative;
    width: 100%;
    height: 100%;
  }

  button {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--r-photo);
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

  .whole button {
    background: var(--surface-1);
  }

  .whole img {
    object-fit: contain;
  }

  .missing {
    display: grid;
    place-items: center;
    height: 100%;
    color: var(--text-3);
  }

  button::after {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    content: "";
    pointer-events: none;
  }

  button:hover::after {
    background: rgb(0 0 0 / 0.06);
  }

  .unsure button::after {
    border: 2px dashed var(--unsure);
    box-shadow: inset 0 0 0 2px var(--raised);
  }

  .selected button::after {
    box-shadow: inset 0 0 0 4px var(--accent);
  }

  .answered button::after {
    border: 3px solid var(--accent);
  }

  .wrong button::after {
    border: 3px solid var(--danger);
  }

  /* Never text on the photo itself, always on its own ground. */
  .mark {
    position: absolute;
    bottom: 6px;
    left: 6px;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    height: 22px;
    padding: 0 7px;
    border-radius: 4px;
    background: var(--raised);
    color: var(--text);
    font-size: var(--fs-12);
    font-weight: var(--fw-medium);
    line-height: 1;
    white-space: nowrap;
  }

  .guess {
    padding-left: 5px;
    color: var(--unsure);
  }

  .post {
    top: 6px;
    right: 6px;
    bottom: auto;
    left: auto;
  }

  .mine,
  .cross,
  .pick {
    position: absolute;
    z-index: 1;
    display: grid;
    place-items: center;
    border-radius: 50%;
  }

  .mine {
    right: 6px;
    bottom: 6px;
    width: 20px;
    height: 20px;
    background: var(--raised);
    color: var(--accent);
  }

  .cross {
    top: 6px;
    right: 6px;
    width: 26px;
    height: 26px;
    background: var(--danger);
    color: var(--on-danger);
  }

  .dim {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--photo-dim);
  }

  .pick {
    top: 6px;
    left: 6px;
    width: 24px;
    height: 24px;
    border: 1.5px solid var(--line-strong);
    background: var(--raised);
    color: transparent;
  }

  .selected .pick {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }

  .answers {
    position: absolute;
    right: 6px;
    bottom: 6px;
    left: 6px;
    z-index: 3;
    display: flex;
    gap: var(--sp-1);
    opacity: 0;
  }

  .asks:is(:hover, :focus-within, :has([data-state="open"])) .answers {
    opacity: 1;
  }

  .asks:is(:hover, :focus-within):has(.answers :global(button)) .guess {
    visibility: hidden;
  }

  .answers :global(button) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-1);
    flex: 1;
    min-width: 0;
    height: 30px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--r-s);
    background: var(--raised);
    box-shadow: var(--shadow-1);
    font-size: var(--fs-13);
    font-weight: var(--fw-medium);
    white-space: nowrap;
  }

  .answers :global(button:hover) {
    background: var(--surface-2);
  }
</style>
