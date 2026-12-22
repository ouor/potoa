<script lang="ts">
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { commands } from "$lib/api";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import { josa } from "$lib/text";
  import { attempt } from "./library.svelte";
  import { APP_NAME } from "./name";

  /**
   * Instead of the whole app: a newer version made the library, and no command works.
   * Going back to a backup or starting anew would lose something, so neither is offered.
   */
  let version = $state("");
  void commands.getAppVersion().then((text) => (version = text));
</script>

<main>
  <EmptyState
    icon={RefreshCw}
    title="더 새 버전의 {josa(APP_NAME, '으로/로')} 만든 사진첩이에요"
    text="{josa(
      APP_NAME,
      '을/를',
    )} 최신 버전으로 업데이트하면 다시 열 수 있어요. 사진 파일과 사진첩은 그대로 있어요"
  >
    {#snippet actions()}
      <Button variant="primary" onclick={() => attempt(commands.quit())}>종료</Button>
    {/snippet}
    {#snippet note()}{#if version}지금 버전 {version}{/if}{/snippet}
  </EmptyState>
</main>

<style>
  main {
    display: grid;
    place-items: center;
    height: 100%;
  }
</style>
