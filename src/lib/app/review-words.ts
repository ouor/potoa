/** Questions of the review as people say them (DESIGN chapter 7, S9). */
import type { Tag, TagValue } from "$lib/api";
import { josa } from "$lib/text";

/** Sentences of built-in tags, without "모두". */
const READY: Record<string, string> = {
  "people:0": "사람이 없는 사진인가요?",
  "people:1": "한 명이 맞나요?",
  "people:2": "두 명이 맞나요?",
  "people:many": "여러 명이 맞나요?",
  "place:unknown": "실내인지 실외인지 알 수 없는 사진인가요?",
  "food:true": "음식 사진인가요?",
  "food:false": "음식이 없는 사진인가요?",
  "pet:true": "반려동물 사진인가요?",
  "pet:false": "반려동물이 없는 사진인가요?",
  "venue:none": "여기 있는 장소가 아닌 사진인가요?",
  "selfie:true": "셀카인가요?",
  "selfie:false": "셀카가 아닌 사진인가요?",
  "event:none": "여기 있는 행사가 아닌 사진인가요?",
  "poor:true": "흔들리거나 어두운 사진인가요?",
  "poor:false": "흔들리거나 어둡지 않은 사진인가요?",
};

/** "바다가 맞나요?" */
export function reviewQuestion(tag: Tag, value: TagValue): string {
  const ready = tag.builtin && !tag.edited ? READY[`${tag.builtin}:${value.key}`] : undefined;
  if (ready) return ready;
  if (value.role === "yes") return `‘${tag.name}’${josa.pick(tag.name, "이/가")} 맞나요?`;
  if (value.role === "no") return `‘${tag.name}’${josa.pick(tag.name, "이/가")} 아닌 사진인가요?`;
  return `${josa(value.label, "이/가")} 맞나요?`;
}

/** What the photos of a value are called after the review: "바다", "음식", "음식 아님". */
export function reviewName(tag: Tag, value: TagValue): string {
  if (value.role === "yes") return tag.name;
  return value.role === "no" ? `${tag.name} 아님` : value.label;
}
