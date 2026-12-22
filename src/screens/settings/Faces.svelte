<script lang="ts">
  import { commands } from "$lib/api";
  import { allowFaces, findFaces } from "$lib/app/faces";
  import { attempt, library } from "$lib/app/library.svelte";
  import { settings } from "$lib/app/settings.svelte";
  import { say } from "$lib/app/toasts.svelte";
  import { count } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import Checkbox from "$lib/ui/Checkbox.svelte";
  import Dialog from "$lib/ui/Dialog.svelte";
  import Switch from "$lib/ui/Switch.svelte";

  let { ondeleted }: { ondeleted: () => void } = $props();

  let asks = $state(false);
  let namesToo = $state(false);
  let working = $state(false);
  let names = $state(0);
  let damaged = $state(false);
  /** Copies that another program has open. */
  let left = $state.raw<string[]>([]);
  let cancel = $state<HTMLElement | null>(null);

  const on = $derived(settings.current?.facesEnabled === true);

  /** The switch shows the old answer until the new one is kept. */
  let switching = $state(false);
  async function turn(find: boolean) {
    switching = true;
    await (find ? findFaces() : allowFaces(false));
    switching = false;
  }

  async function ask() {
    namesToo = false;
    const people = await attempt(commands.getPeople());
    const kept = await attempt(commands.hasDamagedDatabase());
    if (!people || kept === undefined) return;
    names = people.people.length;
    damaged = kept;
    left = [];
    asks = true;
  }

  async function remove() {
    working = true;
    const done = await attempt(commands.deleteFaces(namesToo));
    working = false;
    if (done === undefined) return;
    void settings.readFaces();
    library.changed(true);
    ondeleted();
    left = done;
    if (left.length > 0) return;
    asks = false;
    say("얼굴 정보를 모두 지웠어요. 사진 파일은 그대로예요");
  }
</script>

<ul class="list">
  <li>
    <div class="grow">
      <b>얼굴 찾기</b>
      <p class="meta">켜면 바로 찾기 시작하고, 끄면 새 얼굴을 찾지 않아요. 붙여 둔 이름은 남아요</p>
    </div>
    <Switch
      label="얼굴 찾기"
      checked={on}
      disabled={!settings.current || switching}
      onchange={turn}
    />
  </li>
  <li>
    <div class="grow">
      <b>얼굴 정보 모두 지우기</b>
      <p class="meta">
        이 앱이 찾은 얼굴과 같은 사람끼리 모은 결과를 지워요. 사진 파일은 그대로예요
      </p>
    </div>
    <Button variant="danger-outline" onclick={ask}>지우기</Button>
  </li>
</ul>

<Dialog
  open={asks}
  onclose={() => working || (asks = false)}
  title="얼굴 정보를 모두 지울까요?"
  focus={() => cancel}
>
  <p><b>지운 뒤에는 되돌릴 수 없어요.</b> 사진 파일은 바뀌지 않아요</p>
  <ul class="facts">
    <li>앱이 찾은 얼굴, 같은 사람끼리 모은 결과, “같은 사람인가요?”에 한 답이 사라져요</li>
    <li>얼굴 정보가 든 이전 백업도 함께 지우고, 백업은 지금 상태로 새로 하나만 남겨요</li>
    {#if damaged}<li>손상돼서 따로 보관해 둔 앱 정보도 지워요</li>{/if}
    {#if names > 0}
      <li>
        {namesToo
          ? `붙인 이름 ${count(names)}개와 사진에 직접 붙인 인물도 사라져요`
          : `붙인 이름 ${count(names)}개는 남아요. 얼굴로 찾은 사진은 이름과 떨어지고, 직접 붙인 사진만 이름으로 찾을 수 있어요`}
      </li>
    {/if}
    <li>다시 켤 때까지 얼굴을 찾지 않아요</li>
  </ul>
  {#if names > 0}
    <Checkbox checked={namesToo} disabled={working} onchange={(next) => (namesToo = next)}>
      <b>붙인 이름과 직접 정한 인물도 지우기</b>
    </Checkbox>
  {/if}
  {#if left.length > 0}
    <div role="alert">
      <b>얼굴 정보가 든 파일 {count(left.length)}개를 지우지 못했어요.</b>
      파일을 쓰고 있는 프로그램을 닫고 다시 지워 주세요
      <ul class="facts">
        {#each left as path (path)}<li>{path}</li>{/each}
      </ul>
    </div>
  {/if}
  {#snippet actions()}
    <Button bind:ref={cancel} disabled={working} onclick={() => (asks = false)}>취소</Button>
    <Button variant="danger" busy={working && "지우는 중"} onclick={remove}>
      얼굴 정보 지우기
    </Button>
  {/snippet}
</Dialog>

<style>
  .facts {
    display: grid;
    gap: var(--sp-1);
    padding-left: 18px;
    list-style: disc;
  }
</style>
