<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  let { children, ...rest }: HTMLButtonAttributes & { children: Snippet } = $props();
</script>

<!-- A button inside a line of text. -->
<button type="button" {...rest}>{@render children()}</button>

<style>
  button {
    padding: 0;
    border: 0;
    border-radius: 2px;
    background: none;
    color: var(--accent);
    font-weight: var(--fw-medium);
    text-align: start;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  button:hover {
    color: var(--accent-hover);
    text-decoration-thickness: 2px;
  }
</style>
