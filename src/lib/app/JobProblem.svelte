<script lang="ts">
  import { commands, type ErrorCode, type Job, type ResumeMode } from "$lib/api";
  import { photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import { diskFullWords, ERROR_WORDS } from "./errors";
  import { attempt, library } from "./library.svelte";
  import { navigation } from "./navigation.svelte";
  import { setup } from "./setup.svelte";

  /** Why the app paused a job by itself, and what can be done (DESIGN chapter 7). */
  let { job, problem }: { job: Job; problem: ErrorCode } = $props();

  const words = $derived(
    problem === "diskFull" ? diskFullWords(job.shortage) : ERROR_WORDS[problem],
  );
  const text = $derived(
    job.done > 0 &&
      !["diskFull", "gpuUnavailable", "modelMissing", "questionTooLong"].includes(problem)
      ? `끝난 ${photoCount(job.done)}은 저장돼 있고 원본 사진은 그대로예요`
      : words.help,
  );

  function openTag() {
    navigation.tag = job.problemTag ?? null;
    navigation.open("tags");
  }

  async function resume(mode: ResumeMode) {
    await attempt(commands.resumeJob(job.id, mode));
    await library.loadJobs();
  }
</script>

<Notice tone="danger" title={words.title} {text}>
  {#snippet actions()}
    {#if problem === "modelMissing"}
      <Button size="s" onclick={() => setup.openModels()}>분석 프로그램 받기</Button>
    {:else if problem === "gpuUnavailable"}
      <Button size="s" onclick={() => resume("withoutGpu")}>느리게 계속</Button>
    {:else}
      {#if problem === "questionTooLong"}
        <Button size="s" onclick={openTag}>태그 고치기</Button>
      {/if}
      <Button size="s" onclick={() => resume("normal")}>다시 시도</Button>
      {#if problem === "gpuOutOfMemory"}
        <Button size="s" onclick={() => resume("withoutGpu")}>그래픽카드 없이 느리게 계속</Button>
      {/if}
    {/if}
  {/snippet}
</Notice>
