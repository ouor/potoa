<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import CircleHelp from "@lucide/svelte/icons/circle-question-mark";
  import Plus from "@lucide/svelte/icons/plus";
  import { commands, type Tag } from "$lib/api";
  import { attempt, library } from "$lib/app/library.svelte";
  import { change } from "$lib/app/changes";
  import LoadProblem from "$lib/app/LoadProblem.svelte";
  import { settings } from "$lib/app/settings.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { trial } from "$lib/app/trial.svelte";
  import { count, josa, photoCount, valuesText } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Switch from "$lib/ui/Switch.svelte";
  import ApplyScope from "./ApplyScope.svelte";
  import { maker } from "./maker.svelte";
  import TagSettings from "./TagSettings.svelte";
  import { isOutdated, isSeparate, MANY, progressOf } from "./status";
  import { tagsView } from "./view.svelte";

  /** S4: all tags on the left, the settings of one on the right. */
  trial.follow();
  void maker.restore();

  const drafts = $derived(library.tags.filter((tag) => tag.draft));
  // Tags in use first, as they were made otherwise.
  const tags = $derived(
    library.tags
      .filter((tag) => !tag.draft)
      .sort((a, b) => Number(b.enabled) - Number(a.enabled) || a.id - b.id),
  );
  /** Turning a tag on moves it, so the order stays while the screen is open. */
  let order = $state.raw<number[]>([]);
  $effect(() => {
    const ids = tags.map((tag) => tag.id);
    if (ids.length !== order.length || ids.some((id) => !order.includes(id))) order = ids;
  });
  const rows = $derived(order.flatMap((id) => tags.find((tag) => tag.id === id) ?? []));
  const chosen = $derived(
    rows.find((tag) => tag.id === tagsView.tag) ??
      rows.find((tag) => tag.enabled && !tag.alwaysOn) ??
      rows[0],
  );

  let applying = $state.raw<Tag | null>(null);
  let dialog = $state(false);
  function apply(tag: Tag) {
    applying = tag;
    dialog = true;
  }

  async function toggle(tag: Tag, on: boolean) {
    const name = josa(tag.name, "을/를");
    const waiting = tag.counts.toReview;
    const more = on && waiting > 0 ? `. 확인할 태그 ${count(waiting)}개가 검토함에 들어갔어요` : "";
    await change(commands.setTagEnabled(tag.id, on), () =>
      on ? `${name} 켰어요${more}` : `${name} 껐어요. 결과는 그대로 남아 있어요`,
    );
  }

  async function tryTag(tag: Tag) {
    if (await trial.start(tag.id)) tagsView.openTrial(tag.id);
  }
  function resume(tag: Tag) {
    const isGoingOn = maker.id === tag.id;
    if (!isGoingOn && trial.has(tag.id)) return tagsView.openTrial(tag.id);
    maker.resume(tag);
    tagsView.openNew();
  }
  function makeNew() {
    maker.begin();
    tagsView.openNew();
  }
  function discard() {
    const bringBack = maker.discard();
    say("만들던 태그를 지웠어요", { label: "취소", run: bringBack });
  }
  let deleting = $state.raw<Tag | null>(null);
  async function remove() {
    const tag = deleting;
    deleting = null;
    if (!tag || (await attempt(commands.deleteTag(tag.id))) === undefined) return;
    library.changed(true);
    say(`‘${tag.name}’${josa.pick(tag.name, "을/를")} 지웠어요`);
  }
  const leave = (go: () => void) => tagsView.leave(go);

  const helpOf = (tag: Tag) => {
    if (tag.alwaysOn) return "다른 태그의 바탕이라 끌 수 없어요";
    return tag.builtin ? valuesText(tag) : "내가 만든 태그";
  };
  /** A trial that is running, or whose result was not applied: it goes on above the list. */
  const open = $derived.by(() => {
    const { overview, job } = trial;
    if (job) {
      // The trial of a tag that is being made has its own line.
      if (drafts.some((tag) => tag.id === maker.id)) return null;
      const title = `${photoCount(job.total ?? trial.size)}으로 시험하고 있어요`;
      return { title, text: "", button: "진행 보기", tag: null };
    }
    if (!overview?.finished) return null;
    const analysis = library.jobs?.jobs.some((each) => each.kind === "tags");
    // Photos added later are analysed from the photos screen; this is about the first time.
    if (settings.current?.setupStep && overview.remaining > 0 && !analysis)
      return {
        title: `${photoCount(trial.size)} 시험이 끝났어요`,
        text: `결과를 보고 남은 ${photoCount(overview.remaining)}에 적용하세요`,
        button: "시험 결과 보기",
        tag: null,
      };
    const waiting = tags.find(
      (tag) => isSeparate(tag) && tag.applied === "later" && trial.has(tag.id),
    );
    if (!waiting) return null;
    return {
      title: waiting.name,
      text: "시험이 끝났어요. 아직 시험한 사진에만 달려 있어요",
      button: "시험 결과 보기",
      tag: waiting.id,
    };
  });
  const hasTrial = $derived((trial.overview?.tags.length ?? 0) > 0 || trial.running);
</script>

<div class="screen">
  <header>
    <div class="grow">
      <h1>태그</h1>
      <p class="sub">
        켠 태그로 사진을 찾을 수 있어요. 기본 태그는 꺼 둬도 함께 분석하니 켜면 바로 쓸 수 있어요
      </p>
    </div>
    {#if hasTrial && !open}
      <Button variant="ghost" onclick={() => leave(() => tagsView.openTrial(null))}>
        시험 결과 보기
      </Button>
    {/if}
    <Button variant="primary" icon={Plus} onclick={() => leave(makeNew)}>새 태그 만들기</Button>
  </header>
  {#if library.error && library.tags.length === 0}
    <div class="problem"><LoadProblem title="태그를 불러오지 못했어요" /></div>
  {/if}
  <div class="split">
    <ul aria-label="태그 목록">
      {#if open}
        <li class="draft">
          <div class="name">
            <b>{open.title}</b>
            {#if open.text}<span class="meta">{open.text}</span>{/if}
          </div>
          <Button size="s" onclick={() => leave(() => tagsView.openTrial(open.tag))}>
            {open.button}
          </Button>
        </li>
      {/if}
      {#if maker.unsaved}
        <li class="draft">
          <div class="name">
            <b>{maker.definition.name || "이름 없는 태그"}</b>
            <span class="meta">만드는 중인 태그. 아직 시험하지 않았어요</span>
          </div>
          <div class="buttons">
            <Button size="s" variant="ghost" onclick={discard}>지우기</Button>
            <Button size="s" onclick={() => leave(() => tagsView.openNew())}>이어서 만들기</Button>
          </div>
        </li>
      {/if}
      {#each drafts as tag (tag.id)}
        <li class="draft">
          <div class="name">
            <b>{tag.name}</b>
            <span class="meta">
              만드는 중인 태그. {trial.has(tag.id) ? "시험이 끝났어요" : "아직 시험하지 않았어요"}
            </span>
          </div>
          <div class="buttons">
            <Button size="s" variant="ghost" onclick={() => (deleting = tag)}>지우기</Button>
            <Button size="s" onclick={() => leave(() => resume(tag))}>이어서 만들기</Button>
          </div>
        </li>
      {/each}
      {#each rows as tag (tag.id)}
        {const { analyzed, total, share } = $derived(progressOf(tag))}
        {const outdated = $derived(isOutdated(tag))}
        {const untried = $derived(
          tag.enabled &&
            isSeparate(tag) &&
            tag.applied !== "everything" &&
            trial.overview !== null &&
            !trial.has(tag.id),
        )}
        <li class={{ on: tag.id === chosen?.id }}>
          <Switch
            checked={tag.enabled}
            disabled={tag.alwaysOn}
            label={tag.name}
            onchange={(on) => toggle(tag, on)}
          />
          <button
            class="open"
            aria-current={tag.id === chosen?.id ? "true" : undefined}
            aria-label="{tag.name} 설정"
            onclick={() => tag.id !== chosen?.id && leave(() => (tagsView.tag = tag.id))}
          ></button>
          <div class="name">
            <b>{tag.name}</b>
            <span class="meta ellipsis">{helpOf(tag)}</span>
          </div>
          <span class="meta progress">
            {#if !tag.enabled}
              꺼짐
            {:else if untried}
              {outdated ? "이전 기준" : "시험 전"}
              <LinkButton disabled={trial.running} onclick={() => leave(() => tryTag(tag))}>
                시험하기
              </LinkButton>
            {:else if outdated}
              이전 기준
              <LinkButton onclick={() => leave(() => apply(tag))}>다시 계산</LinkButton>
            {:else if analyzed === 0}
              분석 전
            {:else}
              {count(analyzed)} / {photoCount(total)}
            {/if}
          </span>
          <span class={["share", share > MANY ? "many" : "meta"]}>
            {#if tag.enabled && analyzed > 0}
              {#if share > MANY}<CircleHelp size={16} strokeWidth={1.75} />{/if}
              확인할 태그 {count(tag.counts.toReview)}개
            {/if}
          </span>
          <ChevronRight size={18} strokeWidth={1.75} />
        </li>
      {/each}
    </ul>
    {#if chosen}
      <aside aria-label="{chosen.name} 설정">
        {#key chosen.id}
          <TagSettings tag={chosen} onapply={() => apply(chosen)} />
        {/key}
      </aside>
    {/if}
  </div>
</div>

<ApplyScope
  open={dialog}
  tags={applying ? [applying] : []}
  onclose={() => (dialog = false)}
  ondone={() => (dialog = false)}
/>

<ConfirmDialog
  open={deleting !== null}
  title="만들던 태그를 지울까요?"
  text="시험하며 직접 답한 것도 사라져요"
  confirm="지우기"
  cancel="취소"
  variant="danger"
  oncancel={() => (deleting = null)}
  onconfirm={remove}
/>

<style>
  .problem {
    padding: 0 var(--page-x) var(--sp-4);
  }

  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  header {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-6) var(--page-x) var(--sp-4);
  }

  .grow {
    flex: 1;
  }

  .split {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(0, 1fr) 380px;
    min-height: 0;
    border-top: 1px solid var(--line);
  }

  ul {
    overflow: auto;
  }

  li {
    position: relative;
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr) 150px 140px 18px;
    align-items: center;
    gap: var(--sp-3);
    min-height: 60px;
    padding: var(--sp-2) var(--page-x);
    border-bottom: 1px solid var(--line);
  }

  .draft {
    grid-template-columns: minmax(0, 1fr) auto;
    background: var(--accent-soft);
  }

  .buttons {
    display: flex;
    gap: var(--sp-2);
  }

  .on,
  li:not(.draft):hover {
    background: var(--surface-1);
  }

  /* The whole row opens the settings; the switch and the links lie above it. */
  .open {
    position: absolute;
    inset: 0;
    border: 0;
    background: none;
  }

  .open:focus-visible {
    outline-offset: -3px;
  }

  li > :global(:not(.open, .name, svg, .share, .progress)),
  .progress :global(button) {
    position: relative;
    z-index: 1;
  }

  .name {
    display: grid;
    pointer-events: none;
  }

  .progress {
    pointer-events: none;
  }

  .progress :global(button) {
    pointer-events: auto;
  }

  .share {
    display: inline-flex;
    justify-content: end;
    white-space: nowrap;
    align-items: center;
    gap: var(--sp-1);
    pointer-events: none;
  }

  .share :global(svg) {
    flex: none;
  }

  .many {
    color: var(--unsure);
  }

  li > :global(svg) {
    pointer-events: none;
  }

  aside {
    overflow: auto;
    border-left: 1px solid var(--line);
  }

  @media (max-width: 1159px) {
    .split {
      grid-template-columns: minmax(0, 1fr) 340px;
    }

    li:not(.draft) {
      grid-template-columns: 44px minmax(0, 1fr) 144px 18px;
    }

    .progress {
      display: none;
    }
  }
</style>
