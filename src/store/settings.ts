import { create } from 'zustand';

interface SettingsState {
  metricsOptIn: boolean;
  workerCount: number | null;
  activeModels: string[];
  setMetricsOptIn: (value: boolean) => void;
  setWorkerCount: (value: number | null) => void;
  setActiveModels: (models: string[]) => void;
}

export const useSettingsStore = create<SettingsState>((set) => ({
  metricsOptIn: false,
  workerCount: null,
  activeModels: [],
  setMetricsOptIn: (metricsOptIn) => set({ metricsOptIn }),
  setWorkerCount: (workerCount) => set({ workerCount }),
  setActiveModels: (activeModels) => set({ activeModels }),
}));
