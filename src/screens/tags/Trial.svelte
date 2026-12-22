<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import CircleHelp from "@lucide/svelte/icons/circle-question-mark";
  import FlaskConical from "@lucide/svelte/icons/flask-conical";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import { commands } from "$lib/api";
  import { errorWords } from "$lib/app/errors";
  import { screenWhileAnalyzing, startFullRun } from "$lib/app/full-run";
  import { attempt, followLibrary, library } from "$lib/app/library.svelte";
  import { navigation, type Screen } from "$lib/app/navigation.svelte";
  import { GOES_ON, trial } from "$lib/app/trial.svelte";
  import TrialProgress from "$lib/app/TrialProgress.svelte";
  import { josa, photoCount, roughCount, takesText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import { untrack } from "svelte";
  import ApplyScope from "./ApplyScope.svelte";
  import { isSeparate, MANY } from "./status";
  import TrialPhotos from "./TrialPhotos.svelte";
  import { tagsView } from "./view.svelte";

  /** S6: how the tags did on some photos, correcting them, and applying them to all. */
  trial.follow();
  const overview = $derived(trial.overview);
  const tried = $derived(
    (overview?.tags ?? []).flatMap((each) => {
      const tag = library.tag(each.tag);
      return tag ? [{ ...each, tag, share: each.toReview / (overview?.photos || 1) }] : [];
    }),
  );
  // The order stays while answers change the numbers.
  let order = $state.raw<number[]>([]);
  $effect(() => {
    const ids = tried.map(({ tag }) => tag.id);
    const known = untrack(() => order);
    if (ids.length !== known.length || ids.some((id) => !known.includes(id))) order = ids;
  });
  const rows = $derived(order.flatMap((id) => tried.find(({ tag }) => tag.id === id) ?? []));
  const chosen = $derived(rows.find(({ tag }) => tag.id === tagsView.tag) ?? rows[0]);

  // Applying

  /** Tags with their own question that nobody applied yet. */
  const waiting = $derived(
    rows.map(({ tag }) => tag).filter((tag) => isSeparate(tag) && tag.applied === "later"),
  );
  /** A new tag is applied for itself; other drafts are left alone. */
  const applying = $derived(chosen?.tag.draft ? [chosen.tag] : waiting.filter((tag) => !tag.draft));
  const analysis = $derived(library.jobs?.jobs.find((job) => job.kind === "tags"));
  const needsFullRun = $derived(!!overview?.finished && overview.remaining > 0 && !analysis);
  const seconds = $derived(overview?.seconds ?? null);

  /** Of the tags in `of` only: others may be chosen before the answer comes. */
  let estimated = $state.raw<{ of: string; seconds: number | null } | null>(null);
  const applyingIds = $derived(applying.map(({ id }) => id).join());
  const extra = $derived(estimated?.of === applyingIds ? estimated.seconds : null);
  followLibrary(
    async (isCurrent) => {
      const of = applyingIds;
      const answers = await Promise.all(
        applying.map(({ id }) => commands.estimateApply(id, { type: "everything" })),
      );
      if (!isCurrent()) return;
      const times = answers.map((a) => (a.status === "ok" ? (a.data.seconds ?? null) : null));
      const seconds = times.some((time) => time === null)
        ? null
        : times.reduce<number>((sum, time) => sum + (time ?? 0), 0);
      estimated = { of, seconds };
    },
    () => applyingIds,
  );

  let dialog = $state(false);
  let starting = $state(false);
  /** Known before the start, which ends the first run. */
  let next: Screen = "photos";
  async function apply() {
    next = screenWhileAnalyzing();
    if (applying.length > 0) {
      dialog = true;
      return;
    }
    starting = true;
    const started = await startFullRun();
    starting = false;
    if (started) navigation.open(next);
  }

  const left = $derived(
    overview
      ? `남은 ${photoCount(overview.remaining)}${seconds === null ? "" : `, ${takesText(seconds)}`}`
      : "",
  );
  const foot = $derived.by(() => {
    const names = applying.map((tag) => tag.name).join(", ");
    const time = (more: "" | "더 " = "") => extra && `전체에 적용하면 ${takesText(extra, more)}`;
    if (applying.length > 0 && needsFullRun)
      return {
        title: left,
        text: `${applying[0]?.draft ? "" : "기준을 고친 "}${josa(names, "은/는")} 따로 분석해요${extra ? `. ${time("더 ")}` : ""}`,
      };
    if (applying.length > 0)
      return {
        title: applying[0]?.draft
          ? `${josa(names, "은/는")} 아직 시험한 사진에만 달려 있어요`
          : `${josa(names, "을/를")} 새 기준으로 다시 분석해요`,
        text: `${extra ? `${time()}. ` : ""}다른 태그는 그대로예요`,
      };
    if (needsFullRun)
      return {
        title: left,
        text: GOES_ON,
      };
    return analysis
      ? { title: "전체에 적용하고 있어요", text: "아래에서 진행 상황을 볼 수 있어요" }
      : { title: "모두 적용했어요", text: "기준을 고치면 다시 시험할 수 있어요" };
  });

  // Other photos

  let redrawing = $state(false);
  async function redraw() {
    redrawing = false;
    const others = waiting;
    if ((await attempt(commands.redrawTrial())) === undefined) return;
    // The built-in tags first, then what has a question of its own.
    if (!(await trial.start(null))) return;
    for (const tag of others) await attempt(commands.startTrial(tag.id));
    await library.loadJobs();
  }

  const back = () => tagsView.leave(() => tagsView.openList());
  function keydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    if (document.querySelector("[role=dialog], [role=alertdialog], .menu")) return;
    event.preventDefault();
    back();
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="screen">
  <header>
    <div class="back">
      <Button size="s" variant="ghost" icon={ChevronLeft} onclick={back}>태그</Button>
    </div>
    <div class="grow">
      <h1>{photoCount(trial.size)} 시험 결과</h1>
      {#if !trial.running && rows.length > 0}
        <p class="sub">
          틀린 사진만 눌러 주세요. 다시 누르면 취소돼요. 사진 파일은 바뀌지 않아요{trial.why
            ? `. ${trial.why}`
            : ""}
        </p>
      {/if}
    </div>
    {#if rows.length > 0 && !trial.running}
      <Button
        variant="ghost"
        icon={RefreshCw}
        onclick={() => tagsView.leave(() => (redrawing = true))}
      >
        다른 사진으로 시험
      </Button>
    {/if}
  </header>

  {#if trial.running}
    <div class="wait">
      <h2>시험하고 있어요</h2>
      <TrialProgress tag={tagsView.tag} />
    </div>
  {:else if overview && rows.length === 0}
    <EmptyState
      icon={FlaskConical}
      title="아직 시험하지 않았어요"
      text="{photoCount(trial.size)}만 먼저 분석해 결과를 볼 수 있어요"
    >
      {#snippet actions()}
        <Button variant="primary" onclick={() => trial.start(null)}>시험하기</Button>
      {/snippet}
    </EmptyState>
  {:else if overview}
    <div class="split">
      <nav aria-label="태그별 결과">
        {#each rows as { tag, share, toReview, notWorthReviewing, expectedReviews } (tag.id)}
          {const many = $derived(share > MANY)}
          <button
            aria-current={tag.id === chosen?.tag.id ? "true" : undefined}
            onclick={() => tagsView.leave(() => (tagsView.tag = tag.id))}
          >
            <span>{tag.name}</span>
            <span class={["share", many ? "many" : "meta"]}>
              {#if many}<CircleHelp size={16} strokeWidth={1.75} aria-label="많음" />{/if}
              애매 {photoCount(toReview + notWorthReviewing)}
            </span>
            {#if tag.id === chosen?.tag.id}
              <span class="meta all">
                {expectedReviews > 0
                  ? `모두 분석하면 확인할 태그 약 ${roughCount(expectedReviews)}개`
                  : "확인할 태그가 없어요"}
              </span>
            {/if}
          </button>
        {/each}
      </nav>
      {#if chosen}
        {#key chosen.tag.id}
          <TrialPhotos
            tag={chosen.tag}
            result={chosen}
            extra={isSeparate(chosen.tag) ? extra : null}
          />
        {/key}
      {/if}
    </div>
  {/if}

  {#if !overview && !trial.running && trial.error}
    <EmptyState
      icon={FlaskConical}
      title="시험 결과를 불러오지 못했어요"
      text={errorWords(trial.error).help}
    >
      {#snippet actions()}<Button onclick={() => trial.load()}>다시 시도</Button>{/snippet}
    </EmptyState>
  {/if}

  {#if overview}
    <footer>
      <div class="grow">
        <b>{foot.title}</b>
        <p class="meta">{foot.text}</p>
      </div>
      {#if trial.running || !overview.finished}
        <span class="meta">{photoCount(trial.size)} 시험이 끝나면 누를 수 있어요</span>
      {/if}
      {#if applying.length > 0 || needsFullRun || trial.running || !overview.finished}
        <Button
          variant="primary"
          size="l"
          disabled={trial.running || (!overview.finished && applying.length === 0)}
          busy={starting && "시작하는 중"}
          onclick={() => tagsView.leave(apply)}
        >
          {applying[0]?.draft
            ? "태그 만들고 적용하기"
            : applying.length > 0
              ? "적용하기"
              : "모든 사진 분석하기"}
        </Button>
      {:else}
        <Button size="l" onclick={() => navigation.open("photos")}>사진 보기</Button>
      {/if}
    </footer>
  {/if}
</div>

<ApplyScope
  open={dialog}
  tags={applying}
  others={needsFullRun ? { seconds } : null}
  onclose={() => (dialog = false)}
  ondone={(all) => {
    dialog = false;
    tagsView.openList();
    if (all) navigation.open(next);
  }}
/>
<ConfirmDialog
  open={redrawing}
  title="시험 사진 {photoCount(trial.size)}을 새로 뽑을까요?"
  text="직접 답한 것은 남아요"
  confirm="새로 뽑아 시험하기"
  oncancel={() => (redrawing = false)}
  onconfirm={redraw}
/>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0 var(--sp-3);
    padding: var(--sp-3) var(--page-x) var(--sp-4);
  }

  .back {
    flex-basis: 100%;
    margin-left: -10px;
  }

  .grow {
    flex: 1;
  }

  .wait {
    display: grid;
    align-content: start;
    flex: 1;
    gap: var(--sp-5);
    max-width: 760px;
    padding: var(--sp-6) var(--page-x);
  }

  .split {
    display: grid;
    flex: 1;
    grid-template-columns: 248px minmax(0, 1fr);
    min-height: 0;
    border-top: 1px solid var(--line);
  }

  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow: auto;
    padding: var(--sp-3);
    border-right: 1px solid var(--line);
  }

  nav > button {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    padding: 9px var(--sp-3);
    border: 0;
    border-radius: var(--r-m);
    background: none;
    text-align: start;
  }

  nav > button:hover {
    background: var(--surface-1);
  }

  nav > [aria-current] {
    background: var(--surface-3);
    font-weight: var(--fw-strong);
  }

  .meta {
    font-weight: var(--fw-normal);
  }

  .all {
    grid-column: 1 / -1;
    color: var(--text-2);
  }

  .share {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
  }

  .many {
    color: var(--unsure);
  }

  footer {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: var(--sp-3) var(--page-x);
    border-top: 1px solid var(--line);
  }

  @media (max-width: 1159px) {
    .split {
      grid-template-columns: 208px minmax(0, 1fr);
    }
  }
</style>
