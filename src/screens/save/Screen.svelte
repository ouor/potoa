<script lang="ts">
  import { navigation } from "$lib/app/navigation.svelte";
  import { saves } from "$lib/app/saves.svelte";
  import Tabs from "$lib/ui/Tabs.svelte";
  import { onDestroy } from "svelte";
  import History from "./History.svelte";
  import Preview from "./Preview.svelte";
  import Result from "./Result.svelte";
  import Running from "./Running.svelte";

  /** The only screen that changes the user's files (S10). */
  let tab = $state<"save" | "history">("save");

  const ended = $derived(saves.ended);
  const result = $derived(saves.runs?.find((run) => run.id === ended?.run));
  // Coming here from chosen photos or a search starts a new save.
  if (navigation.saveTarget && !saves.job) saves.ended = null;

  // A job that begins shows how far it is, from wherever it was started.
  const working = $derived(saves.job !== null);
  $effect(() => {
    if (working) tab = "save";
  });

  onDestroy(() => {
    if (!saves.job) saves.ended = null;
  });
</script>

<div class="screen">
  <header>
    <h1>사진에 태그 저장</h1>
    <p class="sub">찾은 태그를 사진 파일 안에 적어 두면 다른 프로그램에서도 찾을 수 있어요</p>
  </header>
  <Tabs
    label="사진에 태그 저장"
    tabs={[
      { value: "save", label: "저장하기" },
      { value: "history", label: "저장 기록" },
    ]}
    value={tab}
    onchange={(next) => (tab = next)}
  >
    {#if tab === "history"}
      <History />
    {:else if saves.job}
      <Running job={saves.job} />
    {:else if ended && result}
      <Result
        run={result}
        kind={ended.kind}
        onhistory={() => (tab = "history")}
        onclose={() => (saves.ended = null)}
      />
    {:else}
      <Preview />
    {/if}
  </Tabs>
</div>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  header {
    padding: var(--sp-6) var(--page-x) var(--sp-4);
  }
</style>
