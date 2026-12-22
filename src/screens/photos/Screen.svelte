<script lang="ts">
  import Calendar from "@lucide/svelte/icons/calendar";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import FilePen from "@lucide/svelte/icons/file-pen";
  import Folder from "@lucide/svelte/icons/folder";
  import FolderOutput from "@lucide/svelte/icons/folder-output";
  import ImageOff from "@lucide/svelte/icons/image-off";
  import Lock from "@lucide/svelte/icons/lock";
  import SquareCheck from "@lucide/svelte/icons/square-check";
  import TagIcon from "@lucide/svelte/icons/tag";
  import UserPlus from "@lucide/svelte/icons/user-plus";
  import {
    commands,
    type DateSource,
    type PhotoId,
    type Section,
    type Tag,
    type TagValue,
    type UnsureMode,
  } from "$lib/api";
  import { Answers } from "$lib/app/answers.svelte";
  import { change } from "$lib/app/changes";
  import { copies } from "$lib/app/copies.svelte";
  import { errorWords } from "$lib/app/errors";
  import { addFolder } from "$lib/app/folders";
  import { isTyping, letter } from "$lib/app/keys";
  import DisconnectedFolders from "$lib/app/DisconnectedFolders.svelte";
  import EditQuestions from "$lib/app/EditQuestions.svelte";
  import { attempt, followLibrary, library } from "$lib/app/library.svelte";
  import { navigation } from "$lib/app/navigation.svelte";
  import { conditionsText } from "$lib/app/query";
  import { search } from "$lib/app/search.svelte";
  import { settings } from "$lib/app/settings.svelte";
  import { count, dayText, josa, photoCount, SOURCE_NAMES } from "$lib/text";
  import Button from "$lib/ui/Button.svelte";
  import DateSetter from "$lib/ui/DateSetter.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import GroupHeader from "$lib/ui/GroupHeader.svelte";
  import LinkButton from "$lib/ui/LinkButton.svelte";
  import Notice from "$lib/ui/Notice.svelte";
  import PersonPicker from "$lib/ui/PersonPicker.svelte";
  import PhotoGrid from "$lib/ui/PhotoGrid.svelte";
  import Segmented from "$lib/ui/Segmented.svelte";
  import SelectionBar from "$lib/ui/SelectionBar.svelte";
  import Switch from "$lib/ui/Switch.svelte";
  import TagValueMenu from "$lib/ui/TagValueMenu.svelte";
  import { DropdownMenu } from "bits-ui";
  import { tick, untrack } from "svelte";
  import NoResults from "./NoResults.svelte";
  import ResumeLine from "../setup/ResumeLine.svelte";
  import QuickAnswer from "./QuickAnswer.svelte";
  import SearchBar from "./SearchBar.svelte";
  import YearRail from "./YearRail.svelte";

  const NOTICE = "undatedPhotos";

  let grid = $state<PhotoGrid | null>(null);
  let screen = $state<HTMLDivElement | null>(null);
  let selecting = $state(false);
  let selected = $state.raw<ReadonlySet<PhotoId>>(new Set());
  let active = $state<PhotoId | null>(null);
  let current = $state(0);
  let dating = $state.raw<{ photos: PhotoId[]; whose?: string } | null>(null);
  let removesPeople = $state(false);

  const result = $derived(search.result);
  /** Conditions of what is on screen, which may lag behind the search bar for a moment. */
  const results = $derived(search.active && search.shown === search.query);
  const summary = $derived(library.summary);

  followLibrary(() => search.reload());

  // A new search is a new list: what was chosen in the old one would be out of sight.
  $effect(() => {
    void search.shown;
    stopSelecting();
  });

  // Sections

  const sections: Section[] = $derived(result?.sections ?? []);
  const starts = $derived.by(() => {
    let start = 0;
    return sections.map(({ count }) => (start += count) - count);
  });
  const doubts = $derived(
    new Map(result?.unsure.map((photo, i) => [photo, result.doubts[i] ?? []])),
  );
  /** The mark of each unsure photo. */
  const unsure = $derived(
    new Map(
      [...doubts].map(([photo, some]) => {
        const says = some.some((doubt) => doubt.type === "tag" && doubt.saysUnknown);
        return [photo, says ? "모르겠음" : "애매"];
      }),
    ),
  );
  const days = $derived(new Map(result?.photos.map((photo, i) => [photo, result.days[i] ?? 0])));
  const confirmed = $derived(new Set(result?.confirmed));
  const posted = $derived(new Set(result?.posted));
  const photosOf = (section: number) => {
    const start = starts[section] ?? 0;
    return result?.photos.slice(start, start + (sections[section]?.count ?? 0)) ?? [];
  };
  const unsureIn = $derived(
    sections.map((_, i) => (unsure.size ? photosOf(i).filter((p) => unsure.has(p)).length : 0)),
  );
  /** Months of post dates only say so once, in the title. */
  const postedSections = $derived(
    sections.map(({ kind }, i) => {
      return posted.size > 0 && kind.type === "month" && photosOf(i).every((p) => posted.has(p));
    }),
  );
  const markedPosted = $derived.by(() => {
    if (posted.size === 0) return posted;
    const inTitles = new Set(sections.flatMap((_, i) => (postedSections[i] ? photosOf(i) : [])));
    return new Set([...posted].filter((photo) => !inTitles.has(photo)));
  });

  // Photos without a date

  const undatedStart = $derived(sections.findIndex(({ kind }) => kind.type === "undatedFolder"));
  const undated = $derived(
    undatedStart < 0 ? 0 : sections.slice(undatedStart).reduce((sum, s) => sum + s.count, 0),
  );
  const hasNotice = $derived(!results && settings.current && !settings.isDismissed(NOTICE));
  const lead = $derived.by(() => {
    if (undatedStart < 0) return null;
    const size = (undatedStart > 0 ? 48 : 0) + (hasNotice ? 52 : 0);
    return size > 0 ? { section: undatedStart, size, content: undatedLead } : null;
  });

  // Words

  const conditionWords = $derived(
    search.conditions.filter((c) => c.kind !== "date").map((c) => c.label),
  );
  function sectionName({ kind }: Section): string {
    if (kind.type === "undatedFolder") return `날짜 모름, ${kind.relativePath} 폴더`;
    if (kind.type === "monthUnknown") return `${kind.year}년, 월 모름`;
    return `${kind.year}년 ${kind.month}월`;
  }
  function describe(photo: PhotoId, index: number): string {
    const section = sections[index];
    const day = days.get(photo);
    return [
      posted.has(photo) ? "게시일" : "",
      day ? dayText(day) : section ? sectionName(section) : "",
      ...conditionWords,
      unsure.get(photo) ?? (confirmed.has(photo) ? "직접 확인" : ""),
    ]
      .filter(Boolean)
      .join(", ");
  }

  const folderName = (path: string) => path.split("\\").at(-1) ?? path;

  // Results

  const sources = $derived(result?.dateSources.filter((source) => source.photos > 0) ?? []);
  const sourceTotal = $derived(sources.reduce((sum, source) => sum + source.photos, 0));
  const hasDateCondition = $derived(search.query.dates.some((date) => date.type !== "unknown"));
  type SourceChoice = DateSource | "all";
  const chooseSource = (source: SourceChoice) =>
    search.open({ ...search.query, dateSources: source === "all" ? [] : [source] });
  const showUnsure = (unsure: UnsureMode) => search.open({ ...search.query, unsure });

  const undatedWords = $derived(
    conditionsText(search.conditions.filter((condition) => condition.kind !== "date")),
  );
  const showUndated = () =>
    search.open({ ...search.query, dates: [{ type: "unknown" }], dateSources: [] });
  /** Years whose photos without a month are missing from a search by month. */
  const vagueYears = $derived([
    ...new Set(
      search.query.dates.flatMap((date) =>
        date.type === "range" && (date.from.length > 4 || date.to.length > 4)
          ? [Number(date.from.slice(0, 4)), Number(date.to.slice(0, 4))]
          : [],
      ),
    ),
  ]);
  const showVague = () =>
    search.open({
      ...search.query,
      dates: vagueYears.map((year) => ({ type: "monthUnknown", year })),
      dateSources: [],
    });

  /** Tags of the query that have not been asked about all photos. */
  const partialTags = $derived(
    library.tags.filter(
      (tag) =>
        tag.applied !== "everything" &&
        tag.counts.notAnalyzed > 0 &&
        search.query.values.some((value) => value.tag === tag.id),
    ),
  );
  /** As of now, also while newer photos wait to be shown. */
  const notAnalyzed = $derived(
    partialTags.length === 0 ? ((search.waiting ?? result)?.notAnalyzed ?? 0) : 0,
  );

  // Choosing photos

  function stopSelecting() {
    selecting = false;
    selected = new Set();
  }
  function toggleSection(section: number) {
    const photos = photosOf(section);
    const next = new Set(selected);
    const all = photos.every((photo) => next.has(photo));
    for (const photo of photos) {
      if (all) next.delete(photo);
      else next.add(photo);
    }
    selected = next;
  }
  const chosen = $derived([...selected]);
  /** Always the photos on screen: a search made again could show others. */
  const copy = (photos: PhotoId[]) => (copies.shown = { target: { query: search.shown, photos } });

  /** The photo to go on with after `photos` moved to another section. */
  let nextPhoto: PhotoId | undefined;
  function setDates(photos: PhotoId[], whose?: string) {
    const moving = new Set(photos);
    const last = result?.photos.findLastIndex((photo) => moving.has(photo)) ?? -1;
    nextPhoto =
      result?.photos.slice(last + 1).find((photo) => !moving.has(photo)) ??
      result?.photos.slice(0, last).findLast((photo) => !moving.has(photo));
    dating = whose ? { photos, whose } : { photos };
  }

  async function setTag(tag: Tag, value: TagValue) {
    const done = await change(
      commands.setTagValue(chosen, tag.id, value.id),
      ({ count }) =>
        `${photoCount(count)}의 ${josa(tag.name, "을/를")} ‘${value.label}’${josa.pick(value.label, "으로/로")} 정했어요`,
    );
    if (done) stopSelecting();
  }

  async function setPerson(person: { id: number; name: string }) {
    const { name } = person;
    const present = !removesPeople;
    const done = await change(commands.setPerson(chosen, person.id, present), ({ count }) =>
      present
        ? `${photoCount(count)}에 ‘${name}’${josa.pick(name, "을/를")} 붙였어요`
        : `${photoCount(count)}에서 ‘${name}’${josa.pick(name, "을/를")} 뺐어요`,
    );
    if (done) stopSelecting();
  }

  function open(index: number) {
    if (!result) return;
    navigation.view({
      photos: result.photos,
      index,
      onclose: (photo) => void grid?.focusPhoto(photo),
    });
  }

  function keydown(event: KeyboardEvent) {
    if (navigation.viewer || dating || copies.shown || isTyping(event) || event.defaultPrevented)
      return;
    if (event.key === "Escape" && selecting) stopSelecting();
    else if (letter(event) === "D" && selected.size > 0) setDates(chosen);
    else if (letter(event) === "Y" || letter(event) === "N") {
      // A key held down would answer photo after photo.
      if (event.repeat) return;
      const answer = letter(event) === "Y" ? "yes" : "no";
      const button = document.activeElement
        ?.closest(".tile")
        ?.querySelector<HTMLElement>(`[data-answer=${answer}]`);
      if (!button) return;
      button.click();
    } else return;
    event.preventDefault();
  }

  /** Quick answers. An answered photo keeps its place until the next result comes. */
  const answers = new Answers<PhotoId>();
  const asks = (photo: PhotoId) => unsure.has(photo) && answers.isOpen(photo, search.asOf);

  /** Goes on with the next unsure photo at once: the next key is meant for that one. */
  function answered(photo: PhotoId, done: Promise<boolean>) {
    void answers.give(photo, done);
    const left = result?.photos.filter((other) => other === photo || asks(other)) ?? [];
    const at = left.indexOf(photo);
    void grid?.focusPhoto(left[at + 1] ?? left[at - 1] ?? photo);
  }

  // A new result may draw the photo with the focus anew.
  let focused: PhotoId | null = null;
  $effect.pre(() => {
    void result;
    const element = untrack(() => screen)?.querySelector("[data-photo]:focus");
    focused = element ? untrack(() => active) : null;
  });
  $effect(() => {
    if (!result || focused === null || focusAfter !== null) return;
    const photo = focused;
    // Once for the sections, once for the rows the virtualizer draws after them.
    void tick()
      .then(tick)
      .then(async () => {
        if (document.activeElement === document.body) await grid?.focusPhoto(photo);
      });
  });

  /** The photo to go on with in the next result. */
  let focusAfter: PhotoId | null = null;
  $effect(() => {
    if (!result || focusAfter === null) return;
    const photo = result.photos.includes(focusAfter) ? focusAfter : (active ?? undefined);
    focusAfter = null;
    void grid?.focusPhoto(photo);
  });

  let editing = $state(false);
  const noFolder = $derived(library.folders?.length === 0);
  const reading = $derived(library.jobs?.jobs.some((job) => job.kind === "import") ?? false);
  const skipped = $derived(
    (library.folders ?? [])
      .flatMap((folder) => folder.skipped)
      .map(({ extension, files }) => `${extension.toUpperCase()} ${count(files)}개`)
      .join(", "),
  );
  function errorText() {
    return { title: "사진을 불러오지 못했어요", text: errorWords(search.error).help };
  }
  const tools = $derived(!!result && result.photos.length > 0);
</script>

<svelte:window onkeydown={keydown} />

{#snippet undatedLead()}
  {#if undatedStart > 0}
    <div class="undated-title">
      <h3>날짜 모름</h3>
      <span class="meta">{photoCount(undated)}</span>
    </div>
  {/if}
  {#if hasNotice}
    <Notice
      icon={Calendar}
      title="날짜를 알 수 없는 사진 {photoCount(undated)} · 여러 장을 골라 날짜를 정할 수 있어요"
      onclose={() => settings.dismiss(NOTICE)}
    />
  {/if}
{/snippet}

{#if noFolder}
  <div class="center">
    <EmptyState
      icon={Folder}
      title="사진 폴더를 골라 주세요"
      text="고른 폴더의 사진을 여기서 한눈에 볼 수 있어요"
    >
      {#snippet actions()}
        <Button variant="primary" size="l" onclick={addFolder}>폴더 고르기</Button>
      {/snippet}
      {#snippet note()}
        <Lock size={16} strokeWidth={1.75} />사진은 이 PC 밖으로 나가지 않아요
      {/snippet}
    </EmptyState>
  </div>
{:else}
  <div class="screen" bind:this={screen}>
    <ResumeLine />
    <SearchBar />

    {#if !results}
      <header class="title">
        <h2>모든 사진</h2>
        {#if result}<span class="sub">{photoCount(result.photos.length)}</span>{/if}
        {#if undatedStart > 0 && !selecting}
          <Button
            size="s"
            icon={ChevronDown}
            onclick={() => {
              grid?.scrollToSection(undatedStart);
            }}
          >
            날짜 모름 {photoCount(undated)}으로
          </Button>
        {/if}
        {#if summary?.newPhotos && tools && !selecting}
          <span class="sub new">
            새 사진 {photoCount(summary.newPhotos)}을 찾았어요
            <LinkButton
              onclick={async () => {
                if ((await attempt(commands.startNewPhotos())) !== undefined) library.changed(true);
              }}
            >
              분석하기
            </LinkButton>
          </span>
        {/if}
        {#if tools && !selecting}
          <span class="end">
            <Button size="s" icon={SquareCheck} onclick={() => (selecting = true)}>
              여러 장 선택
            </Button>
          </span>
        {/if}
      </header>
    {:else if result && (result.photos.length > 0 || search.query.unsure !== "hide" || search.query.dateSources.length > 0)}
      <header class="title results">
        <h2>사진 {photoCount(result.sureCount)}</h2>
        {#if result.unsureCount > 0 || search.query.unsure !== "hide"}
          <Switch
            checked={search.query.unsure !== "hide"}
            onchange={(on) => showUnsure(on ? "include" : "hide")}
          >
            <span>
              애매한 사진도 보기
              {#if search.query.unsure === "hide"}
                <span class="unsure">+{photoCount(result.unsureCount)}</span>
              {/if}
            </span>
          </Switch>
        {/if}
        {#if search.query.unsure !== "hide"}
          <Segmented
            label="보여줄 사진"
            options={[
              { value: "include", label: `모두 ${count(result.sureCount + result.unsureCount)}` },
              { value: "only", label: `애매만 ${count(result.unsureCount)}` },
            ]}
            value={search.query.unsure}
            onchange={showUnsure}
          />
        {/if}
        <span class="end">
          {#if tools && !selecting}
            <Button size="s" icon={FolderOutput} onclick={() => copy(result.photos)}>
              {photoCount(result.photos.length)} 폴더로 복사
            </Button>
            <Button size="s" icon={SquareCheck} onclick={() => (selecting = true)}>
              여러 장 선택
            </Button>
          {/if}
          <DropdownMenu.Root>
            <DropdownMenu.Trigger aria-label="더 보기" class="button secondary s more">
              <Ellipsis size={18} strokeWidth={1.75} />
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content class="menu" sideOffset={6} align="end">
                <DropdownMenu.Item
                  class="menu-item"
                  onSelect={() => {
                    navigation.saveTarget = { type: "search", query: search.query };
                    navigation.open("save");
                  }}
                >
                  <FilePen size={18} strokeWidth={1.75} />이 사진들의 파일에 태그 쓰기
                </DropdownMenu.Item>
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        </span>
      </header>
      {#if hasDateCondition && sources.length > 0}
        <div class="line">
          <span class="meta">날짜</span>
          {#if sources.length === 1 && search.query.dateSources.length === 0}
            <span class="meta">
              모두 {josa(SOURCE_NAMES[sources[0]?.source ?? "human"], "이에요/예요")}
            </span>
          {:else}
            <Segmented
              label="날짜 출처"
              look="plain"
              options={[
                { value: "all", label: `모두 ${count(sourceTotal)}` },
                ...sources.map(({ source, photos }) => ({
                  value: source,
                  label: `${SOURCE_NAMES[source]} ${count(photos)}`,
                })),
              ]}
              value={search.query.dateSources[0] ?? "all"}
              onchange={chooseSource}
            />
          {/if}
        </div>
      {/if}
      {#if notAnalyzed || result.undated || result.lessPrecise || partialTags.length}
        <p class="line meta hints">
          {#if notAnalyzed}
            <span>아직 분석 안 된 사진 {photoCount(notAnalyzed)}은 빠져 있어요</span>
          {/if}
          {#each partialTags as tag (tag.id)}
            <span>
              {josa(tag.name, "은/는")} 아직 {photoCount(tag.counts.notAnalyzed)}에 적용하지
              않았어요
              <LinkButton
                onclick={() => {
                  navigation.tag = tag.id;
                  navigation.open("tags");
                }}
              >
                이어서 적용
              </LinkButton>
            </span>
          {/each}
          {#if result.undated}
            <LinkButton onclick={showUndated}>
              날짜 모르는 {undatedWords || "사진"}
              {photoCount(result.undated)} 보기
            </LinkButton>
          {/if}
          {#if result.lessPrecise}
            <LinkButton onclick={showVague}>
              월을 모르는 {vagueYears.map((year) => `${year}년`).join(", ")} 사진 {photoCount(
                result.lessPrecise,
              )} 보기
            </LinkButton>
          {/if}
        </p>
      {/if}
    {/if}

    <div class="strips"><DisconnectedFolders /></div>
    {#if summary?.editQuestions && !results}
      <div class="strip">
        <Notice title="편집한 것 같은 사진 {photoCount(summary.editQuestions)}이 있어요">
          {#snippet actions()}
            <Button size="s" onclick={() => (editing = true)}>확인하기</Button>
          {/snippet}
        </Notice>
      </div>
    {/if}

    <div class="body">
      {#if search.error}
        <div class="center">
          <EmptyState icon={ImageOff} {...errorText()}>
            {#snippet actions()}
              <Button onclick={() => search.reload()}>다시 시도</Button>
            {/snippet}
          </EmptyState>
        </div>
      {:else if result && result.photos.length > 0}
        <div class={["grid", { railed: !results && undatedStart !== 0 }]}>
          <PhotoGrid
            bind:this={grid}
            bind:selected
            bind:selecting
            bind:active
            bind:current
            label={results ? "찾은 사진" : "모든 사진"}
            photos={result.photos}
            ratios={result.ratios}
            counts={sections.map((section) => section.count)}
            {lead}
            {describe}
            {unsure}
            {confirmed}
            posted={markedPosted}
            answers={results ? quickAnswer : undefined}
            onopen={open}
            subject={search.shown}
            startAt={search.scroll}
            inset={selected.size > 0 ? 80 : 0}
            onscroll={(top) => (search.scroll = top)}
          >
            {#snippet header(index)}
              {const section = $derived(sections[index])}
              {#if section}
                <GroupHeader
                  kind={section.kind}
                  count={section.count}
                  unsure={unsureIn[index]}
                  posted={postedSections[index]}
                >
                  {#snippet actions()}
                    {#if selecting}
                      <LinkButton onclick={() => toggleSection(index)}>
                        {photosOf(index).every((photo) => selected.has(photo))
                          ? "모두 해제"
                          : "모두 선택"}
                      </LinkButton>
                    {:else if section.kind.type === "undatedFolder"}
                      {const { relativePath } = $derived(section.kind)}
                      <Button
                        size="s"
                        icon={Calendar}
                        onclick={() =>
                          setDates(photosOf(index), `‘${folderName(relativePath)}’ 폴더의`)}
                      >
                        이 폴더 날짜 정하기
                      </Button>
                    {/if}
                  {/snippet}
                </GroupHeader>
              {/if}
            {/snippet}
          </PhotoGrid>
          {#if selected.size > 0}
            <SelectionBar count={selected.size} onclear={stopSelecting}>
              <PersonPicker onpick={setPerson} creates={!removesPeople}>
                {#snippet top()}
                  <div class="mode">
                    <Segmented
                      label="할 일"
                      options={[
                        { value: "add", label: "사진에 붙이기" },
                        { value: "remove", label: "사진에서 빼기" },
                      ]}
                      value={removesPeople ? "remove" : "add"}
                      onchange={(mode) => (removesPeople = mode === "remove")}
                    />
                  </div>
                {/snippet}
                {#snippet trigger(props)}
                  <Button {...props} icon={UserPlus}>인물 정하기</Button>
                {/snippet}
              </PersonPicker>
              <TagValueMenu onpick={setTag}>
                {#snippet trigger(props)}
                  <Button {...props} icon={TagIcon}>태그 정하기</Button>
                {/snippet}
              </TagValueMenu>
              <Button icon={Calendar} title="D" onclick={() => setDates(chosen)}>
                날짜 정하기
              </Button>
              <Button icon={FolderOutput} onclick={() => copy(chosen)}>폴더로 복사</Button>
              <Button
                icon={FilePen}
                onclick={() => {
                  navigation.saveTarget = { type: "photos", photos: chosen };
                  navigation.open("save");
                }}
              >
                파일에 태그 쓰기
              </Button>
            </SelectionBar>
          {/if}
        </div>
        {#if !results && undatedStart !== 0}
          <YearRail
            {sections}
            {current}
            onpick={(section) => {
              grid?.scrollToSection(section);
            }}
          />
        {/if}
      {:else if result && results}
        <div class="scroll"><NoResults /></div>
      {:else if result && library.folders}
        <div class="center">
          {#if reading}
            <EmptyState
              icon={Folder}
              title="사진을 읽고 있어요"
              text="읽은 사진부터 여기에 나타나요"
            />
          {:else}
            <EmptyState
              icon={ImageOff}
              title="이 폴더에는 볼 수 있는 사진이 없어요"
              text={skipped ? `${josa(skipped, "을/를")} 찾았어요` : undefined}
            >
              {#snippet actions()}
                <Button variant="primary" onclick={addFolder}>다른 폴더 고르기</Button>
              {/snippet}
            </EmptyState>
          {/if}
        </div>
      {/if}

      {#if search.newlyFound > 0 && result && result.photos.length > 0}
        <div class="waiting">
          <Button onclick={() => search.showWaiting()}>
            새로 찾은 사진 {photoCount(search.newlyFound)} 보기
          </Button>
        </div>
      {/if}

      {#if selecting && selected.size === 0}
        <div class="waiting low">
          <span>사진을 눌러 고르세요. Shift를 누르면 이어서 고를 수 있어요</span>
          <Button size="s" variant="ghost" onclick={stopSelecting}>그만 고르기</Button>
        </div>
      {/if}
    </div>
  </div>
{/if}

{#snippet quickAnswer(photo: PhotoId)}
  {#if asks(photo)}
    <QuickAnswer
      {photo}
      doubts={doubts.get(photo) ?? []}
      onanswer={(done) => answered(photo, done)}
    />
  {/if}
{/snippet}

<EditQuestions open={editing} onclose={() => (editing = false)} />

<DateSetter
  photos={dating?.photos ?? null}
  whose={dating?.whose}
  onclose={() => (dating = null)}
  ondone={() => {
    stopSelecting();
    active = nextPhoto ?? null;
    focusAfter = active;
  }}
/>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .center {
    display: grid;
    height: 100%;
  }

  .title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-4);
    min-height: 60px;
    padding: var(--sp-4) var(--page-x) var(--sp-1);
  }

  .new {
    padding: 5px 0;
  }

  .end {
    display: flex;
    gap: var(--sp-2);
    margin-left: auto;
  }

  .title :global(.more) {
    width: var(--h-s);
    padding: 0;
  }

  .unsure {
    color: var(--unsure);
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-3);
    padding: 0 var(--page-x) var(--sp-1);
  }

  .hints :global(button) {
    font-size: inherit;
  }

  .strip,
  .strips:not(:empty) {
    padding: var(--sp-1) var(--page-x);
  }

  .strips {
    display: grid;
    gap: var(--sp-2);
  }

  .body {
    position: relative;
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .grid {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .railed {
    --grid-end: var(--sp-2);
  }

  .scroll {
    flex: 1;
    overflow: auto;
  }

  .body > .center {
    flex: 1;
    overflow: auto;
  }

  .undated-title {
    display: flex;
    align-items: end;
    gap: var(--sp-2);
    height: 48px;
    padding-bottom: 10px;
  }

  .waiting {
    position: absolute;
    top: var(--sp-2);
    left: 50%;
    z-index: calc(var(--z-sticky) + 1);
    border-radius: var(--r-m);
    background: var(--raised);
    box-shadow: var(--shadow-2);
    translate: -50%;
  }

  .low {
    top: auto;
    bottom: var(--sp-4);
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-4);
    border-radius: var(--r-l);
    white-space: nowrap;
  }

  .mode {
    padding-bottom: var(--sp-2);
  }
</style>
