<script lang="ts">
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import type { CopyRun } from "$lib/api";
  import { photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import FileList from "$lib/ui/FileList.svelte";
  import Path from "$lib/ui/Path.svelte";
  import { onMount } from "svelte";
  import { copies } from "../copies.svelte";
  import { copyHints, copyReason, copyResult, notCopied, uncopied } from "../copy-words";

  let { run }: { run: CopyRun } = $props();
  const words = $derived(copyResult(run));
  const failed = $derived(uncopied(run));
  const left = $derived(notCopied(run));

  let working = $state(false);
  async function retry() {
    working = true;
    await copies.retry(run);
    working = false;
  }

  let first = $state<HTMLElement | null>(null);
  onMount(() => first?.focus());
</script>

<!-- The result is read out with the focus: the title alone changed before it. -->
<div
  class="where"
  bind:this={first}
  tabindex="-1"
  role="group"
  aria-label="{words.title}. {words.text}"
>
  <span class="sub">{run.copied > 0 ? "복사한 폴더" : "복사할 폴더"}</span>
  <p><Path path={run.folder} /></p>
</div>
{#if words.text}<p>{words.text}</p>{/if}
{#if failed.length > 0}
  <div>
    <FileList
      files={failed}
      title="복사하지 못한 사진"
      first={3}
      reason={({ code }) => copyReason(code)}
      hints={copyHints}
    />
  </div>
  <ul class="meta">
    {#each copyHints(failed) as hint (hint)}<li>{hint}</li>{/each}
  </ul>
{/if}
{#if run.copied > 0}
  <p>폴더를 열어 사진을 메신저 창으로 끌어 놓으면 보낼 수 있어요</p>
{/if}
<p class="sub">원본은 그대로 있어요</p>

<div class="actions">
  <Button variant="ghost" onclick={() => (copies.shown = null)}>닫기</Button>
  {#if run.retryable > 0}
    <Button disabled={working} onclick={retry}>
      {left > 0 ? `남은 ${photoCount(run.retryable)} 복사` : "못 한 사진만 다시 복사"}
    </Button>
  {/if}
  <Button variant="primary" icon={FolderOpen} onclick={() => copies.openFolder(run)}>
    폴더 열기
  </Button>
</div>

<style>
  .where {
    outline: 0;
  }

  .where p {
    overflow-wrap: anywhere;
  }

  ul {
    padding-left: var(--sp-5);
  }
</style>
