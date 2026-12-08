import { useEffect, useState } from 'react';
import { useIpc } from '../hooks/useIpc';
import { useSettingsStore } from '../store/settings';
import type { LocalMetricsDto } from '../types/ipc';

const MODELS = ['lama-inpaint', 'realesrgan-x4', 'rmbg-matting'];

export function SettingsView() {
  const ipc = useIpc();
  const metricsOptIn = useSettingsStore((state) => state.metricsOptIn);
  const setMetricsOptIn = useSettingsStore((state) => state.setMetricsOptIn);
  const [metrics, setMetrics] = useState<LocalMetricsDto | null>(null);
  const [message, setMessage] = useState('');

  useEffect(() => {
    void ipc.exportMetrics().then(setMetrics).catch((error: unknown) => {
      setMessage(error instanceof Error ? error.message : String(error));
    });
  }, [ipc]);

  return (
    <section className="view">
      <header className="view-header">
        <div>
          <h2>设置与统计</h2>
          <p className="muted">模型管理、缓存清理与本地统计</p>
        </div>
      </header>
      <div className="workspace">
        <div className="canvas-column">
          <div className="panel">
            <h3>隐私</h3>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={metricsOptIn}
                onChange={(event) => setMetricsOptIn(event.target.checked)}
              />
              加入体验改进计划（默认关闭）
            </label>
            <p className="muted">
              图片处理路径零网络请求。仅在你主动下载模型，或明确授权后才存在独立网络出口。
            </p>
          </div>
          <div className="panel">
            <h3>本地匿名统计</h3>
            {metrics ? (
              <ul>
                {Object.entries(metrics.counters).map(([key, value]) => (
                  <li key={key}>{key}：{value}</li>
                ))}
              </ul>
            ) : <p className="muted">暂无统计数据</p>}
          </div>
          <p className="status" role="status">{message}</p>
        </div>
        <div className="side-column">
          <div className="panel">
            <h3>模型</h3>
            <ul>
              {MODELS.map((model) => (
                <li key={model}>
                  {model}
                  <button type="button" onClick={() => void ipc.downloadModel(model)
                    .then(() => setMessage(`${model} 下载任务已提交`))
                    .catch((error: unknown) => {
                      setMessage(error instanceof Error ? error.message : String(error));
                    })}
                  >
                    下载
                  </button>
                </li>
              ))}
            </ul>
          </div>
        </div>
      </div>
    </section>
  );
}
