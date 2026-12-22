<script lang="ts">
  import FilePen from "@lucide/svelte/icons/file-pen";
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import type { SaveRun } from "$lib/api";
  import { errorWords } from "$lib/app/errors";
  import { failedFiles, leftAsIs, notReached, waitingFor } from "$lib/app/save-words";
  import { saves } from "$lib/app/saves.svelte";
  import { count, momentText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import FileList from "$lib/ui/FileList.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import { onMount } from "svelte";

  let asks = $state.raw<SaveRun | null>(null);
  onMount(() => void saves.load());

  function facts(run: SaveRun): string {
    const { humanOnly, includePeople, googleDescription } = run.options;
    return [
      saves.targetText(run),
      humanOnly && "내가 확인한 태그만",
      includePeople && "사람 이름 포함",
      googleDescription && "Google 포토용 설명 포함",
    ]
      .filter(Boolean)
      .join(", ");
  }

  function restore() {
    const run = asks;
    asks = null;
    if (run) void saves.restore(run);
  }
</script>

{#snippet entry(run: SaveRun)}
  {const leftHere = $derived(leftAsIs(run.restoreSkipped))}
  {const failed = $derived(failedFiles(run))}
  {const left = $derived(run.status === "done" ? notReached(run) : 0)}
  <li>
    <div class="what">
      <b>{momentText(run.startedAt)}</b>
      <p class="sub">파일 {count(run.saved)}개, {facts(run)}</p>
      {#if failed.length > 0 && run.status === "done"}
        <p class="unsure">
          {count(failed.length)}개에는 쓰지 못했어요
          <FileList files={failed} title="쓰지 못한 파일" first={0} />
        </p>
      {/if}
      {#if left > 0}<p class="unsure">{count(left)}개는 쓰기 전에 멈췄어요</p>{/if}
      {#if run.retryable > 0}
        <LinkButton onclick={() => saves.retry(run)}>
          {left > 0 ? `남은 ${count(run.retryable)}개에 쓰기` : "못 쓴 파일만 다시 쓰기"}
        </LinkButton>
      {/if}
      {#if run.restoreSkipped.length > 0}
        <p class="unsure">
          {#each leftHere as line (line)}{line}<br />{/each}
          <FileList files={run.restoreSkipped} title="그대로 둔 파일" first={0} />
        </p>
      {/if}
      {#if run.status === "restored" && run.restoreWaiting > 0}
        <p class="unsure">
          {count(run.restoreWaiting)}개는 아직 되돌리지 못했어요<br />
          {#each waitingFor(run.restoreBlocked) as line (line)}{line}<br />{/each}
          <FileList files={run.restoreBlocked} title="아직 되돌리지 못한 파일" first={0} />
        </p>
      {/if}
    </div>
    {#if run.canRestore}
      <Button variant="write" icon={Undo2} onclick={() => (asks = run)}>
        쓰기 전으로 되돌리기
      </Button>
    {:else if run.status === "restored"}
      {#if run.restoreWaiting > 0}
        <Button onclick={() => saves.restore(run)}>남은 파일 되돌리기</Button>
      {:else}
        <span class="meta state">
          <Undo2 size={16} strokeWidth={1.75} />{run.restoredAt
            ? `${momentText(run.restoredAt)}에 되돌림`
            : "되돌림"}
        </span>
      {/if}
    {:else if run.status === "running" || run.status === "restoring"}
      <span class="meta">{run.status === "running" ? "쓰는 중" : "되돌리는 중"}</span>
    {:else if run.saved > 0}
      <span class="meta">위 기록을 먼저 되돌려야 해요</span>
    {/if}
  </li>
{/snippet}

<div class="page">
  {#if saves.error}
    <EmptyState
      icon={FilePen}
      title="쓴 기록을 불러오지 못했어요"
      text={errorWords(saves.error).help}
    >
      {#snippet actions()}<Button onclick={() => saves.load()}>다시 시도</Button>{/snippet}
    </EmptyState>
  {:else if saves.runs?.length === 0}
    <EmptyState
      icon={FilePen}
      title="아직 파일에 태그를 쓴 적이 없어요"
      text="파일에 태그를 쓰면 여기에 남고, 쓰기 전으로 되돌릴 수 있어요"
    />
  {:else if saves.runs}
    <p class="sub">
      되돌리면 파일에 적은 태그만 쓰기 전으로 돌아가요. 앱 안의 태그와 이름은 그대로예요
    </p>
    <ul>
      {#each saves.runs as run (run.id)}{@render entry(run)}{/each}
    </ul>
  {/if}
</div>

<ConfirmDialog
  open={asks !== null}
  oncancel={() => (asks = null)}
  onconfirm={restore}
  title="파일 {count(asks?.saved ?? 0)}개를 쓰기 전으로 되돌릴까요?"
  text="앱 안의 태그는 그대로예요. 태그를 쓴 뒤에 다른 프로그램이 바꾼 파일은 건드리지 않고 목록으로 알려 드려요"
  confirm="쓰기 전으로 되돌리기"
  variant="write"
/>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    max-width: 868px;
    min-height: 100%;
    padding: var(--sp-6) var(--page-x);
  }

  .page > :global(.empty) {
    flex: 1;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--sp-6);
    min-height: 76px;
    padding: var(--sp-4) 0;
    border-bottom: 1px solid var(--line);
  }

  .what {
    flex: 1;
    min-width: 0;
  }

  .unsure {
    color: var(--unsure);
  }

  .state {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
</style>
