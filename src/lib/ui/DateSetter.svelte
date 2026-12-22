<script module lang="ts">
  type Precision = "year" | "month" | "day";
  /** The last way and date, because photos of one time are often set one after another. */
  let remembered: { precision: Precision; year: string; month: string; day: string } = {
    precision: "year",
    year: "",
    month: "1",
    day: "",
  };
</script>

<script lang="ts">
  import { commands, unwrap, type DateSelection, type DateSource, type PhotoId } from "$lib/api";
  import { change } from "$lib/app/changes";
  import { errorWords } from "$lib/app/errors";
  import { dateText, isRealDate, josa, photoCount, rangeText, todayLike } from "$lib/text";
  import { untrack } from "svelte";
  import Button from "./Button.svelte";
  import Checkbox from "./Checkbox.svelte";
  import Dialog from "./Dialog.svelte";
  import Notice from "./Notice.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";
  import TextField from "./TextField.svelte";

  type Props = {
    /** The photos to date; `null` keeps the dialog closed. */
    photos: PhotoId[] | null;
    /** For a whole folder: "‘제주 여름’ 폴더의". */
    whose?: string;
    onclose: () => void;
    /** After the dates changed. */
    ondone?: () => void;
  };
  let { photos, whose, onclose, ondone }: Props = $props();

  let { precision, year, month, day } = $state({ ...remembered });
  let includeCaptured = $state(false);
  let known = $state.raw<DateSelection | null>(null);
  let failure = $state<string | null>(null);
  let touched = $state(false);
  let working = $state(false);
  let yearField = $state<HTMLInputElement | null>(null);

  $effect(() => {
    if (!photos) return;
    const list = photos;
    let current = true;
    untrack(() => {
      ({ precision, year, month, day } = remembered);
      includeCaptured = false;
      known = null;
      failure = null;
      touched = false;
    });
    unwrap(commands.describeDates(list)).then(
      (selection) => current && (known = selection),
      (error) => current && (failure = errorWords(error).title),
    );
    return () => (current = false);
  });

  const from = (source: DateSource) =>
    known?.sources.find((entry) => entry.source === source)?.photos ?? 0;
  const total = $derived(photos?.length ?? 0);
  const captured = $derived(from("capture"));
  /** Nothing else to change: asking about them again would only be in the way. */
  const capturedText = $derived.by(() => {
    const range = known?.captured;
    if (!range) return "촬영일 대신 정한 날짜로 보여줘요";
    const text = rangeText(range.first.slice(0, 10), range.last.slice(0, 10));
    return `촬영일은 ${josa(text, "이에요/예요")}`;
  });
  const onlyCaptured = $derived(captured > 0 && captured === total);
  const changing = $derived(total - (includeCaptured || onlyCaptured ? 0 : captured));

  const value = $derived.by(() => {
    const parts = [year.trim()];
    if (precision !== "year") parts.push(month.padStart(2, "0"));
    if (precision === "day") parts.push(day.trim().padStart(2, "0"));
    return parts.join("-");
  });
  const error = $derived.by(() => {
    if (!/^\d{4}$/.test(year.trim()) || Number(year) < 1900) {
      return "연도를 1900년부터 올해까지 네 자리로 적어 주세요";
    }
    if (precision === "day") {
      if (!/^\d{1,2}$/.test(day.trim())) return "날짜를 적어 주세요";
      if (!isRealDate(value)) return `${Number(month)}월 ${Number(day)}일은 없는 날짜예요`;
    }
    if (value > todayLike(value)) return "오늘보다 뒤 날짜는 정할 수 없어요";
    return null;
  });
  // While the year is still being typed there is nothing to complain about.
  const shownError = $derived(touched || (year.length === 4 && precision !== "day") ? error : null);

  /** Dates that are replaced without asking, but not silently. */
  const replaced = $derived(
    (["post", "fileName", "human"] as const)
      .filter((source) => from(source) > 0)
      .map((source) => {
        const words = {
          post: "게시일로 놓인",
          fileName: "파일 이름 날짜로 놓인",
          human: "전에 직접 정한",
        };
        return `${words[source]} ${photoCount(from(source))}`;
      })
      .join(", "),
  );

  function step(event: KeyboardEvent) {
    const by = event.key === "ArrowUp" ? 1 : event.key === "ArrowDown" ? -1 : 0;
    if (!by) return;
    event.preventDefault();
    const now = new Date().getFullYear();
    year = String(Math.min(now, Math.max(1900, (Number(year) || now - by) + by)));
  }

  async function apply(event: SubmitEvent) {
    event.preventDefault();
    touched = true;
    if (error || !photos || changing === 0 || working || !known) return;
    working = true;
    remembered = { precision, year, month, day };
    const text = dateText(value);
    const done = await change(
      commands.setDates(photos, value, includeCaptured || onlyCaptured),
      ({ count }) => `${photoCount(count)}을 ${josa(text, "으로/로")} 정했어요`,
    );
    working = false;
    if (done) finish();
  }

  async function clear() {
    if (!photos) return;
    working = true;
    const done = await change(
      commands.clearDates(photos),
      ({ count }) => `${photoCount(count)}의 직접 정한 날짜를 지웠어요`,
    );
    working = false;
    if (done) finish();
  }

  function finish() {
    onclose();
    ondone?.();
  }

  const id = $props.id();
</script>

<Dialog
  open={photos !== null}
  {onclose}
  title="{whose
    ? `${whose} ${photoCount(total)}은`
    : total === 1
      ? '이 사진은'
      : `사진 ${photoCount(total)}은`} 언제인가요?"
  focus={() => yearField}
>
  <form id="{id}-form" class="form" onsubmit={apply}>
    <Segmented
      label="아는 만큼 고르기"
      options={[
        { value: "year", label: "연도만" },
        { value: "month", label: "연월까지" },
        { value: "day", label: "날짜까지" },
      ]}
      value={precision}
      onchange={(next) => (precision = next)}
    />
    <div>
      <div class="fields">
        <div class="year">
          <TextField
            bind:ref={yearField}
            bind:value={year}
            aria-label="연도"
            unit="년"
            size="l"
            inputmode="numeric"
            maxlength={4}
            placeholder="예: 2015"
            onkeydown={step}
            onblur={() => (touched = touched || year !== "")}
          />
        </div>
        {#if precision !== "year"}
          <div class="month">
            <Select
              label="월"
              size="l"
              options={Array.from({ length: 12 }, (_, i) => ({
                value: `${i + 1}`,
                label: `${i + 1}월`,
              }))}
              value={month}
              onchange={(next) => (month = next)}
            />
          </div>
        {/if}
        {#if precision === "day"}
          <div class="day">
            <TextField
              bind:value={day}
              aria-label="일"
              unit="일"
              size="l"
              inputmode="numeric"
              maxlength={2}
              onblur={() => (touched = touched || day !== "")}
            />
          </div>
        {/if}
      </div>
      {#if shownError}<p class="error" role="alert">{shownError}</p>{/if}
    </div>

    {#if failure}
      <Notice tone="danger" title={failure} />
    {/if}
    {#if onlyCaptured}
      <p class="sub">{capturedText}. 바꿔도 언제든 촬영일로 되돌릴 수 있어요</p>
    {:else if captured > 0}
      <Checkbox
        checked={includeCaptured}
        onchange={(next) => (includeCaptured = next)}
        help={includeCaptured
          ? `${capturedText}. 바꿔도 언제든 촬영일로 되돌릴 수 있어요`
          : `고르지 않으면 촬영일을 그대로 두고 나머지 ${photoCount(total - captured)}만 정해요`}
      >
        <b>촬영일이 있는 {photoCount(captured)}도 바꾸기</b>
      </Checkbox>
    {/if}
    {#if replaced && total > 1}
      <p class="sub">{josa(replaced, "은/는")} 정한 날짜로 바뀌어요</p>
    {/if}
    <p class="sub">아는 만큼만 정해도 돼요. 앱 안에서만 바뀌고 사진 파일은 그대로예요</p>
  </form>

  {#snippet actions()}
    {#if from("human") > 0}
      <span class="left">
        <Button variant="ghost" disabled={working} onclick={clear}>직접 정한 날짜 되돌리기</Button>
      </span>
    {/if}
    <Button onclick={onclose}>취소</Button>
    <Button
      type="submit"
      form="{id}-form"
      variant="primary"
      disabled={!!error || changing === 0 || !known}
      busy={working && "정하는 중"}
    >
      {error ? "날짜 정하기" : `${photoCount(changing)}을 ${josa(dateText(value), "으로/로")}`}
    </Button>
  {/snippet}
</Dialog>

<style>
  .form {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-4);
  }

  .fields {
    display: flex;
    gap: var(--sp-3);
  }

  .year {
    width: 140px;
  }

  .month {
    width: 104px;
  }

  .day {
    width: 88px;
  }

  .error {
    margin-top: 6px;
    color: var(--danger);
    font-size: var(--fs-13);
    line-height: var(--lh-13);
  }

  .left {
    margin-right: auto;
  }
</style>
