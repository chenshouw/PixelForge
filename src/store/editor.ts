import { create } from 'zustand';
import type { RectDto } from '../types/ipc';

interface EditorState {
  docId: string | null;
  docSize: { width: number; height: number };
  activeTool: string;
  selection: RectDto | null;
  opRevision: number;
  setDoc: (docId: string | null) => void;
  setDocMeta: (width: number, height: number) => void;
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
  setDoc: (docId) => set({ docId, selection: null }),
  setDocMeta: (width, height) => set({ docSize: { width, height } }),
  setTool: (activeTool) => set({ activeTool }),
  setSelection: (selection) => set({ selection }),
  bumpRevision: () => set((state) => ({ opRevision: state.opRevision + 1 })),
  reset: () => set({ docId: null, selection: null, activeTool: 'select' }),
}));
