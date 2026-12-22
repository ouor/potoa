<script lang="ts">
  import { Progress } from "bits-ui";
  /** Only when the whole amount is known; otherwise say it with words. */
  let { value, max, label }: { value: number; max: number; label: string } = $props();
</script>

<Progress.Root {value} {max} aria-label={label} class="progress-bar">
  <span style:width="{max > 0 ? Math.min(100, (value / max) * 100) : 0}%"></span>
</Progress.Root>

<style>
  :global(.progress-bar) {
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: var(--surface-3);
  }

  span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
</style>
