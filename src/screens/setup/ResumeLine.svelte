<script lang="ts">
  import { setup, stepIndex, STEPS } from "$lib/app/setup.svelte";
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";

  /** Above the photos after "나중에 하고 사진 보기". */
  const at = $derived(setup.reached ? stepIndex(setup.reached) : -1);
</script>

{#if at >= 0}
  <div class="line">
    <Notice title="정리를 이어서 할까요? {at + 1}단계 {STEPS[at]?.name}">
      {#snippet actions()}
        <Button size="s" onclick={() => setup.resume()}>이어서 하기</Button>
      {/snippet}
    </Notice>
  </div>
{/if}

<style>
  .line {
    padding: var(--sp-3) var(--page-x) 0;
  }
</style>
