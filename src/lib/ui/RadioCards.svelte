<script lang="ts" generics="Value extends string">
  import { RadioGroup } from "bits-ui";

  type Option = {
    value: Value;
    label: string;
    help?: string;
    /** On the right, such as a count or a duration. */
    detail?: string;
    /** A smaller line below `detail`. */
    detailHelp?: string;
    /** Can still be reached with the arrow keys, so that `help` can say why. */
    disabled?: boolean;
  };
  type Props = {
    label: string;
    options: Option[];
    /** `null`: nothing chosen yet. */
    value: Value | null;
    onchange: (value: Value) => void;
  };
  let { label, options, value, onchange }: Props = $props();

  function choose(next: string) {
    const option = options.find((candidate) => candidate.value === next);
    if (option && !option.disabled) onchange(option.value);
  }
</script>

<RadioGroup.Root bind:value={() => value ?? "", choose} aria-label={label} class="radio-cards">
  {#each options as option (option.value)}
    <RadioGroup.Item value={option.value} aria-disabled={option.disabled}>
      {#snippet child({ props })}
        <button {...props} class="card">
          <span class="dot"></span>
          <span class="text">
            <b>{option.label}</b>
            {#if option.help}<span class="meta">{option.help}</span>{/if}
          </span>
          {#if option.detail}
            <span class="sub detail">
              {option.detail}
              {#if option.detailHelp}<span class="meta">{option.detailHelp}</span>{/if}
            </span>
          {/if}
        </button>
      {/snippet}
    </RadioGroup.Item>
  {/each}
</RadioGroup.Root>

<style>
  :global(.radio-cards) {
    display: grid;
    gap: var(--sp-2);
  }

  .card {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--line);
    border-radius: var(--r-m);
    background: none;
    text-align: start;
  }

  .card[data-state="checked"] {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .card[aria-disabled="true"] {
    color: var(--text-3);
    cursor: default;
  }

  .dot {
    flex: none;
    width: 20px;
    height: 20px;
    margin-top: 1px;
    border: 1.5px solid var(--line-strong);
    border-radius: 50%;
  }

  .card[data-state="checked"] .dot {
    border: 6px solid var(--accent);
  }

  .text {
    flex: 1;
  }

  .detail {
    text-align: end;
    white-space: nowrap;
  }

  .meta {
    display: block;
  }
</style>
