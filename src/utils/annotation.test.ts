import { describe, expect, it } from 'vitest';
import type { LayerDto } from '../types/ipc';
import {
  boundsFromPoints,
  hitTestLayer,
  layoutText,
  layoutNormalizedText,
  makeDraftLayer,
  mosaicBlockSize,
  moveLayerGeometry,
  nextNumber,
  rectFromPoints,
  resizeLayerGeometry,
} from './annotation';

function arrow(): LayerDto {
  return {
    id: 'arrow',
    kind: 'arrow',
    rect: { x: 0.2, y: 0.2, width: 0.4, height: 0.4 },
    points: [{ x: 0.2, y: 0.6 }, { x: 0.6, y: 0.2 }],
    style: {},
    z_order: 1,
    visible: true,
  };
}

describe('annotation geometry', () => {
  it('normalizes reverse drags and enforces canvas bounds', () => {
    const normalized = rectFromPoints({ x: 0.8, y: 0.7 }, { x: 0.2, y: 0.1 });
    expect(normalized.x).toBeCloseTo(0.2);
    expect(normalized.y).toBeCloseTo(0.1);
    expect(normalized.width).toBeCloseTo(0.6);
    expect(normalized.height).toBeCloseTo(0.6);
    const tiny = rectFromPoints({ x: 0, y: 0 }, { x: 0, y: 0 });
    expect(tiny.width).toBeGreaterThanOrEqual(0.005);
    expect(tiny.x + tiny.width).toBeLessThanOrEqual(1);
  });

  it('matches backend mosaic block rounding and 100px clamp', () => {
    expect(mosaicBlockSize(16, 1000, 2000)).toBe(16);
    expect(mosaicBlockSize(16, null, 2000)).toBe(32);
    expect(mosaicBlockSize(100, 10000, 20000)).toBe(100);
  });

  it('moves and clamps both bounds and arrow points', () => {
    const moved = moveLayerGeometry(arrow(), 2, 2);
    expect(moved.rect.x + moved.rect.width).toBeCloseTo(1);
    expect(moved.rect.y + moved.rect.height).toBeCloseTo(1);
    expect(moved.points.every((point) => point.x <= 1 && point.y <= 1)).toBe(true);
  });

  it('resizes points with the same normalized transform', () => {
    const resized = resizeLayerGeometry(
      arrow(),
      'se',
      { x: 0.4, y: 0.4 },
    );
    expect(resized.rect.x).toBe(0.2);
    expect(resized.rect.y).toBe(0.2);
    expect(resized.rect.width).toBeCloseTo(0.2);
    expect(resized.rect.height).toBeCloseTo(0.2);
    expect(resized.points[1].x).toBeCloseTo(0.4);
    expect(resized.points[1].y).toBeCloseTo(0.2);
  });

  it('hit tests topmost visible layer and allocates sequence numbers', () => {
    const bottom = { ...arrow(), id: 'bottom' };
    const top = { ...arrow(), id: 'top', z_order: 2 };
    expect(hitTestLayer([bottom, top], { x: 0.3, y: 0.3 })?.id).toBe('top');
    top.visible = false;
    expect(hitTestLayer([bottom, top], { x: 0.3, y: 0.3 })?.id).toBe('bottom');
    expect(nextNumber([{ ...top, kind: 'number', style: { number: 4 } }])).toBe(5);
  });

  it('keeps arrow direction in creation drafts for both drag directions', () => {
    const start = { x: 0.2, y: 0.2 };
    const end = { x: 0.7, y: 0.6 };
    const downRight = makeDraftLayer('arrow', start, end, []);
    const upLeft = makeDraftLayer('arrow', end, start, []);
    expect(downRight.points).toEqual([start, end]);
    expect(upLeft.points).toEqual([end, start]);
    const brush = makeDraftLayer('brush', start, end, [], [start, { x: 0.4, y: 0.5 }, end]);
    expect(brush.points).toHaveLength(3);
  });

  it('wraps and clips text by width and line count', () => {
    const layout = layoutText('abcdef\n第二行', 60, 75, 20);
    expect(layout.lines).toEqual(['abcde', 'f', '第二行']);
    expect(layout.lineHeight).toBe(25);
    expect(layout.lines.join('')).toContain('abcdef');
    const clipped = layoutText('line1\nline2\nline3\nline4', 200, 25, 20);
    expect(clipped.lines).toHaveLength(1);
    expect(layoutText('A', 100, 24, 20).lines).toHaveLength(0);
    expect(layoutText('A', 100, 25, 20).lines).toHaveLength(1);
    const textDraft = makeDraftLayer('text', { x: 0.2, y: 0.2 }, { x: 0.3, y: 0.21 }, []);
    expect(textDraft.rect.height).toBeGreaterThanOrEqual(0.06);
    const nearLine = { x: 0, y: 0, width: 0.5, height: 0.0391 };
    expect(layoutNormalizedText('A', nearLine, 1000, 1000, 32).lines).toHaveLength(1);
    expect(layoutNormalizedText('A', { ...nearLine, height: 0.039 }, 1000, 1000, 32).lines).toHaveLength(0);
    const shifted = { x: 0, y: 0.333, width: 0.5, height: 0.0385 };
    const quantized = layoutNormalizedText('A\nB', shifted, 1000, 1000, 32);
    expect(quantized.pixelRect.y).toBe(333);
    expect(quantized.lines.length).toBe(Math.floor(quantized.pixelRect.height / 40));
    const f32Boundary = { x: 0, y: 0.2, width: 0.5, height: 0.039 };
    const boundary = layoutNormalizedText('A', f32Boundary, 1000, 1000, 32);
    expect(boundary.pixelRect).toMatchObject({ y: 200, height: 39 });
    expect(boundary.lines).toHaveLength(0);
    for (const [y, height] of [[0, 0.039], [0.2, 0.039], [0.333, 0.0391], [0.7, 0.04]] as const) {
      const sample = layoutNormalizedText('A', { x: 0, y, width: 0.5, height }, 1000, 1000, 32);
      const f32Height = Math.fround(sample.pixelRect.height);
      expect(sample.lines.length).toBe(Math.floor(Math.fround(f32Height / Math.fround(40))));
    }
  });

  it('builds minimum bounds for horizontal brush strokes', () => {
    const bounds = boundsFromPoints([{ x: 0.1, y: 0.5 }, { x: 0.8, y: 0.5 }]);
    expect(bounds.width).toBeCloseTo(0.7);
    expect(bounds.height).toBeGreaterThanOrEqual(0.005);
  });
});
