import type { Job } from '../../types/domain';

interface JobPanelProps {
  jobs: Job[];
  onCancel: (jobId: string) => void;
}

export function JobPanel({ jobs, onCancel }: JobPanelProps) {
  return (
    <aside className="panel">
      <h3>任务进度</h3>
      {jobs.length === 0 ? <p className="muted">暂无任务</p> : null}
      <ul>
        {jobs.map((job) => (
          <li key={job.id}>
            <div>
              {job.kind} · {job.status} · {job.progress}%
            </div>
            <div className="muted">{job.stage}</div>
            {job.status === 'running' || job.status === 'waiting' ? (
              <button type="button" onClick={() => onCancel(job.id)}>
                取消
              </button>
            ) : null}
          </li>
        ))}
      </ul>
    </aside>
  );
}
