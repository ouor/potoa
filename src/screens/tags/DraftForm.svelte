<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import type { TagDefinition, TagKind, TagScope } from "$lib/api";
  import { library } from "$lib/app/library.svelte";
  import { trial } from "$lib/app/trial.svelte";
  import { photoCount } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import IconButton from "$lib/ui/IconButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import Segmented from "$lib/ui/Segmented.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import { tick } from "svelte";
  import CriteriaFields from "./CriteriaFields.svelte";
  import { definitionOf, isWayOut, MAX_VALUES, NONE, problemsOf, sameQuestion } from "./definition";
  import { maker } from "./maker.svelte";

  /** The parts of a tag: name, kind of answer, question and photos. */
  const definition = $derived(maker.definition);
  const change = (part: Partial<TagDefinition>) => maker.change({ ...definition, ...part });

  // What is missing is said once a field was left, and at once where something is wrong.
  let left = $state.raw(new Set<string>());
  const leave = (field: string) => (left = new Set(left).add(field));
  const all = $derived(problemsOf(definition, library.tags, maker.tag));
  const problems = $derived({
    ...Object.fromEntries(
      Object.entries(all).filter(([field]) => field === "together" || left.has(field)),
    ),
    ...maker.refused,
  });
  const valid = $derived(Object.keys(all).length === 0 && Object.keys(maker.refused).length === 0);
  const missing = $derived.by(() => {
    const fields = Object.keys({ ...all, ...maker.refused });
    if (fields.length === 0) return null;
    if (fields.includes("name")) return "이름을 고치면";
    if (fields.includes("question")) return "묻는 말을 고치면";
    return fields.some((field) => field === "together" || field.endsWith("criterion"))
      ? "기준을 고치면"
      : "값을 고치면";
  });
  const onlyWords = $derived(
    maker.existing && !!maker.tag && sameQuestion(definition, definitionOf(maker.tag)),
  );

  /** Kept, so that looking at the other kind loses nothing. */
  let kept: TagDefinition["values"] = [];
  function setKind(kind: TagKind) {
    if (kind === definition.kind) return;
    const values = kept;
    kept = definition.values;
    const fresh = kind === "choice" ? ["", ""] : [];
    change({
      kind,
      values:
        values.length > 0
          ? values
          : fresh.map((label) => ({ label, criterion: isWayOut(label) ? label : "" })),
    });
  }

  let list = $state<HTMLElement | null>(null);
  const own = $derived(definition.values.filter((value) => !isWayOut(value.label)).length);
  async function addValue() {
    const { values } = definition;
    // Before "해당 없음", which stays last.
    const at = values.findIndex((value) => isWayOut(value.label));
    const index = at < 0 ? values.length : at;
    change({ values: values.toSpliced(index, 0, { label: "", criterion: "" }) });
    await tick();
    list?.querySelectorAll<HTMLInputElement>("input")[index]?.focus();
  }
  function setLabel(index: number, label: string) {
    const values = definition.values.map((value, i) => (i === index ? { ...value, label } : value));
    change({ values });
  }
  function removeValue(index: number) {
    change({ values: definition.values.toSpliced(index, 1) });
    left = new Set([...left].filter((field) => !field.startsWith("values.")));
  }
  const stored = $derived(maker.existing ? (maker.tag?.values.length ?? 0) : 0);
</script>

{#snippet wayOut(label: string)}
  <div class="fixed">
    {label}
    <span class="meta">어느 값에도 맞지 않는 사진이 갈 곳이라 지울 수 없어요</span>
  </div>
{/snippet}

<div class="title">
  <h1>{maker.existing ? "태그를 고칠까요?" : "이런 태그를 만들까요?"}</h1>
  {#if !maker.failed && !maker.existing}
    <p class="sub">마음에 안 드는 곳은 바로 고치세요</p>
  {/if}
</div>
{#if maker.failed}
  <Notice title="초안을 만들지 못했어요. 직접 적어 주세요" />
{/if}

<form
  onsubmit={(event) => {
    event.preventDefault();
    if (valid && !maker.busy) void maker.tryIt();
  }}
>
  <div class="two">
    <TextField
      label="이름"
      bind:value={() => definition.name, (name) => change({ name })}
      error={problems.name}
      onblur={() => leave("name")}
    />
    <div class="field">
      <span>답하는 방법</span>
      {#if maker.existing}
        <p class="sub">{definition.kind === "yesNo" ? "예 / 아니오" : "여러 값 중 하나"}</p>
      {:else}
        <Segmented
          label="답하는 방법"
          options={[
            { value: "yesNo", label: "예 / 아니오" },
            { value: "choice", label: "여러 값 중 하나" },
          ]}
          value={definition.kind}
          onchange={setKind}
        />
      {/if}
    </div>
  </div>

  {#if definition.kind === "choice"}
    <div class="field" bind:this={list}>
      <span>값</span>
      {#each definition.values as { label }, i (i)}
        {#if isWayOut(label)}
          {@render wayOut(label)}
        {:else}
          <div class="value">
            <TextField
              aria-label="{i + 1}번째 값"
              bind:value={() => label, (text) => setLabel(i, text)}
              error={problems[`values.${i}`]}
              onblur={() => leave(`values.${i}`)}
            />
            <IconButton
              icon={X}
              label="{label || `${i + 1}번째 값`} 지우기"
              disabled={own <= 2}
              onclick={() => removeValue(i)}
            />
          </div>
        {/if}
      {/each}
      {#if !definition.values.some((value) => isWayOut(value.label))}{@render wayOut(NONE)}{/if}
      {#if problems.values}<p class="problem">{problems.values}</p>{/if}
      <div class="line">
        <Button
          size="s"
          icon={Plus}
          disabled={own >= MAX_VALUES}
          onclick={(event) => {
            event.preventDefault();
            void addValue();
          }}
        >
          값 추가
        </Button>
        <span class="meta">2개에서 {MAX_VALUES}개까지</span>
      </div>
      {#if stored > 0}
        <p class="meta">직접 확인한 사진이 있는 값은 지울 수 없어요</p>
      {/if}
    </div>
  {/if}

  <CriteriaFields {definition} {problems} onchange={(next) => maker.change(next)} onleave={leave} />

  <div class="field">
    <span>어떤 사진에서 볼까요?</span>
    <Segmented
      label="어떤 사진에서 볼까요?"
      options={[
        { value: "ordinaryPhotos", label: "일반 사진만" },
        { value: "everything", label: "스크린샷·문서까지" },
      ]}
      value={definition.scope}
      onchange={(scope: TagScope) => change({ scope })}
    />
  </div>

  <div class="line">
    <Button
      type="submit"
      variant="primary"
      disabled={!valid || trial.running}
      busy={maker.busy && "준비하는 중"}
    >
      {onlyWords ? "저장" : `${photoCount(trial.size)}으로 시험하기`}
    </Button>
    <span class="meta" role="status">
      {#if missing}
        {missing} {onlyWords ? "저장할" : "시험할"} 수 있어요
      {:else if trial.running}
        지금 하는 시험이 끝나면 누를 수 있어요
      {/if}
    </span>
  </div>
</form>

<style>
  .title {
    display: grid;
    gap: var(--sp-2);
  }

  form {
    display: grid;
    gap: var(--sp-5);
    padding: var(--sp-5);
    border: 1px solid var(--line);
    border-radius: var(--r-l);
  }

  .two {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: var(--sp-4);
  }

  .field {
    display: grid;
    align-content: start;
    justify-items: start;
    gap: 6px;
  }

  .field > span {
    font-weight: var(--fw-medium);
  }

  .value {
    display: grid;
    grid-template-columns: minmax(0, 280px) auto;
    gap: var(--sp-2);
  }

  .fixed {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: var(--h-m);
    padding-left: var(--sp-3);
  }

  .problem {
    color: var(--danger);
    font-size: var(--fs-13);
  }

  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
</style>
