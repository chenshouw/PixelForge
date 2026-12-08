import type { DetectionDto, RectDto } from '../../types/ipc';

interface DetectPanelProps {
  detections: DetectionDto[];
  onConfirm: (regions: RectDto[]) => void;
}

export function DetectPanel({ detections, onConfirm }: DetectPanelProps) {
  return (
    <aside className="panel">
      <h3>敏感信息清单</h3>
      {detections.length === 0 ? (
        <p className="muted">暂无识别结果</p>
      ) : (
        <ul>
          {detections.map((item, index) => (
            <li key={`${item.kind}-${index}`}>
              {item.kind} · {item.text} · {(item.confidence * 100).toFixed(0)}%
            </li>
          ))}
        </ul>
      )}
      <button
        type="button"
        disabled={detections.length === 0}
        onClick={() => onConfirm(detections.map((item) => item.rect))}
      >
        确认打码
      </button>
    </aside>
  );
}
