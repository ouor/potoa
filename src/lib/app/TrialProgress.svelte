<script lang="ts">
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import { commands, pictureUrl, type PhotoId, type TagId } from "$lib/api";
  import { count, leftText, photoCount, takesText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import type { Snippet } from "svelte";
  import JobProblem from "./JobProblem.svelte";
  import { bringButtons } from "./controls.svelte";
  import { attempt, library } from "./library.svelte";
  import { trial } from "./trial.svelte";

  type Props = {
    /** The tag that is tried, or `null` for the built-in ones. */
    tag?: TagId | null;
    /** Beside the pause button. */
    actions?: Snippet;
  };
  let { tag = null, actions }: Props = $props();

  /** Asking for the photos that are done costs a query, so not at every step. */
  const PAUSE = 2_000;
  const SHOWN = 8;

  const job = $derived(trial.job);
  const done = $derived(job?.done ?? 0);
  const asked = $derived(tag ?? library.tags.find((each) => each.builtin === "kind")?.id);

  let recent = $state.raw<PhotoId[]>([]);
  const seen = new Set<PhotoId>();
  let last = 0;
  $effect(() => {
    if (done === 0 || asked === undefined || Date.now() - last < PAUSE) return;
    last = Date.now();
    void commands.getTrialResult(asked).then((answer) => {
      if (answer.status === "error") return;
      const finished = answer.data.photos.filter((photo) => photo.state !== "notAnalyzed");
      const fresh = finished.map(({ photo }) => photo).filter((photo) => !seen.has(photo));
      fresh.forEach((photo) => seen.add(photo));
      recent = [...fresh.reverse(), ...recent].slice(0, SHOWN);
    });
  });

  $effect(() => bringButtons("trial"));

  /** Fewer photos than the button said, for a tag that looks at ordinary photos only. */
  const leavesOut = $derived(
    typeof job?.total === "number" &&
      job.total < trial.size &&
      library.tags.find(({ id }) => id === tag)?.scope === "ordinaryPhotos",
  );

  /** From the 20th photo on, at the speed of this PC (RUN-13). */
  const left = $derived(job?.secondsLeft ?? null);
  const hasMore = $derived((library.summary?.photos ?? 0) > trial.size);
  const all = $derived(left === null ? null : (trial.overview?.seconds ?? null));

  const words = $derived.by(() => {
    switch (job?.status) {
      case "queued":
      case "preparing":
      case "yielding":
        return "분석을 준비하고 있어요";
      case "pausing":
        return "하던 사진만 마치고 멈춰요";
      case "interrupted":
      case "paused":
        return job.problem ? "멈췄어요" : "일시정지했어요";
      default:
        return null;
    }
  });
</script>

{#if job}
  <div class="progress">
    <div class="line">
      <b>{count(job.done)} / {photoCount(job.total ?? trial.size)}</b>
      {#if words}<span class="sub">{words}</span>{/if}
      {#if left !== null && !words}<span class="sub end">{leftText(left)}</span>{/if}
    </div>
    <ProgressBar value={job.done} max={job.total ?? trial.size} label="시험" />
    {#if leavesOut}
      <p class="sub">{photoCount(trial.size)} 가운데 스크린샷과 문서는 빼고 시험해요</p>
    {/if}
    {#if tag === null && hasMore}
      <p class="sub">
        {#if all === null}
          곧 걸리는 시간을 알려드려요
        {:else}
          모든 사진을 분석하면 <b>{takesText(all)}</b>
        {/if}
      </p>
    {/if}
  </div>
  {#if job.problem}<JobProblem {job} problem={job.problem} />{/if}
  {#if recent.length > 0}
    <div>
      <div class="photos">
        {#each recent as photo (photo)}<img src={pictureUrl("tile", photo)} alt="" />{/each}
      </div>
      <p class="meta">방금 끝난 사진</p>
    </div>
  {/if}
  <div class="line">
    {#if job.status === "paused" || job.status === "interrupted"}
      {#if !job.problem}
        <Button icon={Play} onclick={() => attempt(commands.resumeJob(job.id, "normal"))}>
          이어서 하기
        </Button>
      {/if}
    {:else}
      <Button
        icon={Pause}
        disabled={job.status === "pausing"}
        onclick={() => attempt(commands.pauseJob(job.id))}
      >
        일시정지
      </Button>
    {/if}
    {@render actions?.()}
  </div>
{/if}

<style>
  .progress {
    display: grid;
    gap: var(--sp-2);
  }

  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }

  .end {
    margin-left: auto;
  }

  .photos {
    display: flex;
    flex-wrap: wrap;
    gap: var(--photo-gap);
    height: 120px;
    margin-bottom: var(--sp-2);
    overflow: hidden;
  }

  img {
    height: 120px;
    min-width: 80px;
    max-width: 200px;
    border-radius: var(--r-photo);
    background: var(--surface-2);
    object-fit: cover;
  }
</style>
