<script lang="ts">
  /** The word between two conditions: `첫째 + 바다 또는 산`. */
  let { joiner }: { joiner: "+" | "또는" } = $props();
</script>

{#if joiner === "+"}
  <span class="plus">
    <span aria-hidden="true">+</span><span class="visually-hidden">그리고</span>
  </span>
{:else}
  <span class="or">또는</span>
{/if}

<style>
  span {
    color: var(--text-2);
  }

  .plus {
    padding: 0 2px;
    font-size: var(--fs-16);
  }

  .or {
    padding: 0 2px;
    font-size: var(--fs-13);
  }
</style>
