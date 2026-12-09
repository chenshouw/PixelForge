import { create } from 'zustand';
import type { LayerDto, ProtectionSource, ProtectionTagDto, RectDto } from '../types/ipc';

export type EditorTool =
  | 'select'
  | 'rectangle'
  | 'arrow'
  | 'number'
  | 'brush'
  | 'text'
  | 'mosaic'
  | 'crop'
  | 'mask';

interface EditorState {
  docId: string | null;
  docSize: { width: number; height: number };
  activeTool: EditorTool;
  selection: RectDto | null;
  layers: LayerDto[];
  selectedLayerId: string | null;
  opRevision: number;
  protectionTags: ProtectionTagDto[];
  protectionSource: ProtectionSource;
  protectionWarnings: string[];
  setDoc: (docId: string | null) => void;
  setDocMeta: (width: number, height: number) => void;
  setLayers: (layers: LayerDto[], selectedId?: string | null) => void;
  upsertLayer: (layer: LayerDto) => void;
  removeLayer: (layerId: string) => void;
  selectLayer: (layerId: string | null) => void;
  setProtection: (state: {
    tags: ProtectionTagDto[];
    source?: ProtectionSource;
    warnings?: string[];
  }) => void;
  setTool: (tool: EditorTool) => void;
  setSelection: (rect: RectDto | null) => void;
  bumpRevision: () => void;
  reset: () => void;
}

const initialAnnotationState = {
  activeTool: 'select' as EditorTool,
  selection: null,
  layers: [],
  selectedLayerId: null,
};

export const useEditorStore = create<EditorState>((set) => ({
  docId: null,
  docSize: { width: 0, height: 0 },
  ...initialAnnotationState,
  opRevision: 0,
  protectionTags: [],
  protectionSource: 'none',
  protectionWarnings: [],
  setDoc: (docId) => set({
    docId,
    ...initialAnnotationState,
    docSize: { width: 0, height: 0 },
  }),
  setDocMeta: (width, height) => set({ docSize: { width, height } }),
  setLayers: (layers, selectedId) => set((state) => ({
    layers,
    selectedLayerId: selectedId === undefined
      ? state.selectedLayerId && layers.some((layer) => layer.id === state.selectedLayerId)
        ? state.selectedLayerId
        : null
      : selectedId,
  })),
  upsertLayer: (layer) => set((state) => {
    const index = state.layers.findIndex((item) => item.id === layer.id);
    const layers = index >= 0
      ? state.layers.map((item) => item.id === layer.id ? layer : item)
      : [...state.layers, layer];
    return { layers, selectedLayerId: layer.id };
  }),
  removeLayer: (layerId) => set((state) => ({
    layers: state.layers.filter((layer) => layer.id !== layerId),
    selectedLayerId: state.selectedLayerId === layerId ? null : state.selectedLayerId,
  })),
  selectLayer: (selectedLayerId) => set({ selectedLayerId }),
  setProtection: ({ tags, source, warnings }) => set((state) => ({
    protectionTags: tags,
    protectionSource: source ?? state.protectionSource,
    protectionWarnings: warnings ?? state.protectionWarnings,
  })),
  setTool: (activeTool) => set({ activeTool, selection: null }),
  setSelection: (selection) => set({ selection }),
  bumpRevision: () => set((state) => ({ opRevision: state.opRevision + 1 })),
  reset: () => set({
    docId: null,
    docSize: { width: 0, height: 0 },
    ...initialAnnotationState,
    protectionTags: [],
    protectionSource: 'none',
    protectionWarnings: [],
  }),
}));
