<script lang="ts">
  import { AlertDialog } from "bits-ui";
  import type { Snippet } from "svelte";
  import Button from "./Button.svelte";

  type Props = {
    open: boolean;
    /** Closed without doing anything, also with Esc. */
    oncancel: () => void;
    onconfirm: () => void;
    title: string;
    text?: string;
    confirm: string;
    cancel?: string;
    /** `write` when it changes the user's files, `danger` when something is lost. */
    variant?: "primary" | "write" | "danger";
    children?: Snippet;
  };
  let {
    open,
    oncancel,
    onconfirm,
    title,
    text,
    confirm,
    cancel = "취소",
    variant = "primary",
    children,
  }: Props = $props();
  let safe = $state<HTMLElement | null>(null);
</script>

<!-- The look comes from Dialog.svelte's global classes. -->
<AlertDialog.Root bind:open={() => open, (next) => next || oncancel()}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="scrim" />
    <AlertDialog.Content
      class="dialog"
      onOpenAutoFocus={(event) => {
        event.preventDefault();
        safe?.focus();
      }}
    >
      <AlertDialog.Title level={2}>
        {#snippet child({ props })}<h2 {...props}>{title}</h2>{/snippet}
      </AlertDialog.Title>
      {#if text}
        <AlertDialog.Description>
          {#snippet child({ props })}<p {...props} class="sub">{text}</p>{/snippet}
        </AlertDialog.Description>
      {/if}
      {@render children?.()}
      <div class="actions">
        <Button bind:ref={safe} onclick={oncancel}>{cancel}</Button>
        <Button {variant} onclick={onconfirm}>{confirm}</Button>
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>
