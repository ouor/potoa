<script lang="ts">
  import FlaskConical from "@lucide/svelte/icons/flask-conical";
  import { commands } from "$lib/api";
  import { errorWords } from "$lib/app/errors";
  import { screenWhileAnalyzing, startFullRun } from "$lib/app/full-run";
  import { library } from "$lib/app/library.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { BEFORE_TRIAL, GOES_ON, trial } from "$lib/app/trial.svelte";
  import TrialProgress from "$lib/app/TrialProgress.svelte";
  import { count, josa, photoCount, roughCount, takesText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import { tagsView } from "../tags/view.svelte";

  /** Step 4: the trial while it runs (`trial`) and what to do with its result (`ready`). */
  trial.follow();
  const overview = $derived(trial.overview);
  /** The tag that would make the most work, if one is worth a warning. */
  const worst = $derived(overview?.tags.find((tag) => tag.warn));
  const worstTag = $derived(worst && library.tag(worst.tag));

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
    const next = screenWhileAnalyzing();
    const started = await startFullRun();
    starting = false;
    if (started) setup.leave(next);
  }
  /** The trial was of all photos there are. */
  function goOn() {
    const next = screenWhileAnalyzing();
    setup.finish();
    setup.leave(next);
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
      받은 곳과 폴더를 골고루 섞어 골랐어요{trial.why ? `. ${trial.why}` : ""}
    </p>
  </header>
  <TrialProgress>
    {#snippet actions()}
      {#if trial.job?.problem === "gpuUnavailable"}
        <Button variant="ghost" onclick={() => setup.leave()}>나중에</Button>
      {:else}
        <Button variant="ghost" onclick={stop}>그만두기</Button>
        <span class="meta">지금까지 한 것은 남아요</span>
      {/if}
    {/snippet}
  </TrialProgress>
{:else if overview?.finished}
  <header>
    {#if overview.remaining > 0}
      <h1>시험이 끝났어요</h1>
      <p>
        남은 {photoCount(overview.remaining)}을 분석하면
        <b>
          {typeof overview.seconds === "number" ? takesText(overview.seconds) : "시간이 꽤 걸려요"}
        </b>. {GOES_ON}
      </p>
    {:else}
      <h1>사진을 모두 분석했어요</h1>
      <p>이제 태그로 찾을 수 있어요</p>
    {/if}
  </header>
  {#if worst && worstTag}
    <Notice
      tone="unsure"
      title="{josa(worstTag.name, '은/는')} {photoCount(overview.photos)} 중 {photoCount(
        worst.toReview + worst.notWorthReviewing,
      )}이 애매해요"
      text="모두 분석하면 확인할 태그가 약 {roughCount(
        worst.expectedReviews,
      )}개 생겨요. 결과를 먼저 보고 기준을 고치면 줄어들 수 있어요"
    />
  {/if}
  <div class="buttons">
    {#if overview.remaining > 0}
      <Button variant="primary" size="l" busy={starting && "시작하는 중"} onclick={applyAll}>
        모든 사진 분석하기
      </Button>
      <Button size="l" onclick={showResult}>결과 먼저 보기</Button>
    {:else}
      <Button variant="primary" size="l" onclick={goOn}>사진 찾으러 가기</Button>
      <Button size="l" onclick={showResult}>결과 보기</Button>
    {/if}
  </div>
  <p class="meta">어느 쪽을 골라도 사진 파일은 바뀌지 않아요</p>
{:else if overview && !trial.ending}
  <header>
    <h1>먼저 {count(trial.size)}장으로 시험해 볼까요?</h1>
    <p>
      {BEFORE_TRIAL}{trial.why ? `. ${trial.why}` : ""}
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
