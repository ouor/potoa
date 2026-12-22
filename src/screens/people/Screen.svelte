<script lang="ts">
  import type { Group } from "$lib/api";
  import GroupScreen from "./Group.svelte";
  import Overview from "./Overview.svelte";

  let group = $state.raw<Group | null>(null);
  /** The group that was open last gets the focus back in the overview. */
  let from = $state.raw<Group | null>(null);
</script>

{#if group}
  {#key group}
    <GroupScreen
      {group}
      onleave={() => {
        from = group;
        group = null;
      }}
      onopen={(next) => (group = next)}
    />
  {/key}
{:else}
  <Overview {from} onopen={(next) => (group = next)} />
{/if}
