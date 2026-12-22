<script lang="ts">
  import type { Snippet } from "svelte";
  let { children }: { children: Snippet } = $props();
</script>

<kbd>{@render children()}</kbd>

<style>
  kbd {
    display: inline-block;
    min-width: 20px;
    padding: 0 5px;
    border: 1px solid currentColor;
    border-radius: 4px;
    font: var(--fw-normal) var(--fs-12) / 18px var(--font);
    text-align: center;
    opacity: 0.85;
  }
</style>
