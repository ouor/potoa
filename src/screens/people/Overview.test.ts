import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import { say, sayError } from "$lib/app/toasts.svelte";
import Overview from "./Overview.svelte";

vi.mock("$lib/app/toasts.svelte", { spy: true });

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

test("the groups are read once, and once more after a change", async () => {
  const getPeople = vi.spyOn(commands, "getPeople");
  render(Overview, { from: null, onopen: () => {} });
  await screen.findByRole("heading", { name: "누구인가요?" });
  const rest = () => new Promise((done) => setTimeout(done, 300));
  await rest();
  expect(getPeople).toHaveBeenCalledTimes(1);
  library.changed(false);
  await rest();
  expect(getPeople).toHaveBeenCalledTimes(2);
});

async function groups() {
  const overview = await commands.getPeople();
  const [first, second, ...rest] = overview.status === "ok" ? overview.data.unnamed : [];
  if (overview.status === "error" || !first || !second) throw new Error("no groups");
  return { overview: overview.data, first, second, rest };
}

test("a name being typed keeps its field and its face while groups are made again", async () => {
  const { overview, first, second, rest } = await groups();
  render(Overview, { from: null, onopen: () => {} });
  const field = await screen.findByLabelText(`이 사람의 이름, 사진 ${second.photos}장`);
  if (!(field instanceof HTMLInputElement)) throw new Error("no field");
  const image = () => field.closest("li")?.querySelector("img")?.src;
  const face = image();
  field.focus();
  await fireEvent.input(field, { target: { value: "하준" } });

  // Its group became part of a bigger one, which is now the first.
  const bigger = { id: 900, photos: 400, cover: rest[0]?.cover ?? 0 };
  const getPeople = vi.spyOn(commands, "getPeople").mockResolvedValue({
    status: "ok",
    data: { ...overview, unnamed: [bigger, ...rest.toReversed(), first] },
  });
  const real = commands.getPhoto;
  vi.spyOn(commands, "getPhoto").mockImplementation(async (photo) => {
    const answer = await real(photo);
    if (answer.status === "error") return answer;
    const faces = answer.data.faces.map((each) =>
      each.id === second.cover ? { ...each, cluster: bigger.id } : each,
    );
    return { ...answer, data: { ...answer.data, faces } };
  });
  library.changed(false);
  await vi.waitFor(() => expect(getPeople).toHaveBeenCalled());
  await new Promise((done) => setTimeout(done, 100));
  expect(field.isConnected).toBe(true);
  expect(document.activeElement).toBe(field);
  expect(field.value).toBe("하준");
  expect(image()).toBe(face);

  const error = { code: "internal", detail: "x", field: null, shortage: null } as const;
  const name = vi.spyOn(commands, "nameGroup").mockResolvedValue({ status: "error", error });
  await fireEvent.keyDown(field, { key: "Enter" });
  await vi.waitFor(() => expect(name).toHaveBeenCalledTimes(1));
  expect(name).toHaveBeenCalledWith(
    { group: { type: "cluster", id: bigger.id }, faces: [second.cover] },
    "하준",
  );
});

const rest = () => new Promise((done) => setTimeout(done, 150));

/** The field of the second group, with a name half typed. */
async function type(name: string) {
  const known = await groups();
  render(Overview, { from: null, onopen: () => {} });
  const field = await screen.findByLabelText<HTMLInputElement>(
    `이 사람의 이름, 사진 ${known.second.photos}장`,
  );
  field.focus();
  await fireEvent.input(field, { target: { value: name } });
  await rest();
  return { ...known, field };
}

/** The face of `card` belongs to somebody now, and its group goes on with another face. */
function takeFace({ overview, second }: Awaited<ReturnType<typeof groups>>, other: number) {
  const unnamed = overview.unnamed.map((card) =>
    card.id === second.id ? { ...card, cover: other } : card,
  );
  vi.spyOn(commands, "getPeople").mockResolvedValue({
    status: "ok",
    data: { ...overview, unnamed },
  });
  const real = commands.getPhoto;
  vi.spyOn(commands, "getPhoto").mockImplementation(async (photo) => {
    const answer = await real(photo);
    if (answer.status === "error") return answer;
    const faces = answer.data.faces.map((each) =>
      each.id === second.cover ? { ...each, person: 1, cluster: null } : each,
    );
    return { ...answer, data: { ...answer.data, faces } };
  });
}
const enter = async (field: HTMLElement) => {
  await fireEvent.keyDown(field, { key: "Enter" });
  await rest();
};
const refused = (code: "stale" | "internal") =>
  ({ status: "error", error: { code, detail: "x", field: null, shortage: null } }) as const;

test("a name typed for a face that is somebody by now never goes to the next face", async () => {
  const { field, ...known } = await type("새사람");
  takeFace(known, known.rest[0]?.cover ?? 0);
  const name = vi.spyOn(commands, "nameGroup");
  await enter(field);
  expect(vi.mocked(say).mock.lastCall?.[0]).toContain("그사이 바뀐 얼굴이에요");
  expect(field.value).toBe("");
  await enter(field);
  await enter(document.activeElement as HTMLElement);
  expect(name).not.toHaveBeenCalled();
  // What the user types next without looking goes nowhere either.
  expect(document.activeElement?.tagName).toBe("H2");
});

test("a refused name stays with its face, or goes when the face is somebody by now", async () => {
  const { field, ...known } = await type("새사람");
  const name = vi.spyOn(commands, "nameGroup").mockResolvedValueOnce(refused("stale"));
  await enter(field);
  expect(field.value).toBe("새사람");
  takeFace(known, known.rest[0]?.cover ?? 0);
  name.mockResolvedValueOnce(refused("stale"));
  await enter(field);
  expect(field.value).toBe("");
  expect(name.mock.calls.every(([{ faces }]) => faces.join() === `${known.second.cover}`)).toBe(
    true,
  );
});

test("a photo that could not be read is said as it is, and asked for again", async () => {
  vi.spyOn(commands, "getGroup")
    .mockResolvedValueOnce(refused("internal"))
    .mockResolvedValueOnce(refused("internal"));
  const { field, second } = await type("새사람");
  const name = vi.spyOn(commands, "nameGroup").mockResolvedValue(refused("internal"));
  await enter(field);
  expect(sayError).toHaveBeenCalledTimes(1);
  expect(field.value).toBe("새사람");
  expect(name).not.toHaveBeenCalled();
  await enter(field);
  expect(name.mock.calls[0]?.[0].faces).toEqual([second.cover]);
});

test("merging others leaves a name being typed with its face", async () => {
  const { overview } = await groups();
  const { field, ...known } = await type(overview.people[0]?.name ?? "");
  const image = () => field.closest("li")?.querySelector("img")?.src;
  const face = image();
  await enter(field);
  await fireEvent.click(await screen.findByRole("button", { name: "다른 이름 쓰기" }));
  await rest();
  await fireEvent.input(field, { target: { value: "새사람" } });
  await fireEvent.click(screen.getByRole("button", { name: "직접 골라 합치기" }));
  const faces = document.querySelectorAll<HTMLElement>("ul.unnamed .pick");
  await fireEvent.click(faces[2] as HTMLElement);
  await fireEvent.click(faces[3] as HTMLElement);
  const merge = vi
    .spyOn(commands, "mergeGroups")
    .mockResolvedValue({ status: "ok", data: { id: 1, kind: "merge", count: 1 } });
  await fireEvent.click(screen.getByRole("button", { name: "합치기" }));
  await fireEvent.click(
    (await screen.findAllByRole("button", { name: "합치기" })).at(-1) as HTMLElement,
  );
  await vi.waitFor(() => expect(merge).toHaveBeenCalled());
  takeFace(known, known.rest[0]?.cover ?? 0);
  library.changed(false);
  await rest();
  expect(field.value).toBe("새사람");
  expect(image()).toBe(face);
});

test("a group merged by hand leaves with the name half typed for it", async () => {
  const { field, ...known } = await type("새사람");
  await fireEvent.click(screen.getByRole("button", { name: "직접 골라 합치기" }));
  const faces = document.querySelectorAll<HTMLElement>("ul.unnamed .pick");
  await fireEvent.click(faces[0] as HTMLElement);
  await fireEvent.click(faces[1] as HTMLElement);
  await fireEvent.click(screen.getByRole("button", { name: "합치기" }));
  await fireEvent.click(
    (await screen.findAllByRole("button", { name: "합치기" })).at(-1) as HTMLElement,
  );
  await vi.waitFor(() => expect(field.value).toBe(""));
  expect(known.second.id).toBeGreaterThan(0);
});

test("without unnamed people nobody is counted, and faces of few photos stay in reach", async () => {
  const { overview, first } = await groups();
  vi.spyOn(commands, "getPeople").mockResolvedValue({
    status: "ok",
    data: { ...overview, unnamed: [], hidden: [first] },
  });
  render(Overview, { from: null, onopen: () => {} });
  const more = await screen.findByRole("button", { name: "몇 장만 나온 얼굴 1개 보기" });
  expect(screen.queryByText(/이름 없는 사람 0명/)).toBeNull();
  expect(screen.queryByRole("heading", { name: "누구인가요?" })).toBeNull();
  await fireEvent.click(more);
  expect(screen.getByRole("heading", { name: "누구인가요?" })).toBeTruthy();
  expect(screen.queryByText(/이름 없는 사람 0명/)).toBeNull();
});
