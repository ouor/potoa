<script lang="ts">
  import { commands, type ApplyEstimate, type ApplyTarget, type Tag } from "$lib/api";
  import { attempt, library } from "$lib/app/library.svelte";
  import { startFullRun } from "$lib/app/full-run";
  import { conditionsText } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { setup } from "$lib/app/setup.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { durationText, josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import RadioCards from "$lib/ui/RadioCards.svelte";
  import { untrack } from "svelte";

  /** Which photos get tags with a question of their own (TRY-4). */
  type Props = {
    open: boolean;
    tags: Tag[];
    /** Set when the other tags were never applied: they start too, and take this long. */
    others?: { seconds: number | null } | null;
    onclose: () => void;
    /** Something was started or put off. `all`: the analysis of all photos started too. */
    ondone: (all: boolean) => void;
  };
  let { open, tags: askedTags, others: askedOthers = null, onclose, ondone }: Props = $props();

  type Scope = "everything" | "search" | "later";
  let scope = $state<Scope>("everything");
  let busy = $state(false);

  /** Fixed when the dialog opens: tags and searches change while an analysis runs. */
  let tags = $state.raw<Tag[]>([]);
  let others = $state.raw<Props["others"]>(null);
  let found = $state(0);
  let sums = $state.raw<{ everything: ApplyEstimate; search: ApplyEstimate | null } | null>(null);
  // Derived, so that other props cannot start it again.
  const isOpen = $derived(open);
  $effect(() => {
    if (isOpen) return untrack(prepare);
  });
  function prepare() {
    tags = askedTags;
    others = askedOthers;
    const ids = tags.map((tag) => tag.id);
    let current = true;
    scope = "everything";
    sums = null;
    found = search.active ? (search.result?.photos.length ?? 0) : 0;
    const query = search.query;
    void Promise.all([
      estimate(ids, { type: "everything" }),
      found > 0 ? estimate(ids, { type: "search", query }) : null,
    ]).then(([everything, some]) => {
      if (!current) return;
      if (everything) sums = { everything, search: some };
      else onclose();
    });
    return () => (current = false);
  }

  /** Several tags: the photos of the one with the most, and the time of all. */
  async function estimate(ids: number[], target: ApplyTarget): Promise<ApplyEstimate | null> {
    const all = await Promise.all(ids.map((id) => attempt(commands.estimateApply(id, target))));
    let sum: ApplyEstimate = { photos: 0, seconds: 0 };
    for (const each of all) {
      if (!each) return null;
      const known = typeof sum.seconds === "number" && typeof each.seconds === "number";
      sum = {
        photos: Math.max(sum.photos, each.photos),
        seconds: known ? (sum.seconds ?? 0) + (each.seconds ?? 0) : null,
      };
    }
    return sum;
  }

  const isNew = $derived(tags.some((tag) => tag.builtin == null));
  const title = $derived(
    tags.length === 1
      ? `${josa(tags[0]?.name ?? "", "을/를")} 어디에 적용할까요?`
      : `${isNew ? "" : "기준을 고친 "}태그 ${tags.length}개를 어디에 적용할까요?`,
  );
  const time = (estimate: ApplyEstimate | null | undefined) =>
    estimate && typeof estimate.seconds === "number" && estimate.photos > 0
      ? durationText(estimate.seconds)
      : undefined;

  const searchHelp = $derived.by(() => {
    if (!search.active) return "사진 화면에서 먼저 검색하면 고를 수 있어요";
    if (found === 0) return "지금 검색 결과가 0장이에요";
    const words = conditionsText(search.conditions);
    const left = sums?.search?.photos ?? found;
    if (left === 0) return `${words}. 이미 모두 분석했어요`;
    if (left < found)
      return `${words}. ${photoCount(found)} 중 이미 분석한 ${photoCount(found - left)}은 건너뛰어요`;
    return `${words}. 지금 나온 사진에만 달아요`;
  });
  const options = $derived([
    {
      value: "everything" as const,
      label: "전체",
      help: "나중에 추가한 사진을 분석할 때도 함께 달아요",
      detail: sums ? photoCount(sums.everything.photos) : "",
      detailHelp: time(sums?.everything),
    },
    {
      value: "search" as const,
      label: "지금 검색 결과만",
      help: searchHelp,
      detail: sums?.search ? photoCount(sums.search.photos) : undefined,
      detailHelp: time(sums?.search),
      disabled: !sums?.search || sums.search.photos === 0,
    },
    {
      value: "later" as const,
      label: "나중에",
      help: isNew
        ? `태그만 만들어 둬요. 시험한 ${photoCount(library.summary ? Math.min(200, library.summary.photos) : 200)}에서는 바로 찾을 수 있어요`
        : "그동안은 이전 기준의 결과로 찾아요. 태그 화면에서 이어서 할 수 있어요",
    },
  ]);
  const button = $derived.by(() => {
    if (scope === "later") return others ? "다른 태그만 적용하기" : "나중에 하기";
    const photos = (scope === "search" ? sums?.search : sums?.everything)?.photos ?? 0;
    return photos > 0 ? `${photoCount(photos)}에 적용` : "적용하기";
  });
  const waits = $derived(
    library.jobs?.jobs.some((job) => job.kind === "tags" || job.kind === "trial") ?? false,
  );

  async function apply() {
    busy = true;
    const target: ApplyTarget =
      scope === "search" ? { type: "search", query: search.query } : { type: "everything" };
    let done = true;
    for (const { id } of tags) {
      const outcome: Promise<unknown> =
        scope === "later"
          ? attempt(commands.confirmTags([id]))
          : attempt(commands.applyTags([id], target));
      if ((await outcome) === undefined) {
        done = false;
        break;
      }
    }
    if (done && others) done = await startFullRun();
    else if (done) {
      await library.loadJobs();
      setup.finish();
      if (scope !== "later") say("분석을 시작했어요. 끝난 사진부터 찾을 수 있어요");
      else say(isNew ? "태그를 만들어 뒀어요" : "이전 기준의 결과로 계속 찾아요");
    }
    busy = false;
    library.changed(true);
    if (done) ondone(!!others);
  }
</script>

<Dialog {open} {title} {onclose}>
  {#if others}
    <p class="sub">
      다른 기본 태그는 사진 전체를 분석해요{others.seconds === null
        ? ""
        : `. ${durationText(others.seconds)} 걸려요`}
    </p>
  {/if}
  <RadioCards label={title} {options} value={scope} onchange={(next) => (scope = next)} />
  <p class="meta">
    {#if waits && scope !== "later"}지금 하는 분석이 끝나면 시작해요.
    {/if}
    {sums && typeof sums.everything.seconds !== "number"
      ? "시간은 분석을 시작하면 알려드려요"
      : "방금 이 PC에서 잰 속도로 계산했어요"}
  </p>
  {#snippet actions()}
    <Button onclick={onclose}>취소</Button>
    <Button variant="primary" disabled={!sums} busy={busy && "시작하는 중"} onclick={apply}>
      {button}
    </Button>
  {/snippet}
</Dialog>
