<script lang="ts">
  import type { ReviewGroup, ReviewList, ValueId } from "$lib/api";
  import Home from "./Home.svelte";
  import Session from "./Session.svelte";

  let list = $state<ReviewList>("unsure");
  /** The questions being asked one after another: one, or all of a tag's sample. */
  let asked = $state.raw<ReviewGroup[] | null>(null);
  /** The question that gets the focus back in the list. */
  let from = $state<ValueId | null>(null);

  function start(groups: ReviewGroup[]) {
    from = groups[0]?.value ?? null;
    asked = groups;
  }
</script>

{#if asked}
  {#key asked}
    <Session groups={asked} onleave={() => (asked = null)} onnext={start} />
  {/key}
{:else}
  <Home bind:list {from} onstart={start} />
{/if}
