<script lang="ts">
  import { bringButtons } from "$lib/app/controls.svelte";
  import { commands, type Job } from "$lib/api";
  import { diskFullWords } from "$lib/app/errors";
  import { hintsFor, reasonText } from "$lib/app/save-words";
  import { attempt, library } from "$lib/app/library.svelte";
  import { saves } from "$lib/app/saves.svelte";
  import { count, leftText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";

  let { job }: { job: Job } = $props();
  const full = $derived(job.problem === "diskFull" ? diskFullWords(job.shortage) : null);

  const restores = $derived(job.kind === "restore");
  const stopped = $derived(job.status === "paused" || job.status === "interrupted");
  const total = $derived(job.total ?? 0);
  const left = $derived(Math.max(0, total - job.done));
  const title = $derived.by(() => {
    if (stopped) return restores ? "되돌리기를 멈췄어요" : "태그 쓰기를 멈췄어요";
    if (job.status === "pausing") return "하던 파일만 마치고 멈춰요";
    return restores ? "사진 파일을 쓰기 전으로 되돌리고 있어요" : "파일에 태그를 쓰고 있어요";
  });

  let working = $state(false);
  async function run(action: () => Promise<unknown>) {
    working = true;
    await action();
    await library.loadJobs();
    working = false;
  }
  const kind = $derived(job.kind);
  $effect(() => bringButtons(kind));

  const pause = () => run(() => attempt(commands.pauseJob(job.id)));
  const resume = () => run(() => attempt(commands.resumeJob(job.id, "normal")));
  const end = () => run(() => attempt(commands.cancelJob(job.id)));
  /** Ends the save and takes back what it has written so far. */
  const takeBack = () =>
    run(async () => {
      if ((await attempt(commands.cancelJob(job.id))) === undefined) return;
      await saves.load();
      const newest = saves.runs?.[0];
      if (newest?.canRestore) await saves.restore(newest);
    });
</script>

<section>
  <h2>{title}</h2>
  {#if job.problem}
    <Notice
      tone="danger"
      title={full?.title ?? reasonText(job.problem)}
      text={full?.help ?? hintsFor([{ path: "", code: job.problem }])[0]}
    />
  {/if}
  <ProgressBar value={job.done} max={total} label={title} />
  <div class="line">
    <span>{count(job.done)} / {count(total)}개</span>
    {#if job.status === "running" && typeof job.secondsLeft === "number"}
      <span class="sub">{leftText(job.secondsLeft)}</span>
    {/if}
  </div>
  {#if stopped}
    <p class="sub">
      {count(job.done)}개까지 마쳤어요. 나머지 {count(left)}개는 아직 그대로예요. 모든 사진은
      온전해요
    </p>
    <div class="buttons">
      <Button variant="write" disabled={working} onclick={resume}>
        남은 {count(left)}개 {restores ? "되돌리기" : "이어 쓰기"}
      </Button>
      {#if !restores && job.done > 0}
        <Button disabled={working} onclick={takeBack}>쓴 것 되돌리기</Button>
      {/if}
      <Button variant="ghost" disabled={working} onclick={end}>
        {restores ? "여기까지만 되돌리기" : "여기까지만 쓰기"}
      </Button>
    </div>
  {:else}
    <p class="sub">
      {restores
        ? "앱이 적은 태그만 쓰기 전으로 돌려요. 앱 안의 태그는 그대로예요"
        : "한 파일씩 쓰고 확인해요. 중간에 멈춰도 사진은 망가지지 않아요"}
    </p>
    <div class="buttons">
      <Button disabled={working || job.status === "pausing"} onclick={pause}>멈추기</Button>
    </div>
  {/if}
</section>

<style>
  section {
    display: grid;
    gap: var(--sp-5);
    max-width: 760px;
    padding: var(--sp-6) var(--page-x);
  }

  .line {
    display: flex;
    justify-content: space-between;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
</style>
