<!-- All shared components on one page, for looking at them: `pnpm dev:mock`, `?scene=components`. -->
<script lang="ts">
  import Calendar from "@lucide/svelte/icons/calendar";
  import Button from "$lib/ui/Button.svelte";
  import Checkbox from "$lib/ui/Checkbox.svelte";
  import ConfirmDialog from "$lib/ui/ConfirmDialog.svelte";
  import IconButton from "$lib/ui/IconButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import RadioCards from "$lib/ui/RadioCards.svelte";
  import ReviewGrid from "$lib/ui/ReviewGrid.svelte";
  import Segmented from "$lib/ui/Segmented.svelte";
  import Select from "$lib/ui/Select.svelte";
  import StatusMark from "$lib/ui/StatusMark.svelte";
  import Switch from "$lib/ui/Switch.svelte";
  import Tabs from "$lib/ui/Tabs.svelte";
  import TextArea from "$lib/ui/TextArea.svelte";
  import TextField from "$lib/ui/TextField.svelte";
  import ValuePicker from "$lib/ui/ValuePicker.svelte";
  import { Tooltip } from "bits-ui";

  let on = $state(true);
  let choice = $state("sea");
  let name = $state("야외");
  let question = $state("건물 밖에서 찍은 사진인가요?");
  let asks = $state(false);
  let wrong = $state.raw<ReadonlyMap<number, string>>(new Map([[4, "산"]]));
  let value = $state<number | null>(2);

  const places = [
    { value: "sea", label: "바다" },
    { value: "mountain", label: "산" },
    { value: "city", label: "도시" },
  ];
  const photos = Array.from({ length: 12 }, (_, i) => i + 1);
  const values = places.map(({ label }, i) => ({ id: i + 1, label }));

  function toggle(photo: number) {
    const next = new Map(wrong);
    if (!next.delete(photo))
      next.set(photo, values.find(({ id }) => id === value)?.label ?? "보류");
    wrong = next;
  }
</script>

<Tooltip.Provider delayDuration={500}>
  <div class="page">
    <h1>공용 컴포넌트</h1>
    <section>
      {#each ["primary", "secondary", "ghost", "write", "danger-outline", "danger"] as const as variant (variant)}
        <Button {variant} icon={Calendar}>{variant}</Button>
      {/each}
      <Button variant="primary" busy="저장하는 중">저장</Button>
      <Button disabled>끔</Button>
      <IconButton icon={Calendar} label="날짜 정하기" shortcut="D" />
      <Button size="s">작게</Button>
      <Button size="l" variant="primary">크게</Button>
    </section>
    <section>
      <Switch checked={on} onchange={(next) => (on = next)}>애매한 사진도 보기</Switch>
      <Switch checked disabled onchange={() => undefined} label="끔" />
      <Checkbox checked={on} onchange={(next) => (on = next)} help="작은 설명이 붙어요">
        이 폴더도 포함
      </Checkbox>
      <Segmented label="장소" options={places} value={choice} onchange={(v) => (choice = v)} />
      <Segmented
        label="장소"
        look="plain"
        options={places}
        value={choice}
        onchange={(v) => (choice = v)}
      />
      <Select label="장소" options={places} value={choice} onchange={(v) => (choice = v)} />
      <Select
        label="장소"
        options={places}
        value={null}
        text="아마 바다"
        unsure
        onchange={(v) => (choice = v)}
      />
    </section>
    <section class="two">
      <TextField label="태그 이름" bind:value={name} help="사진 파일에 이 이름으로 저장돼요" />
      <TextField label="태그 이름" bind:value={name} error="같은 이름의 태그가 있어요" />
      <TextArea label="질문" bind:value={question} />
      <RadioCards
        label="적용 범위"
        options={places.map((place) => ({
          ...place,
          help: "이만큼 걸려요",
          detail: "14,812장",
          detailHelp: "약 2시간",
        }))}
        value={choice}
        onchange={(v) => (choice = v)}
      />
    </section>
    <section>
      <StatusMark state="auto" />
      <StatusMark state="human" />
      <StatusMark state="unsure" probability={0.6} />
      <StatusMark state="notAnalyzed" />
      <StatusMark state="failed" />
      <StatusMark state="outdated" />
      <ProgressBar label="진행" value={40} max={100} />
    </section>
    <section class="two">
      <Notice title="알려 드릴 일이 있어요" text="한 줄 더 설명해요" onclose={() => undefined} />
      <Notice tone="unsure" title="애매한 사진이 31장 있어요">
        {#snippet actions()}<Button size="s">보기</Button>{/snippet}
      </Notice>
      <Notice tone="danger" title="파일 3개를 저장하지 못했어요" />
      <Button onclick={() => (asks = true)}>확인 대화상자 열기</Button>
    </section>
    <Tabs
      label="보기"
      tabs={places.map((place) => ({ ...place, count: "12" }))}
      value={choice}
      onchange={(v) => (choice = v)}
    >
      <div class="review">
        <ReviewGrid
          label="검토할 사진"
          {photos}
          {wrong}
          answered={new Map([[6, "바다"]])}
          ontoggle={toggle}
          describe={(photo) => `${photo}번째 사진`}
        />
      </div>
      <ValuePicker
        label="틀린 사진은 무엇인가요?"
        {values}
        rest="보류"
        chosen={value}
        onchoose={(next) => (value = next)}
      />
    </Tabs>
  </div>
</Tooltip.Provider>

<ConfirmDialog
  open={asks}
  title="사진 파일 1,204개에 태그를 저장할까요?"
  text="원본은 되돌릴 수 있게 보관해요"
  confirm="저장하기"
  variant="write"
  oncancel={() => (asks = false)}
  onconfirm={() => (asks = false)}
/>

<style>
  .page {
    display: grid;
    gap: var(--sp-6);
    height: 100%;
    overflow: auto;
    padding: var(--sp-6);
  }

  section {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-4);
  }

  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-items: start;
  }

  .review {
    display: grid;
    height: 420px;
    padding-block: var(--sp-4);
  }
</style>
