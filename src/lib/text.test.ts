import { expect, test } from "vitest";
import {
  dateText,
  durationText,
  josa,
  leftText,
  momentText,
  pathInFolder,
  readDate,
  takesText,
} from "./text";

test("dates show only what is known", () => {
  expect(dateText("2023")).toBe("2023년");
  expect(dateText("2023-07")).toBe("2023년 7월");
  expect(dateText("2023-07-29")).toBe("2023년 7월 29일");
  expect(dateText("2023-07-29T14:14:05")).toBe("2023년 7월 29일 오후 2:14");
  expect(dateText("2023-07-29T00:05:00")).toBe("2023년 7월 29일 오전 12:05");
});

test("durations are rounded", () => {
  expect(durationText(40)).toBe("1분 안에");
  expect(takesText(40, "더 ")).toBe("1분 안에 끝나요");
  expect(takesText(700, "더 ")).toBe("약 12분 더 걸려요");
  expect(leftText(700)).toBe("약 12분 남음");
  expect(durationText(700)).toBe("약 12분");
  expect(durationText(10_200)).toBe("약 2시간 50분");
  expect(durationText(7_190)).toBe("약 2시간");
});

test("particles follow the word", () => {
  expect(josa("2023년 7월", "으로/로")).toBe("2023년 7월로");
  expect(josa("바다", "이/가")).toBe("바다가");
  expect(josa("산", "이/가")).toBe("산이");
});

test("long paths keep both ends", () => {
  const folders = [{ path: "C:\\사진\\집" }, { path: "C:\\사진\\집\\제주" }, { path: "E:\\" }];
  expect(pathInFolder("c:\\사진\\집\\2023\\1.jpg", folders)).toBe("집\\2023\\1.jpg");
  expect(pathInFolder("C:\\사진\\집\\제주\\1.jpg", folders)).toBe("제주\\1.jpg");
  expect(pathInFolder("C:\\사진\\집들이\\1.jpg", folders)).toBe("C:\\사진\\집들이\\1.jpg");
  expect(pathInFolder("E:\\여름\\1.jpg", folders)).toBe("E:\\여름\\1.jpg");
});

test("typed dates are read in the usual spellings", () => {
  expect(readDate("2023")).toBe("2023");
  expect(readDate("2023-7")).toBe("2023-07");
  expect(readDate("2023. 7. 1")).toBe("2023-07-01");
  expect(readDate("2023년 7월")).toBe("2023-07");
  for (const wrong of ["", "23-07", "2023-13", "2023-02-30", "2023-07-01-05", "7월"]) {
    expect(readDate(wrong)).toBeNull();
  }
});

test("moments are told from today", () => {
  const now = new Date(2026, 11, 22, 9, 0);
  const at = (...parts: [number, number, number, number, number]) =>
    momentText(new Date(...parts).getTime(), now);
  expect(at(2026, 11, 22, 0, 5)).toBe("오늘 오전 12:05");
  expect(at(2026, 11, 21, 23, 59)).toBe("어제 오후 11:59");
  expect(at(2026, 11, 21, 0, 0)).toBe("어제 오전 12:00");
  expect(at(2026, 11, 20, 21, 5)).toBe("12월 20일 오후 9:05");
  expect(at(2025, 11, 20, 12, 0)).toBe("2025년 12월 20일 오후 12:00");
});
