<script lang="ts">
  import { commands, unwrap, type License } from "$lib/api";
  import Button from "$lib/ui/Button.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import { Accordion } from "bits-ui";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";

  /** Everything the app is made of, with the full texts (SET-8). */
  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  let licenses = $state.raw<License[] | null>(null);
  let failed = $state(false);
  let text = $state("");
  // Over a megabyte, so only when it is looked at.
  $effect(() => {
    if (!open || licenses) return;
    unwrap(commands.listLicenses()).then(
      (all) => (licenses = all),
      () => (failed = true),
    );
  });
  const shown = $derived(
    (licenses ?? []).filter(({ name, license }) =>
      `${name} ${license}`.toLowerCase().includes(text.trim().toLowerCase()),
    ),
  );
</script>

<Dialog {open} {onclose} title="라이선스" wide>
  {#if failed}
    <p>목록을 불러오지 못했어요. 창을 닫고 다시 열어 주세요</p>
  {:else if !licenses}
    <p class="sub">불러오는 중</p>
  {:else}
    <TextField label="이름이나 라이선스로 찾기" bind:value={text} />
    <Accordion.Root type="single" class="licenses">
      {#each shown as license, i (`${license.name} ${license.version} ${i}`)}
        <Accordion.Item value={`${license.name} ${license.version} ${i}`}>
          <Accordion.Header level={3}>
            <Accordion.Trigger class="license">
              <b class="ellipsis">{license.name}</b>
              <span class="sub">{license.version}</span>
              <span class="sub end">{license.license}</span>
              <ChevronDown size={16} strokeWidth={1.75} />
            </Accordion.Trigger>
          </Accordion.Header>
          <Accordion.Content>
            {#snippet child({ props, open: isOpen })}
              {#if isOpen}<pre {...props}>{license.text}</pre>{/if}
            {/snippet}
          </Accordion.Content>
        </Accordion.Item>
      {:else}
        <p class="sub">찾는 이름이 없어요</p>
      {/each}
    </Accordion.Root>
  {/if}
  {#snippet actions()}
    <Button onclick={onclose}>닫기</Button>
  {/snippet}
</Dialog>

<style>
  :global(.licenses) {
    overflow: auto;
    height: 420px;
    border-top: 1px solid var(--line);
  }

  :global(.licenses h3) {
    font-size: inherit;
    line-height: inherit;
  }

  :global(.license) {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(120px, auto) 16px;
    align-items: center;
    gap: var(--sp-4);
    width: 100%;
    padding: 11px var(--sp-2);
    border: 0;
    border-bottom: 1px solid var(--line);
    background: none;
    text-align: start;
  }

  :global(.license:hover) {
    background: var(--surface-1);
  }

  :global(.license:focus-visible) {
    outline-offset: -2px;
  }

  .end {
    text-align: end;
    overflow-wrap: anywhere;
  }

  pre {
    margin: 0;
    padding: var(--sp-4);
    background: var(--surface-1);
    font: inherit;
    font-size: var(--fs-13);
    white-space: pre-wrap;
  }
</style>
