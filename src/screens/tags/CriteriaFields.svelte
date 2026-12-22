<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import type { TagDefinition } from "$lib/api";
  import TextArea from "$lib/ui/TextArea.svelte";
  import { Accordion } from "bits-ui";
  import { criteriaOf, type Problems } from "./definition";

  /** The question of a tag and what each value means: all the model reads. */
  type Props = {
    definition: TagDefinition;
    onchange: (definition: TagDefinition) => void;
    problems: Problems;
    onleave?: (field: string) => void;
  };
  let { definition, onchange, problems, onleave }: Props = $props();

  const criteria = $derived(criteriaOf(definition));
  function setCriterion(index: number, criterion: string) {
    const values = criteria.map((value, i) => (i === index ? { ...value, criterion } : value));
    const isEmpty = definition.kind === "yesNo" && values.every((v) => v.criterion.trim() === "");
    onchange({ ...definition, values: isEmpty ? [] : values });
  }
  // The first is open, so that one sees what the others hold.
  let open = $state("0");
</script>

<TextArea
  label="AI에게 묻는 말"
  rows={2}
  bind:value={() => definition.question, (question) => onchange({ ...definition, question })}
  error={problems.question}
  help="AI가 사진을 볼 때 이 말을 읽고 답해요"
  onblur={() => onleave?.("question")}
/>

{#if definition.kind === "yesNo"}
  {#each criteria as { criterion }, i (i)}
    <TextArea
      label={i === 0 ? "이런 사진이면 ‘예’" : "이런 사진이면 ‘아니오’"}
      rows={2}
      placeholder={i === 0 ? "비워 두면 묻는 말로만 판단해요" : ""}
      bind:value={() => criterion, (text) => setCriterion(i, text)}
      error={problems[`values.${i}.criterion`]}
      onblur={() => onleave?.(`values.${i}.criterion`)}
    />
  {/each}
{:else}
  <Accordion.Root type="single" bind:value={open} class="criteria">
    {#each criteria as { label, criterion }, i (i)}
      <Accordion.Item value={String(i)}>
        <Accordion.Header>
          {#snippet child({ props })}
            <h3 {...props}>
              <Accordion.Trigger class="criterion">
                <span class="grow">{label || `${i + 1}번째 값`}</span>
                <ChevronDown size={18} strokeWidth={1.75} />
              </Accordion.Trigger>
            </h3>
          {/snippet}
        </Accordion.Header>
        <Accordion.Content>
          <div class="content">
            <TextArea
              aria-label="{label || `${i + 1}번째 값`}의 기준"
              rows={2}
              bind:value={() => criterion, (text) => setCriterion(i, text)}
              error={problems[`values.${i}.criterion`]}
              onblur={() => onleave?.(`values.${i}.criterion`)}
            />
          </div>
        </Accordion.Content>
      </Accordion.Item>
    {/each}
  </Accordion.Root>
{/if}
<!-- Always there, so that a screen reader says it when it comes. -->
<p class="together" role="status">{problems.together}</p>

<style>
  .together {
    color: var(--danger);
    font-size: var(--fs-13);
  }

  .together:empty {
    display: none;
  }

  :global(.criteria) {
    border-top: 1px solid var(--line);
  }

  :global(.criteria > *) {
    border-bottom: 1px solid var(--line);
  }

  h3 {
    font-size: var(--fs-14);
    line-height: var(--lh-14);
  }

  :global(.criterion) {
    display: flex;
    align-items: center;
    width: 100%;
    min-height: var(--h-l);
    padding: 0;
    border: 0;
    background: none;
    font-weight: var(--fw-medium);
    text-align: start;
  }

  .grow {
    flex: 1;
  }

  :global(.criterion > svg) {
    color: var(--text-2);
    transition: rotate var(--t-fast) var(--ease);
  }

  :global(.criterion[data-state="open"] > svg) {
    rotate: 180deg;
  }

  .content {
    padding: 0 1px var(--sp-3);
  }
</style>
