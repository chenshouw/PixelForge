import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { useEffect } from 'react';
import { useJobStore } from '../store/jobs';
import type { Job } from '../types/domain';
import {
  IPC_EVENTS,
  type BatchArgs,
  type JobFinishedPayload,
  type JobProgressPayload,
  type JobStatusPayload,
} from '../types/ipc';
import { ipc } from './useIpc';

export function useJob() {
  const jobMap = useJobStore((state) => state.jobs);
  const upsert = useJobStore((state) => state.upsert);
  const setProgress = useJobStore((state) => state.setProgress);
  const remove = useJobStore((state) => state.remove);

  useEffect(() => {
    let cancelled = false;
    const unlisteners: UnlistenFn[] = [];
    const register = async <T,>(event: string, handler: (payload: T) => void) => {
      const unlisten = await listen<T>(event, (message) => handler(message.payload));
      if (cancelled) unlisten();
      else unlisteners.push(unlisten);
    };

    void register<JobStatusPayload>(IPC_EVENTS.jobStatus, (payload) => {
      const job = useJobStore.getState().jobs[payload.job_id];
      if (job) upsert({ ...job, status: payload.status });
      else upsert({
        id: payload.job_id,
        kind: 'unknown',
        status: payload.status,
        progress: 0,
        stage: 'queued',
        created_at: new Date().toISOString(),
      });
    });
    void register<JobProgressPayload>(IPC_EVENTS.jobProgress, (payload) => {
      setProgress(payload.job_id, payload.percent, payload.stage);
    });
    void register<JobFinishedPayload>(IPC_EVENTS.jobFinished, (payload) => {
      const job = useJobStore.getState().jobs[payload.job_id];
      if (job) {
        upsert({ ...job, status: payload.error ? 'failed' : 'succeeded', progress: 100 });
      }
    });

    return () => {
      cancelled = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [setProgress, upsert]);

  const track = async (promise: Promise<string>, kind: string) => {
    const id = await promise;
    const job: Job = {
      id,
      kind,
      status: 'waiting',
      progress: 0,
      stage: 'queued',
      created_at: new Date().toISOString(),
    };
    if (!useJobStore.getState().jobs[id]) upsert(job);
    return id;
  };

  return {
    jobs: Object.values(jobMap).sort((a, b) => b.created_at.localeCompare(a.created_at)),
    track,
    cancel: (jobId: string) => ipc.cancelJob(jobId),
    clear: remove,
    submitBatch: (args: BatchArgs) => track(ipc.runBatch(args), 'run_batch'),
  };
}
