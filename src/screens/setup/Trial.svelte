<script lang="ts">
  import FlaskConical from "@lucide/svelte/icons/flask-conical";
  import { commands } from "$lib/api";
  import { errorWords } from "$lib/app/errors";
  import { startFullRun } from "$lib/app/full-run";
  import { library } from "$lib/app/library.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { trial } from "$lib/app/trial.svelte";
  import TrialProgress from "$lib/app/TrialProgress.svelte";
  import { count, josa, photoCount, roughCount, takesText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import { isSeparate } from "../tags/status";
  import { tagsView } from "../tags/view.svelte";

  /** Step 4: the trial while it runs (`trial`) and what to do with its result (`ready`). */
  trial.follow();
  const overview = $derived(trial.overview);
  /** The tag that would make the most work, if one is worth a warning. */
  const worst = $derived(overview?.tags.find((tag) => tag.warn));
  const worstTag = $derived(worst && library.tag(worst.tag));
  /** Tags with other questions need to be told where they apply, which S6 asks. */
  const hasOther = $derived(library.tags.some((tag) => isSeparate(tag) && tag.applied === "later"));

  let starting = $state(false);
  async function begin() {
    starting = true;
    await trial.start(null);
    starting = false;
  }

  function showResult() {
    setup.reach("apply");
    tagsView.openTrial(worst?.tag ?? null);
    setup.leave("tags");
  }
  async function applyAll() {
    starting = true;
    const started = await startFullRun();
    starting = false;
    if (started) setup.leave();
  }
  const stop = async () => {
    if (trial.job) await commands.cancelJob(trial.job.id);
    await library.loadJobs();
    setup.go("tags");
  };
</script>

{#if trial.running}
  <header>
    <h1>먼저 {photoCount(trial.size)}만 분석하고 있어요</h1>
    <p>
      받은 곳과 폴더를 골고루 섞어 골랐어요. 끝나면 맞게 했는지 함께 볼게요{trial.why
        ? `. ${trial.why}`
        : ""}
    </p>
  </header>
  <TrialProgress note="다 끝나면 전체 예상 시간도 알려드려요">
    {#snippet actions()}
      {#if trial.job?.problem === "gpuUnavailable"}
        <Button variant="ghost" onclick={() => setup.leave()}>나중에</Button>
      {:else}
        <Button variant="ghost" onclick={stop}>그만두기</Button>
      {/if}
    {/snippet}
  </TrialProgress>
{:else if overview?.finished}
  <header>
    <h1>시험이 끝났어요</h1>
    <p>결과를 훑어보고 틀린 게 많은 태그만 고치면 돼요</p>
  </header>
  {#if worst && worstTag}
    <Notice
      tone="unsure"
      title="{josa(worstTag.name, '은/는')} {photoCount(overview.photos)} 중 {photoCount(
        worst.toReview,
      )}이 애매해요"
      text="그대로 적용하면 직접 볼 사진이 약 {roughCount(
        worst.expectedReviews,
      )}장 생겨요. 기준을 고치면 줄어들 수 있지만, 그 태그만 따로 분석하느라 시간이 더 걸려요"
    />
  {/if}
  {#if overview.remaining > 0}
    <p>
      남은 {photoCount(overview.remaining)}을 분석하면
      <b>
        {typeof overview.seconds === "number" ? takesText(overview.seconds) : "시간이 꽤 걸려요"}
      </b>. PC를 껐다 켜도 이어서 해요
    </p>
  {/if}
  <div class="buttons">
    <Button variant="primary" size="l" onclick={showResult}>시험 결과 보기</Button>
    {#if !hasOther}
      <Button size="l" busy={starting && "시작하는 중"} onclick={applyAll}>
        모든 사진 분석하기
      </Button>
      <span class="sub">사진 파일은 바뀌지 않아요</span>
    {/if}
  </div>
{:else if overview}
  <header>
    <h1>먼저 {count(trial.size)}장으로 시험해 볼까요?</h1>
    <p>
      사진을 골고루 섞어 골라요. 결과를 보고 전체에 적용할지 정하면 돼요{trial.why
        ? `. ${trial.why}`
        : ""}
    </p>
  </header>
  <div class="buttons">
    <Button variant="primary" size="l" busy={starting && "준비하는 중"} onclick={begin}>
      시험하기
    </Button>
    <Button variant="ghost" size="l" onclick={() => setup.go("tags")}>이전</Button>
  </div>
{:else if trial.error}
  <EmptyState
    icon={FlaskConical}
    title="시험 결과를 불러오지 못했어요"
    text={errorWords(trial.error).help}
  >
    {#snippet actions()}<Button onclick={() => trial.load()}>다시 시도</Button>{/snippet}
  </EmptyState>
{/if}
