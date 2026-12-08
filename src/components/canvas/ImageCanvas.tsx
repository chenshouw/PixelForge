import { useCallback, useEffect, useRef, useState } from 'react';
import type { RectDto } from '../../types/ipc';
import { formatIpcError } from '../../utils/error';

interface ImageCanvasProps {
  docId: string | null;
  width: number;
  height: number;
  revision: number;
  /** 由 hooks 层提供的真实预览加载函数。 */
  loadPreview?: (width?: number) => Promise<string>;
  /** 框选完成后的回调，坐标始终相对原图归一化。 */
  onSelectRect?: (rect: RectDto) => void;
  selectedRect?: RectDto | null;
}

interface DragState {
  pointerId: number;
  startX: number;
  startY: number;
  currentX: number;
  currentY: number;
}

const MIN_SELECTION = 0.002;

/**
 * 显示后端生成的真实图片预览，并把指针拖动转换为归一化选区。
 *
 * 组件不直接调用 IPC：预览请求由父组件传入的 hooks 函数完成。图片使用
 * object-fit: contain 显示，因此坐标换算基于实际 <img> 内容盒，避免留白
 * 导致选区偏移。
 */
export function ImageCanvas({
  docId,
  width,
  height,
  revision,
  loadPreview,
  onSelectRect,
  selectedRect,
}: ImageCanvasProps) {
  const imageRef = useRef<HTMLImageElement>(null);
  const [preview, setPreview] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [drag, setDrag] = useState<DragState | null>(null);

  useEffect(() => {
    let cancelled = false;
    // 文档或版本变化的第一时间撤下旧图，避免请求失败时把 A 图/打码前画面
    // 当成当前工作副本显示。
    setPreview('');
    setError('');
    if (!docId || !loadPreview) {
      setLoading(false);
      return () => { cancelled = true; };
    }
    setLoading(true);
    void loadPreview(1600)
      .then((dataUrl) => {
        if (!cancelled) setPreview(dataUrl);
      })
      .catch((reason: unknown) => {
        if (!cancelled) {
          setPreview('');
          setError(formatIpcError(reason));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => { cancelled = true; };
  }, [docId, revision, loadPreview]);

  const toNormalized = useCallback((clientX: number, clientY: number) => {
    const element = imageRef.current;
    if (!element) return null;
    const bounds = element.getBoundingClientRect();
    if (bounds.width <= 0 || bounds.height <= 0) return null;
    const x = Math.min(1, Math.max(0, (clientX - bounds.left) / bounds.width));
    const y = Math.min(1, Math.max(0, (clientY - bounds.top) / bounds.height));
    return { x, y };
  }, []);

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!docId || !onSelectRect || event.button !== 0) return;
    const point = toNormalized(event.clientX, event.clientY);
    if (!point) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    setDrag({
      pointerId: event.pointerId,
      startX: point.x,
      startY: point.y,
      currentX: point.x,
      currentY: point.y,
    });
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    const point = toNormalized(event.clientX, event.clientY);
    if (!point) return;
    setDrag({ ...drag, currentX: point.x, currentY: point.y });
  };

  const finishDrag = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    const point = toNormalized(event.clientX, event.clientY);
    const currentX = point?.x ?? drag.currentX;
    const currentY = point?.y ?? drag.currentY;
    const x = Math.min(drag.startX, currentX);
    const y = Math.min(drag.startY, currentY);
    const right = Math.max(drag.startX, currentX);
    const bottom = Math.max(drag.startY, currentY);
    if (right - x >= MIN_SELECTION && bottom - y >= MIN_SELECTION) {
      onSelectRect?.({ x, y, width: right - x, height: bottom - y });
    }
    setDrag(null);
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  };

  const rect = drag
    ? {
        x: Math.min(drag.startX, drag.currentX),
        y: Math.min(drag.startY, drag.currentY),
        width: Math.abs(drag.currentX - drag.startX),
        height: Math.abs(drag.currentY - drag.startY),
      }
    : selectedRect;

  return (
    <div
      className={`image-canvas${onSelectRect && docId ? ' selectable' : ''}`}
      data-doc={docId ?? 'empty'}
      data-revision={revision}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={finishDrag}
      onPointerCancel={() => setDrag(null)}
    >
      {docId && preview ? (
        <div className="canvas-image-wrap">
          <img ref={imageRef} className="canvas-image" src={preview} alt="当前图片工作副本" draggable={false} />
          {rect && rect.width > 0 && rect.height > 0 && (
            <div
              className="selection-rect"
              style={{
                left: `${rect.x * 100}%`,
                top: `${rect.y * 100}%`,
                width: `${rect.width * 100}%`,
                height: `${rect.height * 100}%`,
              }}
            />
          )}
        </div>
      ) : (
        <div className="canvas-placeholder">
          <strong>{loading ? '正在解码图片…' : docId ? '暂无预览' : '尚未打开图片'}</strong>
          <span>{docId && width > 0 ? `${width} × ${height} · 文档 ${docId.slice(0, 8)}` : '从本地打开一张 PNG / JPEG / WebP 图片'}</span>
          {error && <span className="error-text">{error}</span>}
        </div>
      )}
      {docId && preview && <span className="canvas-hint">在图片上拖动可选择打码或裁剪区域</span>}
    </div>
  );
}
