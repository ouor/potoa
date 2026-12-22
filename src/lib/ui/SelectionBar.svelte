<script lang="ts">
  import { photoCount } from "$lib/text";
  import type { Snippet } from "svelte";
  import Button from "./Button.svelte";

  /** Floats at the bottom of its container while something is chosen; `what` when not photos. */
  type Props = { count: number; onclear: () => void; children: Snippet; what?: string };
  let { count, onclear, children, what }: Props = $props();
</script>

<div data-bottom-bar class="selection" role="toolbar" aria-label="고른 것으로 할 일">
  <b>{what ?? photoCount(count)} 선택</b>
  <Button size="s" variant="ghost" onclick={onclear}>선택 해제</Button>
  <div class="actions">{@render children()}</div>
</div>

<style>
  .selection {
    position: absolute;
    right: var(--grid-end, var(--page-x));
    bottom: var(--sp-4);
    left: var(--page-x);
    z-index: var(--z-sticky);
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: 10px var(--sp-3) 10px var(--sp-5);
    border-radius: var(--r-l);
    background: var(--raised);
    box-shadow: var(--shadow-2);
    animation: menu-in var(--t-base) var(--ease);
  }

  b {
    white-space: nowrap;
  }

  .actions {
    display: flex;
    gap: var(--sp-2);
    margin-left: auto;
  }
</style>
