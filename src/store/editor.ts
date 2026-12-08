import { create } from 'zustand';
import type { ProtectionSource, ProtectionTagDto, RectDto } from '../types/ipc';

interface EditorState {
  docId: string | null;
  docSize: { width: number; height: number };
  activeTool: string;
  selection: RectDto | null;
  opRevision: number;
  protectionTags: ProtectionTagDto[];
  protectionSource: ProtectionSource;
  protectionWarnings: string[];
  setDoc: (docId: string | null) => void;
  setDocMeta: (width: number, height: number) => void;
  setProtection: (state: {
    tags: ProtectionTagDto[];
    source?: ProtectionSource;
    warnings?: string[];
  }) => void;
  setTool: (tool: string) => void;
  setSelection: (rect: RectDto | null) => void;
  bumpRevision: () => void;
  reset: () => void;
}

export const useEditorStore = create<EditorState>((set) => ({
  docId: null,
  docSize: { width: 0, height: 0 },
  activeTool: 'select',
  selection: null,
  opRevision: 0,
  protectionTags: [],
  protectionSource: 'none',
  protectionWarnings: [],
  setDoc: (docId) => set({ docId, selection: null }),
  setDocMeta: (width, height) => set({ docSize: { width, height } }),
  setProtection: ({ tags, source, warnings }) => set((state) => ({
    protectionTags: tags,
    protectionSource: source ?? state.protectionSource,
    protectionWarnings: warnings ?? state.protectionWarnings,
  })),
  setTool: (activeTool) => set({ activeTool }),
  setSelection: (selection) => set({ selection }),
  bumpRevision: () => set((state) => ({ opRevision: state.opRevision + 1 })),
  reset: () => set({
    docId: null,
    selection: null,
    activeTool: 'select',
    protectionTags: [],
    protectionSource: 'none',
    protectionWarnings: [],
  }),
}));
