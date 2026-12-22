<script lang="ts">
  import CircleHelp from "@lucide/svelte/icons/circle-question-mark";
  import Info from "@lucide/svelte/icons/info";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import X from "@lucide/svelte/icons/x";
  import type { Component, Snippet } from "svelte";
  import IconButton from "./IconButton.svelte";

  type Props = {
    tone?: "info" | "unsure" | "danger";
    icon?: Component<{ size?: number; strokeWidth?: number }>;
    title: string;
    text?: string;
    /** Up to three buttons. */
    actions?: Snippet;
    onclose?: () => void;
  };
  let { tone = "info", icon, title, text, actions, onclose }: Props = $props();
  const icons = { info: Info, unsure: CircleHelp, danger: TriangleAlert };
  const Icon = $derived(icon ?? icons[tone]);
</script>

<div class={["notice", tone]} role={tone === "danger" ? "alert" : undefined}>
  <span class="icon"><Icon size={18} strokeWidth={1.75} /></span>
  <div class="text">
    {#if text}<b>{title}</b>
      <div>{text}</div>{:else}{title}{/if}
  </div>
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
  {#if onclose}
    <IconButton icon={X} label="안내 닫기" size="s" quiet onclick={onclose} />
  {/if}
</div>

<style>
  .notice {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 6px 6px 6px 14px;
    border-radius: var(--r-m);
    background: var(--surface-1);
  }

  .icon {
    display: flex;
    flex: none;
    color: var(--text-2);
  }

  .unsure {
    background: var(--unsure-soft);
  }

  .unsure .icon {
    color: var(--unsure);
  }

  .danger {
    background: var(--danger-soft);
  }

  .danger .icon {
    color: var(--danger);
  }

  .text {
    flex: 1;
    padding: var(--sp-1) 0;
  }

  .actions {
    display: flex;
    flex: none;
    gap: var(--sp-2);
  }

  /* On a tinted background the secondary button needs its own ground. */
  .actions :global(.button.secondary) {
    background: var(--raised);
  }

  .actions :global(.button.secondary:hover) {
    background: var(--surface-3);
  }
</style>
