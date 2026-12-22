<script lang="ts">
  import type { Component, Snippet } from "svelte";

  type Props = {
    icon: Component<{ size?: number; strokeWidth?: number }>;
    title: string;
    text?: string;
    /** Up to two buttons. */
    actions?: Snippet;
    /** A small line below the buttons. */
    note?: Snippet;
  };
  let { icon: Icon, title, text, actions, note }: Props = $props();
</script>

<div class="empty">
  <Icon size={32} strokeWidth={1.75} />
  <h2>{title}</h2>
  {#if text}<p class="sub">{text}</p>{/if}
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
  {#if note}<div class="note meta">{@render note()}</div>{/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    max-width: 520px;
    margin: auto;
    padding: var(--sp-8);
    text-align: center;
    text-wrap: balance;
  }

  .actions {
    display: flex;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }

  .note {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
</style>
