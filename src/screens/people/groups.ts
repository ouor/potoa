import {
  CommandError,
  commands,
  type ClusterCard,
  type ClusterId,
  type FaceId,
  type Group,
  type Outcome,
  type PhotoId,
} from "$lib/api";
import { say } from "$lib/app/toasts.svelte";

export const groupKey = (group: Group) => `${group.type}:${group.id}`;

/** What an answer holds; `null` when it is about something that is gone. */
async function ifThere<T>(outcome: Promise<Outcome<T>>): Promise<T | null> {
  const answer = await outcome;
  if (answer.status === "ok") return answer.data;
  if (answer.error.code === "notFound") return null;
  throw new CommandError(answer.error);
}

/**
 * The face a name is typed for. While faces are being found, groups without a name are made
 * again, and one may hold other faces than before: only the face stays itself, so a name
 * belongs to the face first seen and never to a group. Errors are thrown, not remembered.
 */
export class SeenFace {
  readonly face: FaceId;
  #photo: PhotoId | null;

  constructor(face: FaceId, photo: PhotoId | null = null) {
    this.face = face;
    this.#photo = photo;
  }

  /** Finds the photo of the face in the group it was seen in, before that can change. */
  async findPhoto(seenIn: ClusterId): Promise<PhotoId | null> {
    if (this.#photo === null) {
      const group = await ifThere(commands.getGroup({ type: "cluster", id: seenIn }));
      this.#photo = group?.faces.find(({ face }) => face === this.face)?.photo ?? null;
    }
    return this.#photo;
  }

  /** The group the face is in now. `null`: it has a name by now, or is gone. */
  async group(seenIn: ClusterId): Promise<ClusterId | null> {
    const photo = await this.findPhoto(seenIn);
    const now = photo === null ? null : await ifThere(commands.getPhoto(photo));
    const found = now?.faces.find(({ id }) => id === this.face);
    return typeof found?.person === "number" ? null : (found?.cluster ?? null);
  }
}

/** Says that the face a name was typed for is somebody else's by now. */
export const sayGone = () => say("그사이 바뀐 얼굴이에요. 적던 이름은 지웠어요");

type Cards = { unnamed: ClusterCard[]; hidden: ClusterCard[] };

/**
 * What to show when the groups have changed. While names are being typed (`held`), those
 * cards stay as they are and the others keep their order, so that no field moves, loses the
 * focus or stands below another face. New groups come last.
 */
export function settle(shown: Cards, now: Cards, held: ReadonlySet<ClusterId>): Cards {
  if (held.size === 0) return { unnamed: now.unnamed, hidden: now.hidden };
  const list = (before: ClusterCard[], after: ClusterCard[]) => {
    const fresh = new Map(after.map((card) => [card.id, card]));
    const kept = before.flatMap((card) =>
      held.has(card.id) ? [card] : (fresh.get(card.id) ?? []),
    );
    const known = new Set([...held, ...kept.map(({ id }) => id)]);
    return [...kept, ...after.filter(({ id }) => !known.has(id))];
  };
  return {
    unnamed: list(shown.unnamed, now.unnamed),
    hidden: list(shown.hidden, now.hidden),
  };
}

/** Why a name cannot be used, before asking Rust. */
export function nameError(name: string): string | null {
  if (name.trim() === "") return "이름을 적어 주세요";
  if (name.trim().length > 20) return "20자까지 쓸 수 있어요";
  if (/[,;]/.test(name)) return "쉼표와 세미콜론은 쓸 수 없어요";
  return null;
}
