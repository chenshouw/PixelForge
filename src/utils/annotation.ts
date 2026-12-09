import type { LayerKind } from '../types/domain';
import type { LayerDto, PointDto, RectDto } from '../types/ipc';

export const MIN_LAYER_SIZE = 0.005;

/**
 * 计算与后端一致的马赛克目标块边长。
 *
 * @param blockSize 样式中的 1000px 参考高度块大小。
 * @param referenceHeight 图层保存的参考高度；缺省时使用当前图像高度。
 * @param currentHeight 当前图像高度。
 * @returns 四舍五入并钳制到 2..100 的像素边长。
 */
export function mosaicBlockSize(
  blockSize: number,
  referenceHeight: number | null | undefined,
  currentHeight: number,
): number {
  const reference = referenceHeight ?? currentHeight;
  return Math.min(100, Math.max(2, Math.round(blockSize * reference / 1000)));
}

export type ResizeHandle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';

export interface AnnotationStyle {
  color: string;
  fill?: string | null;
  stroke_width: number;
  font_size: number;
  number: number;
  text: string;
  block_size: number;
}

/** 六类工具在创建时使用的默认样式；序号由调用方按现有图层递增。 */
export function defaultAnnotationStyle(kind: LayerKind, number = 1): Record<string, unknown> {
  const base: AnnotationStyle = {
    color: '#ff4d4f',
    stroke_width: 4,
    font_size: 32,
    number,
    text: '',
    block_size: 16,
  };
  if (kind === 'number') base.fill = '#ff4d4f';
  if (kind === 'text') {
    base.color = '#111827';
    base.font_size = 36;
    base.text = '文字说明';
  }
  if (kind === 'mosaic') base.block_size = 16;
  return { ...base };
}

/** 把任意起终点转换为位于 0..=1 的合法矩形；过小的跨度扩展到最小尺寸。 */
export function rectFromPoints(start: PointDto, end: PointDto, minSize = MIN_LAYER_SIZE): RectDto {
  const left = Math.min(start.x, end.x);
  const top = Math.min(start.y, end.y);
  const right = Math.max(start.x, end.x);
  const bottom = Math.max(start.y, end.y);
  const width = Math.max(right - left, Math.min(minSize, 1));
  const height = Math.max(bottom - top, Math.min(minSize, 1));
  const x = Math.min(left, 1 - width);
  const y = Math.min(top, 1 - height);
  return { x, y, width, height };
}

export function normalizeRect(rect: RectDto): RectDto {
  return rectFromPoints(
    { x: rect.x, y: rect.y },
    { x: rect.x + rect.width, y: rect.y + rect.height },
  );
}

/** 整体移动外框和顶点，实际位移受画布边界限制。 */
export function moveLayerGeometry(layer: LayerDto, dx: number, dy: number): LayerDto {
  const width = Math.min(layer.rect.width, 1);
  const height = Math.min(layer.rect.height, 1);
  const x = clamp(layer.rect.x + dx, 0, 1 - width);
  const y = clamp(layer.rect.y + dy, 0, 1 - height);
  const actualDx = x - layer.rect.x;
  const actualDy = y - layer.rect.y;
  return {
    ...layer,
    rect: { ...layer.rect, x, y },
    points: layer.points.map((point) => ({
      x: clamp(point.x + actualDx, 0, 1),
      y: clamp(point.y + actualDy, 0, 1),
    })),
  };
}

/**
 * 通过八向手柄缩放图层。
 *
 * 顶点使用与外框相同的仿射变换；对于零跨度方向，以最小尺寸作为旧外框
 * 分母，避免除零。返回结果始终限制在归一化画布内。
 */
export function resizeLayerGeometry(
  layer: LayerDto,
  handle: ResizeHandle,
  pointer: PointDto,
  minSize = MIN_LAYER_SIZE,
): LayerDto {
  const old = layer.rect;
  const left = old.x;
  const top = old.y;
  const right = old.x + old.width;
  const bottom = old.y + old.height;
  let nextLeft = left;
  let nextRight = right;
  let nextTop = top;
  let nextBottom = bottom;
  if (handle.includes('w')) nextLeft = clamp(pointer.x, 0, right - minSize);
  if (handle.includes('e')) nextRight = clamp(pointer.x, left + minSize, 1);
  if (handle.includes('n')) nextTop = clamp(pointer.y, 0, bottom - minSize);
  if (handle.includes('s')) nextBottom = clamp(pointer.y, top + minSize, 1);
  const rect = rectFromPoints(
    { x: nextLeft, y: nextTop },
    { x: nextRight, y: nextBottom },
    minSize,
  );
  const mapX = (x: number) => rect.x + ((x - left) / Math.max(old.width, minSize)) * rect.width;
  const mapY = (y: number) => rect.y + ((y - top) / Math.max(old.height, minSize)) * rect.height;
  const points = layer.points.map((point) => ({
    x: clamp(mapX(point.x), 0, 1),
    y: clamp(mapY(point.y), 0, 1),
  }));
  return { ...layer, rect, points };
}

/** 判断归一化点是否在图层外框内；调用方可额外加入屏幕像素容差。 */
export function hitTestLayer(layers: LayerDto[], point: PointDto, tolerance = 0): LayerDto | null {
  const visible = layers.filter((layer) => layer.visible);
  const ordered = [...visible].sort((a, b) => b.z_order - a.z_order);
  return ordered.find((layer) => (
    point.x >= layer.rect.x - tolerance
    && point.x <= layer.rect.x + layer.rect.width + tolerance
    && point.y >= layer.rect.y - tolerance
    && point.y <= layer.rect.y + layer.rect.height + tolerance
  )) ?? null;
}

/** 返回当前最大序号 + 1；没有序号图层时从 1 开始。 */
export function nextNumber(layers: LayerDto[]): number {
  const maximum = layers
    .filter((layer) => layer.kind === 'number')
    .map((layer) => Number(layer.style.number))
    .filter((value) => Number.isFinite(value))
    .reduce((max, value) => Math.max(max, value), 0);
  return Math.min(9999, maximum + 1);
}

/** 从画笔采样点生成外框；单点/水平/垂直轨迹保留最小命中尺寸。 */
export function boundsFromPoints(points: PointDto[], minSize = MIN_LAYER_SIZE): RectDto {
  if (points.length === 0) throw new Error('至少需要一个顶点');
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  return rectFromPoints(
    { x: Math.min(...xs), y: Math.min(...ys) },
    { x: Math.max(...xs), y: Math.max(...ys) },
    minSize,
  );
}

/**
 * 按后端文字渲染规则计算可见行。
 *
 * 后端 ab_glyph 使用真实字形 advance；前端在无 Canvas 测量上下文时采用
 * Unicode 字宽近似（ASCII 0.58em、其余 1em），并以 1.25 倍字号作为行高。
 * 返回行号与相对首行基线的偏移，供 SVG tspan 使用。
 */
export function layoutText(
  text: string,
  boxWidth: number,
  boxHeight: number,
  fontSize: number,
): { lines: string[]; lineHeight: number; baseline: number } {
  return layoutTextInPixels(text, {
    x: 0,
    y: 0,
    width: boxWidth,
    height: boxHeight,
  }, fontSize);
}

/**
 * 使用与 Rust PixelRect::from_normalized 相同的 floor/ceil 量化规则，
 * 把归一化文字框转换为实际像素后再换行和计算可见行数。
 */
export function layoutNormalizedText(
  text: string,
  rect: RectDto,
  imageWidth: number,
  imageHeight: number,
  fontSize: number,
) {
  // Rust 的 NormalizedRect 与 PixelRect 全部使用 f32；JS Number 是
  // double，必须在加法/乘法/除法处显式量化，否则恰好在整数边界时
  // 会出现 239.00000000000003 与 f32 的 239 这种差异。
  const w = Math.fround(imageWidth);
  const h = Math.fround(imageHeight);
  const rx = Math.fround(rect.x);
  const ry = Math.fround(rect.y);
  const rw = Math.fround(rect.width);
  const rh = Math.fround(rect.height);
  const x = Math.floor(Math.fround(rx * w));
  const y = Math.floor(Math.fround(ry * h));
  const right = Math.min(imageWidth, Math.ceil(Math.fround(Math.fround(rx + rw) * w)));
  const bottom = Math.min(imageHeight, Math.ceil(Math.fround(Math.fround(ry + rh) * h)));
  return {
    ...layoutTextInPixels(text, { x, y, width: right - x, height: bottom - y }, fontSize),
    pixelRect: { x, y, width: right - x, height: bottom - y },
  };
}

function layoutTextInPixels(
  text: string,
  box: { x: number; y: number; width: number; height: number },
  fontSize: number,
): { lines: string[]; lineHeight: number; baseline: number } {
  const safeFontSize = Math.fround(Math.max(6, fontSize));
  const lineHeight = Math.fround(safeFontSize * 1.25);
  const maxLines = Math.max(0, Math.floor(Math.fround(box.height / lineHeight)));
  const wrapped: string[] = [];
  for (const explicitLine of text.split('\n')) {
    if (explicitLine === '') {
      wrapped.push('');
      continue;
    }
    let current = '';
    let width = 0;
    for (const character of Array.from(explicitLine)) {
      const advance = character.codePointAt(0)! < 128 ? 0.58 : 1;
      if (current && width + advance > box.width / safeFontSize) {
        wrapped.push(current);
        current = '';
        width = 0;
      }
      current += character;
      width += advance;
    }
    wrapped.push(current);
  }
  return {
    lines: wrapped.slice(0, maxLines),
    lineHeight,
    // 与后端 scaled.ascent 近似；Segoe/黑体 ascent 约为字号的 0.9。
    baseline: safeFontSize * 0.9,
  };
}

/**
 * 创建指针拖拽中的本地草稿。id 为空表示尚未由服务端保存；箭头保留
 * 起终点原始方向，画笔保留完整采样轨迹，外框仅用于选择/命中。
 */
export function makeDraftLayer(
  kind: LayerKind,
  start: PointDto,
  current: PointDto,
  existing: LayerDto[],
  brushPoints: PointDto[] = [],
): LayerDto {
  const isBrush = kind === 'brush';
  const points = isBrush ? brushPoints : kind === 'arrow' ? [start, current] : [];
  const minimumHeight = kind === 'text' ? 0.06 : 0.02;
  const normalRect = rectFromPoints(start, current, 0.02);
  const rect = isBrush
    ? boundsFromPoints(points.length ? points : [start])
    : {
        ...normalRect,
        // 文字默认 36/1000 字号、1.25 行高，至少预留约 45/1000
        // 的图高；即使用户只拖出很扁的框也能看到一行。
        height: Math.min(1 - normalRect.y, Math.max(normalRect.height, minimumHeight)),
      };
  return {
    id: '',
    kind,
    rect,
    points,
    style: defaultAnnotationStyle(kind, nextNumber(existing)),
    style_reference_height: null,
    z_order: 0,
    visible: true,
  };
}

export function layerLabel(kind: LayerKind): string {
  return {
    rectangle: '矩形',
    arrow: '箭头',
    number: '序号',
    brush: '画笔',
    text: '文字',
    mosaic: '马赛克',
  }[kind];
}

function clamp(value: number, min: number, max: number): number {
  if (max < min) return min;
  return Math.min(max, Math.max(min, value));
}
