<script lang="ts">
  import { readDate } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import TextField from "$lib/ui/TextField.svelte";

  type Props = { open: boolean; onclose: () => void; onpick: (from: string, to: string) => void };
  let { open, onclose, onpick }: Props = $props();

  let start = $state("");
  let end = $state("");
  let left = $state({ start: false, end: false });
  let first = $state<HTMLInputElement | null>(null);

  const from = $derived(readDate(start));
  const to = $derived(readDate(end));
  // Compared as far as both are known: 2023-07 to 2023 is fine.
  const reversed = $derived(!!from && !!to && to < from.slice(0, to.length));
  const unreadable = "2023, 2023-07, 2023-07-01처럼 적어 주세요";
  const startError = $derived(left.start && start && !from ? unreadable : null);
  const endError = $derived(
    reversed ? "시작보다 뒤 날짜를 넣어 주세요" : left.end && end && !to ? unreadable : null,
  );

  function add(event: SubmitEvent) {
    event.preventDefault();
    left = { start: true, end: true };
    if (!from || !to || reversed) return;
    onpick(from, to);
    start = "";
    end = "";
    left = { start: false, end: false };
  }
  const id = $props.id();
</script>

<Dialog {open} {onclose} title="언제부터 언제까지인가요?" focus={() => first}>
  <form {id} class="fields" onsubmit={add}>
    <TextField
      bind:ref={first}
      bind:value={start}
      label="시작"
      placeholder="예: 2023-07"
      error={startError}
      onblur={() => (left.start = true)}
    />
    <TextField
      bind:value={end}
      label="끝"
      placeholder="예: 2023-08-15"
      error={endError}
      onblur={() => (left.end = true)}
    />
  </form>
  <p class="sub">연도만, 연월까지, 날짜까지 모두 쓸 수 있어요</p>
  {#snippet actions()}
    <Button onclick={onclose}>취소</Button>
    <Button type="submit" form={id} variant="primary" disabled={!from || !to || reversed}>
      기간 추가
    </Button>
  {/snippet}
</Dialog>

<style>
  .fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-items: start;
    gap: var(--sp-3);
  }
</style>
