import { beforeEach, describe, expect, it } from 'vitest';
import { useEditorStore } from './editor';
import type { LayerDto } from '../types/ipc';

function layer(id: string): LayerDto {
  return {
    id,
    kind: 'rectangle',
    rect: { x: 0.1, y: 0.1, width: 0.2, height: 0.2 },
    points: [],
    style_reference_height: 600,
    style: { color: '#ff0000' },
    z_order: 1,
    visible: true,
  };
}

describe('editor annotation state', () => {
  beforeEach(() => useEditorStore.getState().reset());

  it('upserts and removes layers while keeping selection valid', () => {
    const store = useEditorStore.getState();
    const first = layer('first');
    store.upsertLayer(first);
    expect(useEditorStore.getState().layers).toHaveLength(1);
    expect(useEditorStore.getState().selectedLayerId).toBe('first');

    store.upsertLayer({ ...first, visible: false });
    expect(useEditorStore.getState().layers[0].visible).toBe(false);
    store.removeLayer('first');
    expect(useEditorStore.getState().layers).toHaveLength(0);
    expect(useEditorStore.getState().selectedLayerId).toBeNull();
  });

  it('loads document layers and clears stale state when switching documents', () => {
    const store = useEditorStore.getState();
    store.setDoc('old');
    store.setLayers([layer('old-layer')]);
    store.setSelection({ x: 0, y: 0, width: 0.1, height: 0.1 });
    store.setDoc('new');
    expect(useEditorStore.getState().layers).toEqual([]);
    expect(useEditorStore.getState().selectedLayerId).toBeNull();
    expect(useEditorStore.getState().selection).toBeNull();
    expect(useEditorStore.getState().docSize.width).toBe(0);
  });
});
