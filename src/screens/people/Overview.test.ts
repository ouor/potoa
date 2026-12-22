import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, test, vi } from "vitest";
import { commands } from "$lib/api";
import { library } from "$lib/app/library.svelte";
import Overview from "./Overview.svelte";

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

test("a face that got a name meanwhile is not named again", async () => {
  const { second } = await groups();
  render(Overview, { from: null, onopen: () => {} });
  const field = await screen.findByLabelText(`이 사람의 이름, 사진 ${second.photos}장`);
  field.focus();
  await fireEvent.input(field, { target: { value: "하준" } });
  const real = commands.getPhoto;
  const getPhoto = vi.spyOn(commands, "getPhoto").mockImplementation(async (photo) => {
    const answer = await real(photo);
    if (answer.status === "error") return answer;
    const faces = answer.data.faces.map((each) => ({ ...each, person: 1 }));
    return { ...answer, data: { ...answer.data, faces } };
  });
  const name = vi.spyOn(commands, "nameGroup");
  await fireEvent.keyDown(field, { key: "Enter" });
  await vi.waitFor(() => expect(getPhoto).toHaveBeenCalled());
  await new Promise((done) => setTimeout(done, 100));
  expect(name).not.toHaveBeenCalled();
});
