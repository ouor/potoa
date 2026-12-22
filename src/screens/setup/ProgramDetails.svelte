<script lang="ts">
  import { commands, type License, type Model } from "$lib/api";
  import Button from "$lib/ui/Button.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import type { Program } from "./programs.svelte";

  /**
   * What only some want to know: which AI it is, where it comes from and under which
   * license, with its full text. Folded, below what the programs do.
   */
  let { programs, open = $bindable(false) }: { programs: Program[]; open?: boolean } = $props();

  const site = (address: string) =>
    address.replace(/^https?:\/\/(www\.)?/, "").replaceAll("/", "/\u200b");
  /** Each license once. */
  const licenses = (program: Program) => [
    ...new Map(program.models.map((model) => [model.info.license, model])).values(),
  ];

  let reading = $state.raw<Model["info"] | null>(null);
  let text = $state.raw<License | null | "loading">(null);
  async function read(info: Model["info"]) {
    reading = info;
    text = "loading";
    const answer = await commands.listLicenses();
    if (reading !== info) return;
    const all = answer.status === "ok" ? answer.data : [];
    text =
      all.find((each) => info.name.startsWith(each.name) && each.license === info.license) ??
      all.find((each) => each.license === info.license) ??
      null;
  }
</script>

<details bind:open>
  <summary>자세히: 이름, 출처, 라이선스</summary>
  <dl>
    {#each programs as program (program.key)}
      <div>
        <dt>{program.does}</dt>
        <dd>{program.models.map((model) => model.info.name).join(", ")}</dd>
        <dd class="sub">{site(program.models[0]?.info.source ?? "")}</dd>
        <dd>
          {#each licenses(program) as model, i (model.info.id)}{i > 0 ? ", " : ""}<LinkButton
              onclick={() => read(model.info)}
            >
              {model.info.license} 읽기
            </LinkButton>{/each}
        </dd>
      </div>
    {/each}
  </dl>
</details>

<Dialog
  open={reading !== null}
  wide
  onclose={() => (reading = null)}
  title={reading?.license ?? "라이선스"}
>
  {#if reading}
    <p class="sub">{reading.name}, {site(reading.source)}</p>
    {#if text === "loading"}
      <p class="sub">불러오는 중</p>
    {:else if text}
      <!-- Long texts scroll with the keyboard. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <pre tabindex="0">{text.text}</pre>
    {:else}
      <p>전문은 위 주소에서 볼 수 있어요</p>
    {/if}
  {/if}
  {#snippet actions()}<Button onclick={() => (reading = null)}>닫기</Button>{/snippet}
</Dialog>

<style>
  summary {
    width: fit-content;
    border-radius: var(--r-s);
    color: var(--text-2);
    cursor: pointer;
  }

  dl {
    display: grid;
    gap: var(--sp-3);
    margin: var(--sp-3) 0 0;
    font-size: var(--fs-13);
    line-height: var(--lh-13);
  }

  dl div {
    display: grid;
    grid-template-columns: 8.5rem minmax(0, 1.1fr) minmax(0, 1.3fr) minmax(0, 1fr);
    gap: var(--sp-3);
  }

  dt {
    font-weight: 600;
  }

  dd {
    margin: 0;
  }

  pre {
    max-height: 50vh;
    margin: 0;
    padding: var(--sp-4);
    overflow: auto;
    border-radius: var(--r-m);
    background: var(--surface-1);
    font: inherit;
    font-size: var(--fs-13);
    line-height: var(--lh-13);
    white-space: pre-wrap;
  }
</style>
