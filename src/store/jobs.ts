import { create } from 'zustand';
import type { Job } from '../types/domain';

interface JobState {
  jobs: Record<string, Job>;
  upsert: (job: Job) => void;
  setProgress: (jobId: string, percent: number, stage: string) => void;
  remove: (jobId: string) => void;
}

export const useJobStore = create<JobState>((set) => ({
  jobs: {},
  upsert: (job) => set((state) => ({ jobs: { ...state.jobs, [job.id]: job } })),
  setProgress: (jobId, percent, stage) =>
    set((state) => {
      const job = state.jobs[jobId];
      if (!job) return state;
      return { jobs: { ...state.jobs, [jobId]: { ...job, progress: percent, stage } } };
    }),
  remove: (jobId) =>
    set((state) => {
      const jobs = { ...state.jobs };
      delete jobs[jobId];
      return { jobs };
    }),
}));
