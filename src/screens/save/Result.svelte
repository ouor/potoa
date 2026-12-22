<script lang="ts">
  import FilePen from "@lucide/svelte/icons/file-pen";
  import type { SaveRun } from "$lib/api";
  import { saves } from "$lib/app/saves.svelte";
  import {
    failedFiles,
    hintsFor,
    notReached,
    restoreResult,
    saveResult,
    worthRetrying,
  } from "$lib/app/save-words";
  import { count } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import FileList from "$lib/ui/FileList.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import { onMount } from "svelte";

  type Props = {
    run: SaveRun;
    kind: "save" | "restore";
    onhistory: () => void;
    /** Back to choosing what to save. */
    onclose: () => void;
  };
  let { run, kind, onhistory, onclose }: Props = $props();

  const saved = $derived(kind === "save");
  const words = $derived(saved ? saveResult(run) : restoreResult(run));
  const failed = $derived(saved ? failedFiles(run) : []);
  const left = $derived(saved ? notReached(run) : 0);
  const again = $derived(saved ? worthRetrying(run) : 0);

  let heading = $state<HTMLElement | null>(null);
  onMount(() => heading?.focus());
</script>

<section>
  <div>
    <h2 bind:this={heading} tabindex="-1">{words.title}</h2>
    <p class="sub">{words.text}</p>
  </div>

  {#if failed.length > 0}
    <div>
      <FileList files={failed} title="저장하지 못한 파일" />
    </div>
    <ul class="meta">
      {#each hintsFor(failed) as hint (hint)}<li>{hint}</li>{/each}
    </ul>
  {/if}

  {#if saved && run.longDescriptions > 0}
    <p class="sub">
      {count(run.longDescriptions)}개는 설명이 길어서, 일부 프로그램에서는 새 설명이 보이지 않을 수
      있어요. 태그는 모두 적었어요
    </p>
  {/if}

  {#if !saved && run.restoreSkipped.length > 0}
    <div>
      <p>{count(run.restoreSkipped.length)}개는 저장한 뒤에 바뀌어서 그대로 뒀어요</p>
      <FileList files={run.restoreSkipped} title="그대로 둔 파일" />
    </div>
  {/if}
  {#if !saved && run.restoreWaiting > 0}
    <Notice
      tone="unsure"
      title="{count(run.restoreWaiting)}개는 아직 되돌리지 못했어요"
      text="드라이브를 연결하면 이어서 되돌릴 수 있어요"
    >
      {#snippet actions()}
        <Button size="s" onclick={() => saves.restore(run)}>남은 파일 되돌리기</Button>
      {/snippet}
    </Notice>
  {/if}

  <div class="buttons">
    {#if again > 0}
      <Button variant="write" icon={FilePen} onclick={() => saves.retry(run)}>
        {left > 0 ? `남은 ${count(again)}개 저장` : "실패한 파일만 다시 저장"}
      </Button>
    {/if}
    <Button
      variant={saved && failed.length > 0 && again === 0 ? "primary" : "secondary"}
      onclick={onhistory}
    >
      저장 기록 보기
    </Button>
    <Button variant="ghost" onclick={onclose}>새로 저장하기</Button>
  </div>
  {#if saved && run.canRestore}
    <p class="meta">저장 기록에서 이 파일들을 저장 전으로 되돌릴 수 있어요</p>
  {/if}
</section>

<style>
  section {
    display: grid;
    gap: var(--sp-5);
    max-width: 820px;
    padding: var(--sp-6) var(--page-x);
  }

  h2 {
    outline: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
</style>
