import { useEffect, useRef } from 'react';
import type { LayerDto, PointDto } from '../../types/ipc';
import { layoutNormalizedText, mosaicBlockSize, type ResizeHandle } from '../../utils/annotation';

interface LayerOverlayProps {
  layers: LayerDto[];
  imageSrc?: string;
  imageWidth: number;
  imageHeight: number;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  /** 非选择工具下，把 pointerdown 直接交给画布的区域/创建流程。 */
  onBeginTool?: (event: React.PointerEvent) => void;
  onBeginMove?: (event: React.PointerEvent, layer: LayerDto) => void;
  onBeginResize?: (event: React.PointerEvent, layer: LayerDto, handle: ResizeHandle) => void;
  /** 拖拽中的临时图层，优先于 layers 中同 ID 的服务端版本。 */
  previewLayers?: LayerDto[];
  interactive?: boolean;
}

const HANDLES: ResizeHandle[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];

function numberValue(layer: LayerDto): number {
  const value = Number(layer.style.number);
  return Number.isFinite(value) ? value : 1;
}

function textValue(layer: LayerDto): string {
  return typeof layer.style.text === 'string' ? layer.style.text : '';
}

function color(layer: LayerDto, fallback = '#ff4d4f'): string {
  return typeof layer.style.color === 'string' ? layer.style.color : fallback;
}

function numericStyle(layer: LayerDto, key: string, fallback: number): number {
  const value = Number(layer.style[key]);
  return Number.isFinite(value) && value > 0 ? value : fallback;
}

/**
 * 归一化图层的 SVG 视图。
 *
 * viewBox 使用当前工作图像的真实像素尺寸，而图片内容盒与该尺寸保持相同
 * 纵横比，因此不会拉伸文字或图形。所有样式再按图像高度从“1000 参考高度”
 * 换算，和后端导出渲染保持同一比例。
 */
export function LayerOverlay({
  layers,
  imageSrc,
  imageWidth,
  imageHeight,
  selectedId,
  onSelect,
  onBeginTool,
  onBeginMove,
  onBeginResize,
  previewLayers = [],
  interactive = true,
}: LayerOverlayProps) {
  const width = Math.max(1, imageWidth);
  const height = Math.max(1, imageHeight);
  const previewById = new Map(
    previewLayers.filter((layer) => layer.id).map((layer) => [layer.id, layer]),
  );
  // id='' 的创建草稿不能按 ID 合并；移动/缩放预览则替换同 ID 的旧图层。
  const displayed = [
    ...layers
      .map((layer) => previewById.get(layer.id) ?? layer)
      .filter((layer) => layer.visible),
    ...previewLayers.filter((layer) => !layer.id && layer.visible),
  ].sort((a, b) => {
    // 与后端一致：马赛克先作为底图像素层，普通矢量始终在其上。
    const rank = (layer: LayerDto) => layer.kind === 'mosaic' ? 0 : 1;
    return rank(a) - rank(b) || a.z_order - b.z_order;
  });
  const selected = displayed.find((layer) => layer.id && layer.id === selectedId);
  const selectionHandle = Math.max(8, height * 0.018);

  return (
    <svg className="layer-overlay" viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none" aria-label="标注图层"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) onSelect(null);
      }}>
      {displayed.map((layer) => {
        const common = {
          'data-layer-id': layer.id,
          onPointerDown: (event: React.PointerEvent) => {
            event.stopPropagation();
            if (!interactive) {
              onBeginTool?.(event);
              return;
            }
            onSelect(layer.id);
            onBeginMove?.(event, layer);
          },
        };
        const layerScale = (layer.style_reference_height || height) / 1000;
        const stroke = numericStyle(layer, 'stroke_width', 4) * layerScale;
        const x = layer.rect.x * width;
        const y = layer.rect.y * height;
        const boxWidth = layer.rect.width * width;
        const boxHeight = layer.rect.height * height;
        switch (layer.kind) {
          case 'rectangle':
            return (
              <rect key={layer.id} {...common}
                x={x} y={y} width={boxWidth} height={boxHeight}
                fill={typeof layer.style.fill === 'string' ? layer.style.fill : 'none'}
                stroke={color(layer)} strokeWidth={stroke}
                className="layer-shape" />
            );
          case 'arrow': {
            const first = layer.points[0] ?? { x: layer.rect.x, y: layer.rect.y + layer.rect.height };
            const last = layer.points[layer.points.length - 1] ?? { x: layer.rect.x + layer.rect.width, y: layer.rect.y };
            const x1 = first.x * width;
            const y1 = first.y * height;
            const x2 = last.x * width;
            const y2 = last.y * height;
            const angle = Math.atan2(y2 - y1, x2 - x1);
            const head = Math.max(stroke * 4, 1);
            const left = `${x2 + Math.cos(angle + 2.55) * head},${y2 + Math.sin(angle + 2.55) * head}`;
            const right = `${x2 + Math.cos(angle - 2.55) * head},${y2 + Math.sin(angle - 2.55) * head}`;
            return (
              <g key={layer.id} {...common} className="layer-shape">
                <line x1={x1} y1={y1} x2={x2} y2={y2} stroke={color(layer)}
                  strokeWidth={stroke} strokeLinecap="round" />
                <polygon points={`${x2},${y2} ${left} ${right}`} fill={color(layer)} />
              </g>
            );
          }
          case 'number': {
            const cx = x + boxWidth / 2;
            const cy = y + boxHeight / 2;
            const radius = Math.min(boxWidth, boxHeight) / 2;
            return (
              <g key={layer.id} {...common} className="layer-shape">
                <circle cx={cx} cy={cy} r={radius} fill={color(layer)} />
                <text x={cx} y={cy} textAnchor="middle" dominantBaseline="central"
                  fill="#fff" fontSize={radius * 1.1} fontFamily="Segoe UI, sans-serif">
                  {numberValue(layer)}
                </text>
              </g>
            );
          }
          case 'brush': {
            const path = layer.points.map((point, index) => (
              `${index === 0 ? 'M' : 'L'} ${point.x * width} ${point.y * height}`
            )).join(' ');
            return (
              <path key={layer.id} {...common} d={path || `M ${x} ${y + boxHeight / 2}`}
                fill="none" stroke={color(layer)} strokeWidth={stroke}
                strokeLinecap="round" strokeLinejoin="round" className="layer-shape" />
            );
          }
          case 'text': {
            const fontSize = numericStyle(layer, 'font_size', 32) * layerScale;
            const layout = layoutNormalizedText(
              textValue(layer), layer.rect, width, height, fontSize,
            );
            const clipId = `text-clip-${layer.id || 'draft'}`;
            return (
              <g key={layer.id} {...common}>
                <defs>
                  <clipPath id={clipId}>
                    <rect x={x} y={y} width={boxWidth} height={boxHeight} />
                  </clipPath>
                </defs>
                <text x={x} y={y + layout.baseline} fill={color(layer)} fontSize={fontSize}
                  fontFamily="Microsoft YaHei, Segoe UI, sans-serif" className="layer-text"
                  clipPath={`url(#${clipId})`}>
                  {layout.lines.map((line, index) => (
                    <tspan key={index} x={x} dy={index === 0 ? 0 : layout.lineHeight}>
                      {line}
                    </tspan>
                  ))}
                </text>
                {/* 透明区域保证文字换行后的空白处也能拖动整个图层。 */}
                <rect x={x} y={y} width={boxWidth} height={boxHeight} fill="transparent" />
              </g>
            );
          }
          case 'mosaic':
            return (
              <MosaicPreview key={layer.id} layer={layer} imageSrc={imageSrc}
                x={x} y={y} width={boxWidth} height={boxHeight}
                imageHeight={height} common={common} />
            );
          default:
            return null;
        }
      })}
      {selected && interactive && (
        <g className="layer-selection">
          <rect x={selected.rect.x * width} y={selected.rect.y * height}
            width={selected.rect.width * width} height={selected.rect.height * height}
            fill="none" stroke="#2563eb" strokeWidth={Math.max(1, height / 1000 * 2)} />
          {HANDLES.map((handle) => {
            const point = handlePosition(selected.rect, handle);
            const size = selectionHandle;
            return (
              <rect key={handle}
                x={point.x * width - size / 2} y={point.y * height - size / 2}
                width={size} height={size} fill="#fff" stroke="#2563eb"
                strokeWidth={Math.max(1, height / 1000 * 1.5)}
                className={`resize-handle handle-${handle}`}
                onPointerDown={(event) => {
                  event.stopPropagation();
                  onBeginResize?.(event, selected, handle);
                }} />
            );
          })}
        </g>
      )}
    </svg>
  );
}

interface MosaicPreviewProps {
  layer: LayerDto;
  imageSrc?: string;
  x: number;
  y: number;
  width: number;
  height: number;
  imageHeight: number;
  common: {
    'data-layer-id': string;
    onPointerDown: (event: React.PointerEvent) => void;
  };
}

/** 用 Canvas 对当前预览图的目标区域做一次最近邻像素化，再作为 SVG 图像叠加。 */
function MosaicPreview({ layer, imageSrc, x, y, width, height, imageHeight, common }: MosaicPreviewProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const block = mosaicBlockSize(
    numericStyle(layer, 'block_size', 16),
    layer.style_reference_height,
    imageHeight,
  );
  const columns = Math.max(1, Math.min(200, Math.round(width / block)));
  const rows = Math.max(1, Math.min(200, Math.round(height / block)));

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !imageSrc || width <= 0 || height <= 0) return;
    let cancelled = false;
    const image = new Image();
    image.onload = () => {
      if (cancelled) return;
      canvas.width = columns;
      canvas.height = rows;
      const context = canvas.getContext('2d');
      if (!context) return;
      context.imageSmoothingEnabled = true;
      context.drawImage(
        image,
        layer.rect.x * image.naturalWidth,
        layer.rect.y * image.naturalHeight,
        layer.rect.width * image.naturalWidth,
        layer.rect.height * image.naturalHeight,
        0,
        0,
        columns,
        rows,
      );
    };
    image.src = imageSrc;
    return () => { cancelled = true; };
  }, [imageSrc, layer.rect.x, layer.rect.y, layer.rect.width, layer.rect.height, columns, rows, width, height]);

  return (
    <g {...common} className="layer-mosaic">
      <foreignObject x={x} y={y} width={width} height={height}>
        <canvas ref={canvasRef} className="mosaic-preview-canvas"
          style={{ width: '100%', height: '100%', imageRendering: 'pixelated' }} />
      </foreignObject>
      <rect x={x} y={y} width={width} height={height} fill="transparent" />
    </g>
  );
}

function handlePosition(rect: LayerDto['rect'], handle: ResizeHandle): PointDto {
  const x = handle.includes('w') ? rect.x : handle.includes('e') ? rect.x + rect.width : rect.x + rect.width / 2;
  const y = handle.includes('n') ? rect.y : handle.includes('s') ? rect.y + rect.height : rect.y + rect.height / 2;
  return { x, y };
}
