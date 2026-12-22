<script lang="ts">
  import Calendar from "@lucide/svelte/icons/calendar";
  import Download from "@lucide/svelte/icons/download";
  import MapPin from "@lucide/svelte/icons/map-pin";
  import TagIcon from "@lucide/svelte/icons/tag";
  import Users from "@lucide/svelte/icons/users";
  import { commands, type SearchQuery } from "$lib/api";
  import { changedQuietly } from "$lib/app/changes";
  import { attempt, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { emptyQuery } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { setup, showUndated } from "$lib/app/setup.svelte";
  import { josa, photoCount, valueName } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import { onMount } from "svelte";
  import { maker, type Redirect } from "./maker.svelte";
  import { queryText } from "$lib/app/query-text";

  /** One sentence. If something else finds the photos already, that is offered instead. */
  const EXAMPLES = ["그림 그리는 모습", "눈 오는 날", "꽃이 핀 풍경"];
  let field = $state<HTMLInputElement | null>(null);
  onMount(() => field?.focus());

  /** The condition in words: "제주도", "첫째", "2023년". */
  let label = $state("");
  $effect(() => {
    const { redirect } = maker;
    label = "";
    if (!redirect?.query) return;
    void queryText(redirect.query).then((text) => {
      if (redirect !== maker.redirect) return;
      // A region and its parts are found by the shortest name.
      const names = redirect.to === "placeSearch" ? text.split(" 또는 ") : [text];
      label = names.reduce((a, b) => (b.length < a.length ? b : a));
    });
  });

  /** Something to see, for a place without positions. */
  const sea = $derived.by(() => {
    for (const tag of library.tags) {
      const value = tag.values.find((candidate) => candidate.key === "sea");
      if (tag.enabled && value) return { tag, value };
    }
    return null;
  });

  function show(query: SearchQuery) {
    void search.open(query);
    navigation.open("photos");
  }
  async function turnOn(redirect: Redirect) {
    if (redirect.tag == null) return;
    if ((await attempt(commands.setTagEnabled(redirect.tag, true))) === undefined) return;
    changedQuietly();
    if (redirect.photos > 0 && redirect.query) show(redirect.query);
    else navigation.tag = redirect.tag;
  }

  function getModel() {
    maker.lacksModel = false;
    setup.openModels(true);
  }

  const ICONS = {
    placeSearch: MapPin,
    people: Users,
    dateSearch: Calendar,
    existingTag: TagIcon,
  };
  const existing = $derived(
    maker.redirect?.tag == null ? undefined : library.tag(maker.redirect.tag),
  );
  const words = $derived.by(() => {
    const { redirect } = maker;
    if (!redirect) return null;
    const { to, photos } = redirect;
    const undated = library.summary?.undated ?? 0;
    if (to === "placeSearch") {
      if (photos === 0 || !label)
        return (library.summary?.withPlace ?? 0) === 0
          ? {
              title: "위치 정보가 있는 사진이 없어 장소로 찾을 수 없어요",
              text: "‘바다’처럼 눈에 보이는 것으로 찾거나, 사진을 직접 골라 태그를 붙일 수 있어요",
            }
          : {
              title: "장소는 태그 없이도 찾을 수 있어요",
              text: "사진 화면의 검색창에 지역 이름을 적어 보세요. 사진에 남은 위치로 찾아요",
            };
      return {
        title: `${josa(label, "은/는")} 태그 없이도 찾을 수 있어요`,
        text: "사진에 남은 위치로 찾는 편이 더 정확해요",
      };
    }
    if (to === "people")
      return label
        ? {
            title: `${josa(label, "은/는")} 인물로 찾을 수 있어요`,
            text: "얼굴로 찾는 편이 더 정확해요",
          }
        : {
            title: "사람은 인물로 찾을 수 있어요",
            text: "인물 화면에서 얼굴에 이름을 붙이면 그 이름으로 찾아요",
          };
    if (to === "dateSearch")
      return {
        title: label
          ? `${label} 사진은 날짜로 찾을 수 있어요`
          : "그때 사진은 날짜로 찾을 수 있어요",
        text:
          undated > 0
            ? `날짜를 모르는 사진 ${photoCount(undated)}은 날짜를 정하면 함께 나와요`
            : "사진 화면의 검색창에 연도나 달을 적어 보세요",
      };
    const isReady = photos > 0;
    return {
      title: `‘${existing?.name ?? ""}’ 태그가 이미 있어요`,
      text: existing?.enabled
        ? "켜져 있어서 바로 찾을 수 있어요"
        : isReady
          ? "지금은 꺼져 있어요. 이미 분석해 둬서 켜면 바로 찾을 수 있어요"
          : "지금은 꺼져 있어요. 켜 두면 분석한 뒤에 찾을 수 있어요",
    };
  });
</script>

<div class="title">
  <h1>어떤 사진을 모을까요?</h1>
  <p class="sub">평소 말하듯 적어 주세요</p>
</div>
<form
  onsubmit={(event) => {
    event.preventDefault();
    void maker.draft();
  }}
>
  <TextField
    size="l"
    aria-label="모을 사진"
    placeholder="예: 자전거 타는 사진 따로 모아줘"
    maxlength={200}
    bind:ref={field}
    bind:value={
      () => maker.request,
      (request) => {
        maker.request = request;
        maker.redirect = null;
        maker.lacksModel = false;
      }
    }
  />
  <Button
    type="submit"
    variant="primary"
    size="l"
    disabled={maker.request.trim() === ""}
    busy={maker.drafting && "초안 만드는 중"}
  >
    초안 만들기
  </Button>
</form>

{#if maker.redirect && words}
  {const redirect = $derived(maker.redirect)}
  {const Icon = $derived(ICONS[redirect.to])}
  <div class="note" role="status">
    <Icon size={18} strokeWidth={1.75} />
    <div>
      <b>{words.title}</b>
      <p class="sub">{words.text}</p>
      <div class="buttons">
        {#if redirect.to === "existingTag" && !existing?.enabled}
          <Button size="s" variant="primary" onclick={() => turnOn(redirect)}>
            {redirect.photos > 0 ? "켜고 사진 보기" : "켜기"}
          </Button>
        {:else if redirect.query && redirect.photos > 0}
          {const query = $derived(redirect.query)}
          <Button size="s" variant="primary" onclick={() => show(query)}>
            {redirect.to === "existingTag" ? existing?.name : label} 사진 보기
          </Button>
        {:else if redirect.to === "placeSearch" && !library.summary?.withPlace && sea}
          {const { tag, value } = $derived(sea)}
          <Button
            size="s"
            variant="primary"
            onclick={() => show({ ...emptyQuery, values: [{ tag: tag.id, value: value.id }] })}
          >
            {valueName(tag, value)} 사진 보기
          </Button>
        {:else}
          <Button
            size="s"
            variant="primary"
            onclick={() => navigation.open(redirect.to === "people" ? "people" : "photos")}
          >
            {redirect.to === "people"
              ? "인물 화면으로"
              : redirect.to === "placeSearch" && !library.summary?.withPlace
                ? "사진에서 직접 고르기"
                : "사진 화면으로"}
          </Button>
        {/if}
        {#if redirect.to === "dateSearch" && library.summary?.undated}
          <Button size="s" onclick={showUndated}>날짜 정하러 가기</Button>
        {/if}
        <Button size="s" variant="ghost" onclick={() => maker.draft(true)}>
          {redirect.to === "existingTag" ? "다른 태그 만들기" : "그래도 태그 만들기"}
        </Button>
      </div>
    </div>
  </div>
{:else if maker.lacksModel}
  <div class="note" role="status">
    <Download size={18} strokeWidth={1.75} />
    <div>
      <b>초안을 쓰려면 AI를 하나 더 받아야 해요</b>
      <p class="sub">처음 한 번만 받아요. 받지 않아도 직접 적어 만들 수 있어요</p>
      <div class="buttons">
        <Button size="s" variant="primary" onclick={getModel}>받으러 가기</Button>
        <Button size="s" onclick={() => maker.write(null)}>직접 적기</Button>
      </div>
    </div>
  </div>
{:else}
  <div class="examples meta">
    예:
    {#each EXAMPLES as example (example)}
      <Button size="s" onclick={() => (maker.request = example)}>{example}</Button>
    {/each}
  </div>
  <div><LinkButton onclick={() => maker.write(null)}>빈 양식에 직접 쓰기</LinkButton></div>
{/if}

<style>
  .title {
    display: grid;
    gap: var(--sp-2);
  }

  form {
    display: flex;
    gap: var(--sp-3);
  }

  form > :global(:first-child) {
    flex: 1;
  }

  .examples,
  .buttons {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }

  .buttons {
    margin-top: var(--sp-3);
  }

  .note {
    display: flex;
    gap: var(--sp-3);
    padding: var(--sp-4);
    border-radius: var(--r-l);
    background: var(--surface-1);
  }

  .note > :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--text-2);
  }
</style>
