import { useCallback, useEffect, useRef, useState } from 'react';
import type { LayerDto, PointDto, RectDto } from '../../types/ipc';
import { formatIpcError } from '../../utils/error';
import {
  hitTestLayer,
  makeDraftLayer,
  moveLayerGeometry,
  rectFromPoints,
  resizeLayerGeometry,
  type ResizeHandle,
} from '../../utils/annotation';
import { LayerOverlay } from './LayerOverlay';

interface ImageCanvasProps {
  docId: string | null;
  width: number;
  height: number;
  revision: number;
  layers?: LayerDto[];
  selectedLayerId?: string | null;
  activeTool?: string;
  loadPreview?: (width?: number) => Promise<string>;
  onSelectRect?: (rect: RectDto | null) => void;
  selectedRect?: RectDto | null;
  onSelectLayer?: (id: string | null) => void;
  onCreateLayer?: (layer: LayerDto) => Promise<LayerDto>;
  onChangeLayer?: (layer: LayerDto) => Promise<LayerDto>;
  onInteractionError?: (message: string) => void;
}

type DragMode = 'region' | 'create' | 'move' | 'resize' | 'brush';

interface DragState {
  pointerId: number;
  mode: DragMode;
  start: PointDto;
  current: PointDto;
  originalLayer?: LayerDto;
  handle?: ResizeHandle;
  brushPoints?: PointDto[];
  moved?: boolean;
}

const MIN_SELECTION = 0.002;
const MAX_BRUSH_SAMPLES = 20_000;

/**
 * 真实预览与矢量标注画布。
 *
 * 所有指针坐标先按 <img> 的实际内容盒换算成归一化坐标。拖拽过程只更新
 * 组件内临时图层，pointerup 后才调用一次父组件保存函数；保存失败时清除
 * 临时状态并由父组件重新同步/提示。
 */
export function ImageCanvas({
  docId,
  width,
  height,
  revision,
  layers = [],
  selectedLayerId = null,
  activeTool = 'select',
  loadPreview,
  onSelectRect,
  selectedRect,
  onSelectLayer,
  onCreateLayer,
  onChangeLayer,
  onInteractionError,
}: ImageCanvasProps) {
  const imageRef = useRef<HTMLImageElement>(null);
  const [preview, setPreview] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [drag, setDrag] = useState<DragState | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setPreview('');
    setError('');
    if (!docId || !loadPreview) {
      setLoading(false);
      return () => { cancelled = true; };
    }
    setLoading(true);
    void loadPreview(1600)
      .then((dataUrl) => { if (!cancelled) setPreview(dataUrl); })
      .catch((reason: unknown) => {
        if (!cancelled) {
          setPreview('');
          setError(formatIpcError(reason));
        }
      })
      .finally(() => { if (!cancelled) setLoading(false); });
    return () => { cancelled = true; };
  }, [docId, revision, loadPreview]);

  const toNormalized = useCallback((clientX: number, clientY: number): PointDto | null => {
    const element = imageRef.current;
    if (!element) return null;
    const bounds = element.getBoundingClientRect();
    if (bounds.width <= 0 || bounds.height <= 0) return null;
    return {
      x: Math.min(1, Math.max(0, (clientX - bounds.left) / bounds.width)),
      y: Math.min(1, Math.max(0, (clientY - bounds.top) / bounds.height)),
    };
  }, []);

  const toolCreatesAnnotation = ['rectangle', 'arrow', 'number', 'brush', 'text', 'mosaic'].includes(activeTool);
  const interactive = Boolean(docId && preview);

  const beginPointer = (
    event: React.PointerEvent<Element>,
    forced?: { layer: LayerDto; mode: 'move' | 'resize'; handle?: ResizeHandle },
  ) => {
    if (!interactive || event.button !== 0 || saving) return;
    const point = toNormalized(event.clientX, event.clientY);
    if (!point) return;
    let mode: DragMode;
    if (forced) {
      mode = forced.mode;
    } else if (activeTool === 'crop' || activeTool === 'mask') {
      mode = 'region';
    } else if (toolCreatesAnnotation) {
      mode = activeTool === 'brush' ? 'brush' : 'create';
    } else {
      const hit = hitTestLayer(layers, point, 0.003);
      if (!hit) {
        onSelectLayer?.(null);
        onSelectRect?.(null);
        return;
      }
      onSelectLayer?.(hit.id);
      onSelectRect?.(null);
      mode = 'move';
      forced = { layer: hit, mode: 'move' };
    }
    event.preventDefault();
    const canvas = event.currentTarget.closest('.image-canvas') as HTMLDivElement | null;
    const captureTarget = canvas ?? event.currentTarget;
    captureTarget.setPointerCapture(event.pointerId);
    setDrag({
      pointerId: event.pointerId,
      mode,
      start: point,
      current: point,
      originalLayer: forced?.layer,
      handle: forced?.handle,
      brushPoints: mode === 'brush' ? [point] : undefined,
    });
  };

  const handleLayerMove = (event: React.PointerEvent, layer: LayerDto) => {
    beginPointer(event, { layer, mode: 'move' });
  };

  const handleLayerResize = (event: React.PointerEvent, layer: LayerDto, handle: ResizeHandle) => {
    beginPointer(event, { layer, mode: 'resize', handle });
  };

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    // 点击 SVG 图形时由其 onPointerDown 调用专用入口；空白处从这里开始。
    if ((event.target as Element).closest('[data-layer-id], .resize-handle')) return;
    beginPointer(event);
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    const point = toNormalized(event.clientX, event.clientY);
    if (!point) return;
    const moved = drag.moved || Math.abs(point.x - drag.start.x) + Math.abs(point.y - drag.start.y) > 0.001;
    setDrag((current) => current ? {
      ...current,
      current: point,
      moved,
      brushPoints: current.mode === 'brush' && current.brushPoints && moved
        ? [...current.brushPoints, point].slice(0, MAX_BRUSH_SAMPLES)
        : current.brushPoints,
    } : null);
  };

  const finishPointer = async (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    const point = toNormalized(event.clientX, event.clientY) ?? drag.current;
    const currentDrag = { ...drag, current: point };
    setDrag(null);
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    try {
      if (currentDrag.mode === 'region') {
        const draggedWidth = Math.abs(point.x - currentDrag.start.x);
        const draggedHeight = Math.abs(point.y - currentDrag.start.y);
        if (draggedWidth >= MIN_SELECTION && draggedHeight >= MIN_SELECTION) {
          onSelectRect?.(rectFromPoints(currentDrag.start, point, MIN_SELECTION));
        } else {
          onSelectRect?.(null);
        }
        return;
      }
      if (currentDrag.mode === 'create' && onCreateLayer) {
        await onCreateLayer(makeDraftLayer(activeTool as LayerDto['kind'], currentDrag.start, point, layers));
        return;
      }
      if (currentDrag.mode === 'brush' && onCreateLayer) {
        const points = currentDrag.brushPoints ?? [point];
        const sampled = points.length === 1
          ? [points[0], { x: Math.min(1, points[0].x + 0.01), y: points[0].y }]
          : points;
        const draft = makeDraftLayer('brush', currentDrag.start, point, layers, sampled);
        await onCreateLayer(draft);
        return;
      }
      if ((currentDrag.mode === 'move' || currentDrag.mode === 'resize') && currentDrag.originalLayer && onChangeLayer) {
        if (!currentDrag.moved && currentDrag.mode === 'move') return;
        const changed = currentDrag.mode === 'move'
          ? moveLayerGeometry(
            currentDrag.originalLayer,
            point.x - currentDrag.start.x,
            point.y - currentDrag.start.y,
          )
          : resizeLayerGeometry(currentDrag.originalLayer, currentDrag.handle ?? 'se', point);
        setSaving(true);
        await onChangeLayer(changed);
      }
    } catch (reason) {
      onInteractionError?.(formatIpcError(reason));
    } finally {
      setSaving(false);
    }
  };

  let dragLayer: LayerDto | undefined;
  if (drag?.originalLayer && (drag.mode === 'move' || drag.mode === 'resize')) {
    dragLayer = drag.mode === 'move'
      ? moveLayerGeometry(drag.originalLayer, drag.current.x - drag.start.x, drag.current.y - drag.start.y)
      : resizeLayerGeometry(drag.originalLayer, drag.handle ?? 'se', drag.current);
  }
  const draftCreate = drag && (drag.mode === 'create' || drag.mode === 'brush')
    ? makeDraftLayer(
      activeTool as LayerDto['kind'],
      drag.start,
      drag.current,
      layers,
      drag.mode === 'brush' ? drag.brushPoints ?? [drag.start] : [],
    )
    : null;
  const previewLayers = [dragLayer, draftCreate].filter((layer): layer is LayerDto => Boolean(layer));
  const regionRect = drag?.mode === 'region'
    ? rectFromPoints(drag.start, drag.current, MIN_SELECTION)
    : selectedRect;

  return (
    <div
      className={`image-canvas${activeTool === 'select' ? '' : ' selectable'}${saving ? ' saving' : ''}`}
      data-doc={docId ?? 'empty'}
      data-revision={revision}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={(event) => void finishPointer(event)}
      onPointerCancel={() => setDrag(null)}
    >
      {docId && preview ? (
        <div className="canvas-image-wrap">
          <img ref={imageRef} className="canvas-image" src={preview} alt="当前图片工作副本" draggable={false} />
          <LayerOverlay
            layers={layers}
            imageSrc={preview}
            imageWidth={width}
            imageHeight={height}
            selectedId={selectedLayerId}
            onSelect={onSelectLayer ?? (() => undefined)}
            onBeginTool={(event) => beginPointer(event)}
            onBeginMove={handleLayerMove}
            onBeginResize={handleLayerResize}
            previewLayers={previewLayers}
            interactive={activeTool === 'select'}
          />
          {regionRect && regionRect.width > 0 && regionRect.height > 0 && (
            <div className="selection-rect" style={{
              left: `${regionRect.x * 100}%`, top: `${regionRect.y * 100}%`,
              width: `${regionRect.width * 100}%`, height: `${regionRect.height * 100}%`,
            }} />
          )}
        </div>
      ) : (
        <div className="canvas-placeholder">
          <strong>{loading ? '正在解码图片…' : docId ? '暂无预览' : '尚未打开图片'}</strong>
          <span>{docId && width > 0 ? `${width} × ${height} · 文档 ${docId.slice(0, 8)}` : '从本地打开一张图片开始编辑'}</span>
          {error && <span className="error-text">{error}</span>}
        </div>
      )}
      {docId && preview && (
        <span className="canvas-hint">
          {activeTool === 'select' ? '点击选择标注，拖动移动；拖动手柄缩放' : '在图片上拖动以创建选区或标注'}
        </span>
      )}
    </div>
  );
}
