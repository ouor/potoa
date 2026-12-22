<script lang="ts">
  import { commands, type ApplyEstimate, type Tag, type TagId } from "$lib/api";
  import { attempt, followLibrary, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { emptyQuery } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { trial } from "$lib/app/trial.svelte";
  import { count, josa, photoCount, takesText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import CriteriaEditor from "./CriteriaEditor.svelte";
  import { maker } from "./maker.svelte";
  import { queryText } from "$lib/app/query-text";
  import { isOutdated, isSeparate, progressOf } from "./status";
  import Strictness from "./Strictness.svelte";
  import { tagsView } from "./view.svelte";

  type Props = {
    tag: Tag;
    /** Asks where to apply the tag. */
    onapply: () => void;
  };
  let { tag, onapply }: Props = $props();

  const { analyzed, total } = $derived(progressOf(tag));
  const outdated = $derived(isOutdated(tag));
  const partly = $derived(tag.enabled && isSeparate(tag) && tag.applied !== "everything");
  const tried = $derived(trial.has(tag.id));

  let estimate = $state.raw<{ of: TagId; left: ApplyEstimate | null } | null>(null);
  const left = $derived(estimate?.of === tag.id ? estimate.left : null);
  followLibrary(
    async (isCurrent) => {
      if (!partly) return;
      const { id } = tag;
      const answer = await commands.estimateApply(id, { type: "everything" });
      if (isCurrent()) estimate = { of: id, left: answer.status === "ok" ? answer.data : null };
    },
    () => [partly, tag.id],
  );
  const applies = $derived(
    library.jobs?.jobs.some((job) => job.kind === "tags" && job.status !== "queued") ?? false,
  );

  /** The searches the tag was applied to, newest first. */
  let searches = $state.raw<string[]>([]);
  $effect(() => {
    const { appliedTo } = tag;
    let current = true;
    void Promise.all(appliedTo.map(queryText)).then((texts) => {
      if (current) searches = texts.filter(Boolean);
    });
    return () => (current = false);
  });
  const places = $derived.by(() => {
    if (tag.applied === "later") return `시험한 사진 ${photoCount(trial.size)}에만 적용했어요`;
    const [newest] = searches;
    if (!newest) return "시험한 사진과 그때 고른 검색 결과에만 적용했어요";
    const more = searches.length > 1 ? ` 외 ${count(searches.length - 1)}개` : "";
    return `‘${newest}’${more} 검색 결과에만 적용했어요`;
  });

  let starting = $state(false);
  async function applyRest() {
    starting = true;
    const job = await attempt(commands.applyTags([tag.id], { type: "everything" }));
    starting = false;
    if (job === undefined) return;
    await library.loadJobs();
    library.changed(true);
    say("분석을 시작했어요. 끝난 사진부터 찾을 수 있어요");
  }

  function showPhotos() {
    const useful = tag.values.filter((value) =>
      tag.kind === "yesNo" ? value.role === "yes" : value.role === "normal",
    );
    void search.open({
      ...emptyQuery,
      values: useful.map((value) => ({ tag: tag.id, value: value.id })),
    });
    navigation.open("photos");
  }

  let deleting = $state(false);
  async function remove() {
    deleting = false;
    const { name, id } = tag;
    if ((await attempt(commands.deleteTag(id))) === undefined) return;
    tagsView.unsaved = false;
    tagsView.tag = null;
    library.changed(true);
    say(`‘${name}’${josa.pick(name, "을/를")} 지웠어요`);
  }
  function editWords() {
    maker.resume(tag);
    tagsView.openNew();
  }
</script>

<div class="pane">
  <div class="head">
    <h2>{tag.name}</h2>
    {#if tag.enabled && analyzed > 0}
      <LinkButton onclick={showPhotos}>사진으로 보기</LinkButton>
    {/if}
  </div>
  {#if !tag.enabled}
    <p class="sub">
      꺼져 있어요. {analyzed > 0
        ? "켜면 바로 찾을 수 있어요"
        : "켜 두면 분석한 뒤에 찾을 수 있어요"}
    </p>
  {:else if !partly}
    <p class="meta narrow">
      {analyzed > 0 ? `${count(analyzed)} / ${photoCount(total)} 분석함` : "아직 분석하지 않았어요"}
    </p>
  {/if}

  {#if partly}
    <div class="box">
      {#if outdated}
        <b>아직 이전 기준의 결과예요</b>
        <p class="meta">고친 기준은 {places}</p>
      {:else}
        <b>{count(analyzed)} / {photoCount(total)} 분석함</b>
        <ProgressBar value={analyzed} max={total} label="{tag.name} 분석" />
        <p class="meta">{places}. 새 사진에는 자동으로 달지 않아요</p>
      {/if}
      {#if !tried}
        <div>
          <Button
            variant="primary"
            disabled={trial.running}
            onclick={async () => {
              const { id } = tag;
              if (await trial.start(id)) tagsView.openTrial(id);
            }}
          >
            시험하기
          </Button>
        </div>
        <p class="meta">{photoCount(trial.size)}으로 시험한 뒤 적용할 수 있어요</p>
      {:else if outdated}
        <div><Button variant="primary" onclick={onapply}>다시 계산</Button></div>
      {:else if left && left.photos > 0}
        <div>
          <Button variant="primary" busy={starting && "시작하는 중"} onclick={applyRest}>
            남은 사진 {photoCount(left.photos)}에 적용
          </Button>
        </div>
        <p class="meta">
          {typeof left.seconds === "number" ? `${takesText(left.seconds)}. ` : ""}이미 분석한 사진은
          건너뛰어요{applies ? ". 지금 하는 분석이 끝나면 시작해요" : ""}
        </p>
      {/if}
    </div>
  {/if}

  <Strictness {tag} />
  <CriteriaEditor {tag} ontrial={(id) => tagsView.openTrial(id)} />

  {#if tag.builtin == null}
    <div class="own">
      <Button onclick={() => tagsView.leave(editWords)}>이름과 값 고치기</Button>
      <Button variant="danger-outline" onclick={() => (deleting = true)}>태그 지우기</Button>
    </div>
  {/if}
</div>

<ConfirmDialog
  open={deleting}
  title="‘{tag.name}’{josa.pick(tag.name, '을/를')} 지울까요?"
  text="{tag.counts.confirmed > 0
    ? `직접 확인한 사진 ${photoCount(tag.counts.confirmed)}의 답도 사라져요. `
    : ''}파일에 이미 적은 태그는 다음에 파일에 태그를 쓸 때 빠져요"
  confirm="태그 지우기"
  variant="danger"
  oncancel={() => (deleting = false)}
  onconfirm={remove}
/>

<style>
  .pane {
    display: grid;
    gap: var(--sp-5);
    padding: var(--sp-5) var(--sp-6);
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }

  .head + p {
    margin-top: calc(-1 * var(--sp-3));
  }

  /* The list says it at larger widths. */
  .narrow {
    display: none;
  }

  .box {
    display: grid;
    gap: var(--sp-2);
    padding: 14px var(--sp-4);
    border-radius: var(--r-l);
    background: var(--surface-1);
  }

  .own {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    padding-top: var(--sp-5);
    border-top: 1px solid var(--line);
  }

  @media (max-width: 1159px) {
    .narrow {
      display: block;
    }
  }
</style>
