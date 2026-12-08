import { useState } from 'react';
import { JobPanel } from '../components/panels/JobPanel';
import { useJob } from '../hooks/useJob';
import { useIpc } from '../hooks/useIpc';

export function AnimateView() {
  const ipc = useIpc();
  const { jobs, track, cancel } = useJob();
  const [frames, setFrames] = useState('');
  const [output, setOutput] = useState('');
  const [delay, setDelay] = useState(120);
  const [message, setMessage] = useState('');

  return (
    <section className="view">
      <header className="view-header">
        <div>
          <h2>动图制作</h2>
          <p className="muted">帧序列、时间轴与优化导出</p>
        </div>
      </header>
      <div className="workspace">
        <div className="canvas-column">
          <label className="field">
            帧文件（每行一个路径）
            <textarea rows={8} value={frames} onChange={(event) => setFrames(event.target.value)} />
          </label>
          <label className="field">
            输出路径
            <input value={output} onChange={(event) => setOutput(event.target.value)} />
          </label>
          <label className="field">
            帧延迟（毫秒）
            <input type="number" min={20} value={delay} onChange={(event) => setDelay(Number(event.target.value))} />
          </label>
          <button
            type="button"
            disabled={frames.trim().length === 0 || output.trim().length === 0}
            onClick={() => void track(ipc.buildAnimation(
              frames.split(/\r?\n/).map((item) => item.trim()).filter(Boolean),
              { delay_ms: delay, loop_count: 0 },
              output,
            ), 'build_animation').then(() => setMessage('动图合成任务已提交')).catch((error: unknown) => {
              setMessage(error instanceof Error ? error.message : String(error));
            })}
          >
            合成动图
          </button>
          <p className="status" role="status">{message}</p>
        </div>
        <div className="side-column">
          <JobPanel jobs={jobs} onCancel={(id) => void cancel(id)} />
        </div>
      </div>
    </section>
  );
}
