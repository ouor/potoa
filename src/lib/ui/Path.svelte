<script lang="ts">
  /** All of a path. Lines end after a folder, and inside a name only where it fills a line. */
  let { path }: { path: string } = $props();
  const names = $derived(path.split(/(?<=\\)/));
</script>

{#each names as name, i (i)}<span>{name}</span>{/each}

<style>
  span {
    display: inline-block;
    max-width: 100%;
    overflow-wrap: anywhere;
  }
</style>
