<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Undo from "@lucide/svelte/icons/undo-2";
  import {
    commands,
    unwrap,
    type PhotoId,
    type ReviewGroup,
    type SampleResult,
    type ValueId,
  } from "$lib/api";
  import { change, changedQuietly } from "$lib/app/changes";
  import { isTyping } from "$lib/app/keys";
  import { attempt, library } from "$lib/app/library.svelte";
  import LoadProblem from "$lib/app/LoadProblem.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { reviewName, reviewQuestion } from "$lib/app/review-words";
  import { sayError } from "$lib/app/toasts.svelte";
  import { findValue, josa, photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Kbd from "$lib/ui/Kbd.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import ReviewGrid from "$lib/ui/ReviewGrid.svelte";
  import ValuePicker from "$lib/ui/ValuePicker.svelte";
  import { onDestroy, tick, untrack } from "svelte";
  import { byTag } from "./groups";

  type Props = {
    /** Asked one after another; the values of one tag, or a single question. */
    groups: ReviewGroup[];
    onleave: () => void;
    onnext: (groups: ReviewGroup[]) => void;
  };
  let { groups, onleave, onnext }: Props = $props();

  let at = $state(0);
  const group = $derived(groups[at]);
  const tag = $derived(group && library.tag(group.tag));
  const value = $derived(tag && group && findValue(tag, group.value));
  const list = $derived(group?.list ?? "unsure");
  /** Photos on hold are answered one by one; elsewhere only the wrong ones are marked. */
  const holds = $derived(list === "held");

  let photos = $state.raw<PhotoId[]>([]);
  let remaining = $state(0);
  /** Wrong photos with the right value; `null` is on hold. */
  let marks = $state.raw<ReadonlyMap<PhotoId, ValueId | null>>(new Map());
  let active = $state<PhotoId | null>(null);
  let capacity = $state(0);
  /** Photos take marks and an answer only while they are asked about. */
  let stage = $state<"asking" | "sending" | "loading">("loading");
  /** Counts what was asked for: only the newest page is shown. */
  let turn = 0;
  /** Ctrl+Z came while the answer was still being recorded. */
  let undoes = false;
  /** What was asked and answered here, for the last page and one step back. */
  let answered = $state.raw({ shown: 0, right: 0 });
  let before = $state.raw<{
    at: number;
    answered: { shown: number; right: number };
    remaining: number;
  } | null>(null);
  let done = $state.raw<{ sample: SampleResult | null; next: ReviewGroup[] | null } | null>(null);
  let leaving = $state.raw<(() => void) | null>(null);
  let grid = $state<ReviewGrid | null>(null);
  /** Photos on hold that were passed: they stay there and would come again. */
  let passed: ReadonlySet<PhotoId> = new Set();
  let shownAt = 0;

  // The first page waits until the room for it is measured.
  $effect(() => {
    if (capacity > 0) untrack(() => photos.length === 0 && !done && void load());
  });

  async function load(): Promise<void> {
    if (!group) return;
    stage = "loading";
    const mine = ++turn;
    try {
      const size = capacity + passed.size;
      const page = await unwrap(commands.getReviewPage(list, group.tag, group.value, size));
      if (mine !== turn) return;
      const fresh = page.photos.filter((photo) => !passed.has(photo)).slice(0, capacity);
      remaining = page.remaining - passed.size;
      if (fresh.length === 0) return await finish(null);
      await show(fresh, new Map());
    } catch (error) {
      if (mine !== turn) return;
      sayError(error);
      onleave();
    }
  }

  async function show(next: PhotoId[], wrong: ReadonlyMap<PhotoId, ValueId | null>) {
    photos = next;
    marks = wrong;
    active = next[0] ?? null;
    done = null;
    stage = "asking";
    shownAt = performance.now();
    await tick();
    void grid?.focus();
  }

  /** The end of a question: the next one of the tag, or what comes after. */
  async function finish(sample: SampleResult | null): Promise<void> {
    if (at + 1 < groups.length) {
      [photos, marks] = [[], new Map()];
      at += 1;
      return load();
    }
    stage = "loading";
    const mine = ++turn;
    const all = await commands.listReviewGroups();
    if (mine !== turn) return;
    const others = all.status === "ok" ? all.data.filter((other) => other.list === list) : [];
    const here = groups.map((asked) => asked.value);
    const tags = byTag(
      others.filter((other) => !here.includes(other.value)),
      (id) => library.tag(id),
    );
    const next = list === "sample" ? tags[0]?.groups : tags[0]?.groups.slice(0, 1);
    [photos, marks] = [[], new Map()];
    done = { sample, next: next ?? null };
    stage = "asking";
  }

  // Marks

  const values = $derived(
    tag?.values.filter((v) => v.role !== "unknown" && (holds || v.id !== group?.value)) ?? [],
  );
  /** With one other value there is nothing to choose: wrong means that one. */
  const opposite = $derived(!holds && values.length === 1 ? values[0] : null);
  const labels = $derived(
    new Map(
      [...marks].map(([photo, id]) => {
        const label = id === null ? undefined : tag && findValue(tag, id)?.label;
        return [photo, label ?? "보류"];
      }),
    ),
  );
  function mark(photo: PhotoId, id: ValueId | null) {
    if (stage !== "asking") return;
    marks = new Map(marks).set(photo, id);
  }
  function toggle(photo: PhotoId) {
    if (stage !== "asking") return;
    active = photo;
    if (holds) return;
    if (marks.has(photo)) {
      const next = new Map(marks);
      next.delete(photo);
      marks = next;
    } else mark(photo, opposite?.id ?? null);
  }
  const picks = $derived(holds || !opposite);
  const chosen = $derived((active !== null && marks.get(active)) || null);
  const idle = $derived(
    holds || (active !== null && marks.has(active))
      ? null
      : marks.size > 0
        ? "표시한 사진을 고르면 맞는 값을 바꿀 수 있어요"
        : "틀린 사진을 누르면 맞는 값을 고를 수 있어요",
  );

  const right = $derived(holds ? 0 : photos.length - marks.size);
  /** "바다 22장, 산 1장, 보류 1장" */
  const result = $derived.by(() => {
    if (!tag || !value) return "";
    const counts = new Map<ValueId | null, number>();
    if (right > 0) counts.set(value.id, right);
    for (const id of marks.values()) counts.set(id, (counts.get(id) ?? 0) + 1);
    if (list === "sample") return `맞음 ${photoCount(right)}, 틀림 ${photoCount(marks.size)}`;
    const held = counts.get(null);
    counts.delete(null);
    if (held) counts.set(null, held);
    return [...counts]
      .map(([id, photos]) => {
        const other = id === null ? undefined : findValue(tag, id);
        return `${other ? reviewName(tag, other) : "보류"} ${photoCount(photos)}`;
      })
      .join(", ");
  });

  // Confirming and going back

  async function confirm() {
    // Two pages must not go by with one press.
    if (!group || stage !== "asking" || photos.length === 0) return;
    if (performance.now() - shownAt < 300) return;
    stage = "sending";
    undoes = false;
    const now = { at, answered, remaining };
    const total = { shown: answered.shown + photos.length, right: answered.right + right };
    // On the list of photos on hold these are the answered ones, and the rest stays.
    const wrong = [...marks].map(([photo, id]) => ({ photo, value: id }));
    const outcome = await attempt(
      commands.submitReview({
        list,
        tag: group.tag,
        value: group.value,
        shown: photos,
        wrong,
      }),
    );
    if (!outcome) return void (stage = "asking");
    [before, answered] = [now, total];
    if (holds) passed = new Set([...passed, ...photos.filter((photo) => !marks.has(photo))]);
    changedQuietly();
    if (undoes) return back();
    if (outcome.sample || outcome.remaining - passed.size <= 0)
      await finish(outcome.sample ?? null);
    else await load();
  }

  async function back() {
    if (!before) return;
    // The page on its way would come over the one that comes back.
    const interrupts = stage === "loading" || undoes;
    turn++;
    undoes = false;
    stage = "sending";
    const last = await attempt(commands.undoReview());
    if (!last) return interrupts ? load() : void (stage = "asking");
    ({ at, answered, remaining } = before);
    before = null;
    passed = new Set([...passed].filter((photo) => !last.shown.includes(photo)));
    library.changed(true);
    await show(last.shown, new Map(last.wrong.map((entry) => [entry.photo, entry.value ?? null])));
  }

  // Leaving

  const unfinished = $derived(stage === "asking" && marks.size > 0);
  onDestroy(() => turn++);
  $effect(() => {
    if (unfinished) return navigation.askBeforeLeaving((go) => (leaving = go));
  });
  const leave = () => (unfinished ? (leaving = onleave) : onleave());

  function keydown(event: KeyboardEvent) {
    if (leaving || navigation.viewer || isTyping(event)) return;
    const target = event.target as HTMLElement;
    const onPhoto = target.hasAttribute("data-photo");
    if (event.key === "Escape") leave();
    else if (event.ctrlKey && event.code === "KeyZ") {
      if (event.repeat) return;
      if (stage === "sending") undoes = true;
      else void back();
    } else if (event.key === "Enter" && !done && (onPhoto || !target.closest("button, a"))) {
      if (!event.repeat) void confirm();
    } else return;
    // Before the photo or the app takes the key for something else.
    event.preventDefault();
    event.stopPropagation();
  }

  async function beStricter() {
    if (!tag) return;
    const { id, name } = tag;
    const text = () => `${josa(name, "은/는")} 이제 꼼꼼히 달아요`;
    if (await change(commands.setStrictness(id, "strict"), text)) onleave();
  }
  function changeQuestion() {
    if (tag) navigation.tag = tag.id;
    navigation.open("tags");
  }

  const nextName = $derived.by(() => {
    const [first] = done?.next ?? [];
    const next = first && library.tag(first.tag);
    if (!first || !next) return "";
    if (list === "sample") return next.name;
    const found = findValue(next, first.value);
    return `${found ? reviewName(next, found) : next.name} ${photoCount(first.photos)}`;
  });
  const sampleSize = $derived(groups.reduce((sum, { photos }) => sum + photos, 0));
</script>

<svelte:window onkeydowncapture={keydown} />

{#if tag && value && group}
  {#if done}
    {const { sample, next } = $derived(done)}
    {const name = $derived(reviewName(tag, value))}
    {#snippet onward()}
      {#if next}
        <Button variant={sample?.warn ? "ghost" : "primary"} onclick={() => onnext(next)}>
          다음, {nextName}
        </Button>
      {/if}
      <Button onclick={onleave}>검토함으로</Button>
    {/snippet}
    <div class="done">
      {#if sample?.warn}
        <EmptyState
          icon={TriangleAlert}
          title="{tag.name} {photoCount(sample.checked)} 중 {photoCount(sample.wrong)}이 틀렸어요"
          text="더 확실할 때만 달게 하거나, 묻는 말을 고치면 나아질 수 있어요"
        >
          {#snippet actions()}
            {#if tag.strictness !== "strict"}
              <Button variant="primary" onclick={beStricter}>꼼꼼히로 바꾸기</Button>
            {/if}
            <Button onclick={changeQuestion}>기준 고치기</Button>
            <Button variant="ghost" onclick={() => (next ? onnext(next) : onleave())}>
              그대로 두기
            </Button>
          {/snippet}
        </EmptyState>
      {:else if sample}
        <EmptyState
          icon={Check}
          title="{josa(tag.name, '을/를')} 잘 달고 있어요"
          text="{photoCount(sample.checked)} 중 {photoCount(
            sample.checked - sample.wrong,
          )}이 맞았어요"
          actions={onward}
        />
      {:else if holds}
        <EmptyState icon={Check} title="보류한 사진을 모두 봤어요" actions={onward} />
      {:else}
        <EmptyState
          icon={Check}
          title="{name} 사진을 모두 확인했어요"
          text="{photoCount(answered.shown)} 중 {photoCount(answered.right)}이 {josa(
            name,
            '으로/로',
          )} 정해졌어요"
          actions={onward}
        />
      {/if}
      {#if before}
        <Button variant="ghost" icon={Undo} onclick={back}>직전 확인 취소 <Kbd>Ctrl Z</Kbd></Button>
      {/if}
    </div>
  {:else}
    <div class="session">
      <header>
        <div class="grow">
          <h1>
            {#if holds}{josa(tag.name, "은/는")} 무엇인가요?
            {:else}모두 {reviewQuestion(tag, value)}{/if}
          </h1>
          <p class="sub">
            {#if holds}
              사진마다 값을 골라 주세요. 고르지 않은 사진은 보류에 남아요
            {:else if list === "sample"}
              {tag.name}에서 무작위로 뽑은 {photoCount(sampleSize)} 중 {reviewName(tag, value)}
              {photoCount(group.photos)}이에요. 틀린 사진만 눌러 주세요
            {:else}
              틀린 사진만 눌러 주세요. 화면에 보이는 사진만 확정돼요
            {/if}. 확인해도 사진 파일은 바뀌지 않아요
          </p>
        </div>
        <span class="meta hint"><Kbd>V</Kbd> 누르고 있으면 크게 보여요</span>
        {#if list !== "sample"}<span class="sub">{photoCount(remaining)} 남음</span>{/if}
        <Button onclick={leave}>그만하기 <Kbd>Esc</Kbd></Button>
      </header>
      <div class="photos" aria-busy={stage !== "asking"}>
        <ReviewGrid
          bind:this={grid}
          bind:capacity
          bind:active
          label={reviewQuestion(tag, value)}
          {photos}
          wrong={labels}
          ontoggle={toggle}
          describe={(_, index) => `${index + 1}번째 사진`}
        />
      </div>
      {#if picks}
        <ValuePicker
          label="이 사진은 무엇인가요?"
          photo={active}
          {values}
          rest="보류"
          {chosen}
          {idle}
          onchoose={(id) => {
            if (active === null) return;
            mark(active, id);
            void grid?.focus();
          }}
        />
      {/if}
      {#if list === "sample"}
        <div class="notice">
          <Notice tone="unsure" title="3장 이상 틀리면 다 본 뒤에 고치는 방법을 알려 드려요" />
        </div>
      {/if}
      <footer>
        <Button
          variant="ghost"
          icon={Undo}
          disabled={!before || stage === "sending"}
          onclick={back}
        >
          직전 확인 취소 <Kbd>Ctrl Z</Kbd>
        </Button>
        <span class="sub end">{result}</span>
        <Button
          variant="primary"
          size="l"
          disabled={stage === "loading" || photos.length === 0}
          busy={stage === "sending" && "확인하는 중"}
          onclick={confirm}
        >
          {photoCount(photos.length)} 확인 <Kbd>Enter</Kbd>
        </Button>
      </footer>
    </div>
  {/if}
{:else}
  <div class="done">
    {#if library.error && library.tags.length === 0}
      <LoadProblem title="태그를 불러오지 못했어요" />
    {:else}
      <EmptyState icon={Check} title="이 질문은 이제 없어요">
        {#snippet actions()}<Button onclick={onleave}>검토함으로</Button>{/snippet}
      </EmptyState>
    {/if}
  </div>
{/if}

<ConfirmDialog
  open={leaving !== null}
  title="이 화면은 아직 확인하지 않았어요. 나갈까요?"
  text="여기서 표시한 {photoCount(marks.size)}은 남지 않아요"
  confirm="나가기"
  cancel="계속 확인하기"
  oncancel={() => (leaving = null)}
  onconfirm={() => {
    const go = leaving;
    leaving = null;
    go?.();
  }}
/>

<style>
  .session {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--page-x) var(--sp-3);
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  .hint {
    white-space: nowrap;
  }

  .photos {
    display: grid;
    flex: 1;
    min-height: 0;
    padding: 0 var(--page-x) var(--sp-3);
  }

  .notice {
    padding: var(--sp-3) var(--page-x);
  }

  footer {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding: var(--sp-3) var(--page-x) var(--sp-3) var(--sp-3);
    border-top: 1px solid var(--line);
  }

  .end {
    margin-left: auto;
  }

  .done {
    display: grid;
    grid-template-rows: 1fr auto;
    justify-items: center;
    height: 100%;
    padding-bottom: var(--sp-6);
  }

  @media (max-width: 1159px) {
    .hint {
      display: none;
    }
  }
</style>
