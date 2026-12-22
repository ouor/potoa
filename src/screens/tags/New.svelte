<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import { trial } from "$lib/app/trial.svelte";
  import { photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import CircleSlash from "@lucide/svelte/icons/circle-slash";
  import TrialProgress from "$lib/app/TrialProgress.svelte";
  import DraftForm from "./DraftForm.svelte";
  import { maker } from "./maker.svelte";
  import Questions from "./Questions.svelte";
  import Request from "./Request.svelte";
  import Revision from "./Revision.svelte";
  import { tagsView } from "./view.svelte";

  /** S5: from a sentence to a tag that was tried on some photos. */
  trial.follow();

  const LABELS = $derived({
    request: "1 / 4 태그 정하기",
    draft: "1 / 4 태그 정하기",
    trial: "2 / 4 시험하기",
    questions: `2 / 4 사진 ${photoCount(maker.questions.length)}에 답하기`,
    revise: "3 / 4 기준 다듬기",
  });

  // The overview is read after the job is gone, so wait until it knows the tag.
  const isTried = $derived(!trial.running && maker.id !== null && trial.has(maker.id));
  $effect(() => {
    if (maker.step === "trial" && isTried) void maker.tried();
  });
  /** The job is gone without a result: it was given up. */
  let stopped = $state(false);
  $effect(() => {
    stopped = false;
    if (maker.step !== "trial" || trial.running || isTried) return;
    const timer = setTimeout(() => (stopped = true), 1500);
    return () => clearTimeout(timer);
  });
</script>

<div class="screen">
  <div class="top">
    <Button variant="ghost" icon={ChevronLeft} onclick={() => tagsView.openList()}>태그</Button>
    {#if !maker.existing}<span class="sub">{LABELS[maker.step]}</span>{/if}
  </div>
  {#if maker.step === "questions"}
    <Questions />
  {:else}
    <div class="scroll">
      <div class="page">
        {#if maker.step === "request"}
          <Request />
        {:else if maker.step === "draft"}
          <DraftForm />
        {:else if maker.step === "revise"}
          <Revision />
        {:else if stopped}
          <EmptyState
            icon={CircleSlash}
            title="시험을 마치지 못했어요"
            text="적은 내용은 그대로 있어요"
          >
            {#snippet actions()}
              <Button variant="primary" onclick={() => maker.tryIt()}>다시 시험하기</Button>
              <Button onclick={() => (maker.step = "draft")}>태그 고치기</Button>
            {/snippet}
          </EmptyState>
        {:else}
          <div class="title">
            <h1>{photoCount(trial.job?.total ?? trial.size)}으로 시험하고 있어요</h1>
            <p class="sub">끝나면 AI가 헷갈린 사진만 골라 물어볼게요</p>
          </div>
          <TrialProgress tag={maker.id} />
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--sp-6) var(--page-x) var(--sp-4);
  }

  .top > :global(button) {
    margin-left: -14px;
  }

  .scroll {
    flex: 1;
    overflow: auto;
  }

  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    max-width: 720px;
    margin: 0 auto;
    padding: var(--sp-2) var(--sp-6) var(--sp-8);
  }

  .title {
    display: grid;
    gap: var(--sp-2);
  }
</style>
