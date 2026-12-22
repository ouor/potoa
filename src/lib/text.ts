/** Words and numbers as DESIGN chapter 7 writes them. */
import { josa } from "es-hangul";
import type { DateSource, Tag, TagValue, ValueId } from "$lib/api";

export { josa };
/** "민수라고", "지은이라고" */
export const calledText = (name: string) =>
  `${name}${josa.pick(name, "이/가") === "이" ? "이라고" : "라고"}`;

export const count = (value: number) => value.toLocaleString("ko-KR");
export const photoCount = (value: number) => `${count(value)}장`;

/** `2023`, `2023-05`, `2023-05-01` or `2023-05-01T12:30:45`: only what is known. */
export function dateText(value: string): string {
  const [year, month, day] = value.slice(0, 10).split("-").map(Number);
  let text = `${year}년`;
  if (month) text += ` ${month}월`;
  if (day) text += ` ${day}일`;
  if (value.length > 10) {
    const [hour = 0, minute = "00"] = [Number(value.slice(11, 13)), value.slice(14, 16)];
    text += ` ${hour < 12 ? "오전" : "오후"} ${hour % 12 || 12}:${minute}`;
  }
  return text;
}

/** For what the app did, from UTC milliseconds: "오늘 오후 3:20", "12월 20일 오후 9:05". */
export function momentText(milliseconds: number, now = new Date()): string {
  const at = new Date(milliseconds);
  const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const days = Math.ceil((midnight - at.getTime()) / 86_400_000);
  const hour = at.getHours();
  const time = `${hour < 12 ? "오전" : "오후"} ${hour % 12 || 12}:${String(at.getMinutes()).padStart(2, "0")}`;
  if (days <= 0) return `오늘 ${time}`;
  if (days === 1) return `어제 ${time}`;
  const year = at.getFullYear() === now.getFullYear() ? "" : `${at.getFullYear()}년 `;
  return `${year}${at.getMonth() + 1}월 ${at.getDate()}일 ${time}`;
}

/** 20230501, 20230500 or 20230000: zeros are unknown. */
export function dayText(day: number): string {
  const [year, month, date] = [Math.floor(day / 10_000), Math.floor(day / 100) % 100, day % 100];
  return dateText([year, month, date].filter((part) => part > 0).join("-"));
}

export function rangeText(from: string, to: string): string {
  return from === to ? dateText(from) : `${dateText(from)} ~ ${dateText(to)}`;
}

/** Rounded, because it is an estimate: "약 2시간 50분", "약 12분", "1분 안에". */
export function durationText(seconds: number): string {
  if (seconds < 60) return "1분 안에";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `약 ${minutes}분`;
  const rounded = Math.round(minutes / 10) * 10;
  const rest = rounded % 60;
  return `약 ${Math.floor(rounded / 60)}시간${rest ? ` ${rest}분` : ""}`;
}

/** "약 12분 남음", "1분 안에 끝나요" */
export const leftText = (seconds: number): string =>
  `${durationText(seconds)} ${seconds < 60 ? "끝나요" : "남음"}`;

/** "약 12분 걸려요", "약 12분 더 걸려요", "1분 안에 끝나요" */
export const takesText = (seconds: number, more: "" | "더 " = ""): string =>
  seconds < 60 ? "1분 안에 끝나요" : `${durationText(seconds)} ${more}걸려요`;

export const SOURCE_NAMES: Record<DateSource, string> = {
  human: "직접 정함",
  capture: "촬영일",
  fileName: "파일 이름 날짜",
  post: "게시일",
};

export const findValue = (tag: Tag, value: ValueId): TagValue | undefined =>
  tag.values.find((candidate) => candidate.id === value);

/** A value that is understood without its tag: "바다", "음식", "음식: 아니오". */
export function valueName(tag: Tag, value: TagValue): string {
  if (value.role === "yes") return tag.name;
  return value.role === "normal" ? value.label : `${tag.name}: ${value.label}`;
}

/**
 * From the added folder on: `제주\IMG_1.HEIC` of `D:\사진\제주`. All of it when the file is in
 * none of them, or when the folder is a whole drive.
 */
export function pathInFolder(path: string, folders: { path: string }[]): string {
  const roots = folders
    .map((folder) => folder.path.replace(/\\+$/, ""))
    .filter((root) => path.toLowerCase().startsWith(`${root.toLowerCase()}\\`))
    .sort((a, b) => b.length - a.length);
  const parent = roots[0]?.lastIndexOf("\\") ?? -1;
  return path.slice(parent + 1);
}

/** "2023", "2023-7", "2023.07.01", "2023년 7월" as `2023-07-01`, or `null`. */
export function readDate(text: string): string | null {
  const parts = text.trim().match(/\d+/g);
  if (!parts || parts.length > 3 || !/^[\d\s.\-/년월일]+$/.test(text)) return null;
  const [year = "", ...rest] = parts;
  if (!/^\d{4}$/.test(year) || rest.some((part) => part.length > 2)) return null;
  const value = [year, ...rest.map((part) => part.padStart(2, "0"))].join("-");
  return isRealDate(value) ? value : null;
}

/** `2023-02-30` is not. */
export function isRealDate(value: string): boolean {
  const [year = 0, month = 1, day = 1] = value.split("-").map(Number);
  const date = new Date(Date.UTC(year, month - 1, day));
  return date.getUTCMonth() === month - 1 && date.getUTCDate() === day;
}

/** Today at the precision of `like`, to compare as text. */
export function todayLike(like: string): string {
  const now = new Date();
  const pad = (part: number) => String(part).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`.slice(
    0,
    like.length,
  );
}

/** The values worth naming in one line: "집, 식당, 바다, 산, 도심", "예, 아니오". */
export const valuesText = (tag: Tag) =>
  tag.values
    .filter((value) => value.role !== "none" || tag.builtin === "people")
    .map((value) => value.label)
    .join(", ");

/** For estimates: 3,214 is "3,200", 87 is "90". */
export function roughCount(value: number): string {
  const step = value >= 1000 ? 100 : value >= 20 ? 10 : 1;
  return count(Math.round(value / step) * step);
}

/** As on the pages the files come from: 1,099,636,928 is "1.10". */
export const gigabytes = (bytes: number, digits = 1) => (bytes / 1e9).toFixed(digits);
export const bytesText = (bytes: number, digits = 2) => `${gigabytes(bytes, digits)}GB`;
/** For sizes from one photo to a whole drive: "0.4MB", "48MB", "1.2GB", "212GB". */
export function sizeText(bytes: number): string {
  const [value, unit] = bytes < 999.5e6 ? [bytes / 1e6, "MB"] : [bytes / 1e9, "GB"];
  if (value >= 9.95) return `${count(Math.round(value))}${unit}`;
  return `${Math.max(0.1, value).toFixed(1)}${unit}`;
}
