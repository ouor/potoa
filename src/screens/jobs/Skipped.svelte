<script lang="ts">
  import { commands, type JobKind } from "$lib/api";
  import { startFullRun } from "$lib/app/full-run";
  import { attempt, library } from "$lib/app/library.svelte";
  import { trial } from "$lib/app/trial.svelte";
  import { photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Notice from "$lib/ui/Notice.svelte";

  /** Photos whose files could not be read when finished jobs came to them. */
  const WHEN: Partial<Record<JobKind, string>> = {
    trial: "시험할 때",
    tags: "태그를 분석할 때",
    faces: "얼굴을 찾을 때",
  };
  const skipped = $derived(library.jobs?.skipped ?? []);

  let working = $state(false);
  async function again(kind: JobKind) {
    working = true;
    if (kind === "trial") await trial.start(null);
    else if (kind === "faces") {
      await attempt(commands.startFaces());
      await library.loadJobs();
    } else await startFullRun();
    working = false;
  }
</script>

{#each skipped as { kind, photos } (kind)}
  {#if WHEN[kind]}
    <Notice
      tone="unsure"
      title="{WHEN[kind]} {photoCount(photos)}은 파일을 열지 못해 건너뛰었어요"
      text="옮겼거나, 다른 프로그램이 쓰고 있거나, 드라이브가 빠졌을 수 있어요. 확인한 뒤 다시 해 보세요"
    >
      {#snippet actions()}
        <Button size="s" disabled={working} onclick={() => again(kind)}>다시 하기</Button>
      {/snippet}
    </Notice>
  {/if}
{/each}
