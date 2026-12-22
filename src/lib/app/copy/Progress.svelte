<script lang="ts">
  import { commands, type CopyRun, type Job } from "$lib/api";
  import { leftText, photoCount, count } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import Path from "$lib/ui/Path.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import { onMount } from "svelte";
  import { copies } from "../copies.svelte";
  import { stopWords } from "../copy-words";
  import { attempt, library } from "../library.svelte";

  /** `job` is missing for a moment at the beginning and at the end. */
  let { run, job }: { run: CopyRun; job: Job | null } = $props();

  const stopped = $derived(job?.status === "paused" || job?.status === "interrupted");
  const problem = $derived(stopped && job?.problem ? stopWords(job, job.problem) : null);
  const total = $derived(job?.total ?? run.photos);

  let working = $state(false);
  async function act(action: Promise<unknown>) {
    working = true;
    await action;
    await library.loadJobs();
    working = false;
  }

  let first = $state<HTMLElement | null>(null);
  onMount(() => first?.focus());
</script>

{#if problem}<Notice tone="danger" title={problem.title} text={problem.text} />{/if}
<div class="line" bind:this={first} tabindex="-1">
  {#if job?.status === "queued" || job?.status === "preparing" || !job}
    <span class="sub">준비하고 있어요</span>
  {:else}
    <span>{count(job.done)} / {photoCount(total)}{stopped ? "까지 복사했어요" : ""}</span>
    {#if job.status === "yielding"}
      <span class="sub">파일에 태그를 쓰는 일이 끝나면 이어서 복사해요</span>
    {:else if job.status === "pausing"}
      <span class="sub">하던 사진만 마치고 멈춰요</span>
    {:else if job.status === "running" && typeof job.secondsLeft === "number"}
      <span class="sub">{leftText(job.secondsLeft)}</span>
    {/if}
  {/if}
</div>
<ProgressBar value={job?.done ?? 0} max={total} label="폴더로 복사하는 중" />
<p class="sub folder"><Path path={run.folder} /></p>
<p class="sub">
  {stopped
    ? "끝난 복사본은 남아 있고, 원본은 그대로 있어요"
    : "창을 닫아도 뒤에서 계속 복사해요. 원본은 그대로 있어요"}
</p>

<div class="actions">
  <Button
    variant="ghost"
    disabled={working || !job}
    onclick={() => job && act(attempt(commands.cancelJob(job.id)))}
  >
    그만 복사하기
  </Button>
  {#if stopped && job}
    <Button
      variant="primary"
      disabled={working}
      onclick={() => act(attempt(commands.resumeJob(job.id, "normal")))}
    >
      이어서 복사
    </Button>
  {:else}
    <Button onclick={() => (copies.shown = null)}>창 닫기</Button>
  {/if}
</div>

<style>
  .line {
    display: flex;
    gap: var(--sp-3);
    outline: 0;
  }

  .folder {
    overflow-wrap: anywhere;
  }
</style>
