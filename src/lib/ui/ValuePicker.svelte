<script lang="ts">
  import { isTyping } from "$lib/app/keys";
  import { pictureUrl, type PhotoId, type ValueId } from "$lib/api";
  import { RadioGroup } from "bits-ui";
  import Kbd from "./Kbd.svelte";

  type Props = {
    label: string;
    /** What is asked about, small before the question. */
    photo?: PhotoId | null;
    values: { id: ValueId; label: string }[];
    /** The last choice, on key 0: "보류" in the review, "모르겠음" in a trial. */
    rest: string;
    /** `null`: the last choice. */
    chosen: ValueId | null;
    onchoose: (value: ValueId | null) => void;
    /** Nothing is marked yet. The line stays, so that the photos do not move. */
    idle?: string | null;
  };
  let { label, photo = null, values, rest, chosen, onchoose, idle = null }: Props = $props();

  const options = $derived([
    ...values.map(({ id, label }, i) => ({ id, label, key: i < 9 ? `${i + 1}` : null })),
    { id: null, label: rest, key: "0" },
  ]);

  function keydown(event: KeyboardEvent) {
    if (idle || event.ctrlKey || event.altKey || isTyping(event)) return;
    const key = /^(?:Digit|Numpad)(\d)$/.exec(event.code)?.[1];
    const option = options.find((candidate) => candidate.key === key);
    if (!key || !option) return;
    event.preventDefault();
    onchoose(option.id);
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="picker">
  {#if idle}
    <span class="sub idle">{idle}</span>
  {:else}
    {#if photo !== null}<img src={pictureUrl("tile", photo)} alt="" />{/if}
    <b>{label}</b>
    <RadioGroup.Root
      bind:value={() => String(chosen), (next) => onchoose(next === "null" ? null : Number(next))}
      orientation="horizontal"
      aria-label={label}
      class="picker-values"
    >
      {#each options as option (option.id)}
        <RadioGroup.Item value={String(option.id)} class="picker-value">
          {option.label}
          {#if option.key}<Kbd>{option.key}</Kbd>{/if}
        </RadioGroup.Item>
      {/each}
    </RadioGroup.Root>
  {/if}
</div>

<style>
  .picker {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 57px;
    padding: 10px var(--page-x);
    border-top: 1px solid var(--line);
    background: var(--surface-1);
  }

  img {
    width: 48px;
    height: 36px;
    border-radius: var(--r-photo);
    object-fit: cover;
  }

  .idle {
    padding: 7px 0;
  }

  :global(.picker-values) {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  :global(.picker-value) {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    height: var(--h-m);
    padding: 0 var(--sp-3);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-m);
    background: var(--bg);
    font-weight: var(--fw-medium);
  }

  :global(.picker-value[data-state="checked"]) {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
