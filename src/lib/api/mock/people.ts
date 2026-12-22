/** The people screen, and naming faces elsewhere. */
import { changed, fail, find, ok, photos, type Answers } from "./core";
import { PEOPLE } from "./library";
import { scene } from "./scenes";

export const peopleAnswers: Answers = {
  moveFaces: (faces, target) => {
    if (target.type !== "person") return fail("notImplemented");
    const ids = faces.map((face) => Math.floor(face / 10));
    return changed("people", find(ids), (photo) => photo.people.set(target.id, "yes"));
  },
  createPerson: (name) => {
    if ([...PEOPLE.values()].includes(name)) return fail("invalidInput", "name");
    const id = PEOPLE.size + 1;
    PEOPLE.set(id, name);
    return ok(id);
  },
  getPeople: () => {
    const inPhotos = (id: number) => photos.filter((p) => p.people.has(id));
    const people = [...PEOPLE].map(([id, name]) => {
      const found = inPhotos(id);
      const cover = found.find((p) => p.picture.faces.length > 0);
      return { id, name, photos: found.length, cover: cover ? cover.id * 10 : null };
    });
    const strangers = photos.filter((p) => p.picture.faces.length > 0).slice(0, 27);
    return ok({
      stage: scene.analyzed > 0 ? "done" : "notStarted",
      people: people.sort((a, b) => b.photos - a.photos),
      unnamed: strangers.map((p, i) => ({ id: 200 + i, photos: 80 - i * 2, cover: p.id * 10 })),
      hidden: [],
      questions: strangers.length > 0 ? 4 : 0,
    });
  },
};
