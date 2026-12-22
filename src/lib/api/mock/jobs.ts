/** Background work and its questions. */
import type { ProblemFile } from "../bindings";
import { emit, endJob, fail, ok, overview, setJob, type Answers } from "./core";
import { scene } from "./scenes";

let problems: ProblemFile[] = scene.noFolders
  ? []
  : [
      ...["2016\\여행\\.potoa-7-1.바다.jpg.bak", "2019\\.potoa-7-3.bak"]
        .filter(() => scene.blocked)
        .map((name): ProblemFile => ({
          path: `D:\\가족사진\\${name}`,
          code: "originalLeft",
          file: null,
        })),
      { path: "D:\\가족사진\\2016\\여행\\IMG_0031.JPG", code: "fileCorrupt", file: 1 },
      { path: "D:\\가족사진\\2019\\DSC01188.ARW", code: "fileCorrupt", file: 2 },
      { path: "D:\\가족사진\\2022\\IMG_5520.HEIC", code: "modelFailed", file: 3 },
      { path: "D:\\가족사진\\2022\\IMG_5521.HEIC", code: "modelTimeout", file: 4 },
      ...Array.from({ length: scene.disconnected ? 27 : 3 }, (_, i): ProblemFile => ({
        path: `D:\\휴대폰 백업\\카카오톡\\IMG_0${431 + i}.JPG`,
        code: "fileInUse",
        file: null,
      })),
    ];

export const jobAnswers: Answers = {
  startNewPhotos: () => {
    scene.newPhotos = 0;
    emit({ type: "libraryChanged" });
    return ok(2);
  },

  listProblemFiles: () => ok(problems),
  retryProblemFiles: (paths) => {
    // The broken ones stay broken.
    const isGone = ({ path, code }: ProblemFile) =>
      code !== "fileCorrupt" && (paths.length === 0 || paths.includes(path));
    problems = problems.filter((problem) => !isGone(problem));
    emit({ type: "libraryChanged" });
    return ok(null);
  },
  showProblemFile: (path) =>
    problems.some((problem) => problem.path === path) ? ok(null) : fail("notFound"),

  getJobs: () => ok(overview()),
  pauseJob: () => {
    setTimeout(() => void setJob({ status: "paused" }), 1500);
    return setJob({ status: "pausing" });
  },
  cancelJob: () => {
    endJob(false);
    return ok(null);
  },
  resumeJob: () => setJob({ status: "running", problem: null }),
};
