<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  type Props = Omit<HTMLInputAttributes, "value" | "size"> & {
    /** Above the field; use `aria-label` instead when the place says it already. */
    label?: string;
    value: string;
    /** Why the value cannot be used. */
    error?: string | null;
    help?: string;
    /** Inside the field after the value, such as "년". */
    unit?: string;
    size?: "m" | "l";
    ref?: HTMLInputElement | null;
  };
  let {
    label,
    value = $bindable(),
    error,
    help,
    unit,
    size = "m",
    ref = $bindable(null),
    ...rest
  }: Props = $props();
  const id = $props.id();
</script>

<div class="field">
  {#if label}<label for={id}>{label}</label>{/if}
  <div class={["box", size, { bad: error, readonly: rest.readonly }]}>
    <input
      {id}
      type="text"
      autocomplete="off"
      spellcheck="false"
      {...rest}
      bind:this={ref}
      bind:value
      aria-invalid={error ? true : undefined}
      aria-describedby={error || help ? `${id}-note` : undefined}
    />
    {#if unit}<span class="sub">{unit}</span>{/if}
  </div>
  {#if error || help}
    <span id="{id}-note" class={error ? "error" : "meta"}>{error || help}</span>
  {/if}
</div>

<style>
  .field {
    display: grid;
    gap: 6px;
  }

  label {
    font-weight: var(--fw-medium);
  }

  .box {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    height: var(--h-m);
    padding: 0 var(--sp-3);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-m);
    background: var(--bg);
  }

  .l {
    height: var(--h-l);
    font-size: var(--fs-16);
  }

  .box:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }

  .bad {
    border-color: var(--danger);
  }

  .readonly {
    border-color: var(--line);
    background: var(--surface-1);
  }

  input {
    flex: 1;
    width: 100%;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    outline: 0;
    background: none;
  }

  input::placeholder {
    color: var(--text-3);
  }

  .error {
    color: var(--danger);
    font-size: var(--fs-13);
    line-height: var(--lh-13);
  }
</style>
