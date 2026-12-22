/** Background work and its questions. */
import { emit, ok, overview, setJob, type Answers } from "./core";
import { scene } from "./scenes";

export const jobAnswers: Answers = {
  startNewPhotos: () => {
    scene.newPhotos = 0;
    emit({ type: "libraryChanged" });
    return ok(2);
  },

  getJobs: () => ok(overview()),
  pauseJob: () => {
    setTimeout(() => void setJob({ status: "paused" }), 1500);
    return setJob({ status: "pausing" });
  },
  resumeJob: () => setJob({ status: "running", problem: null }),
};
