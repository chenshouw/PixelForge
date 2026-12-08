import { useState } from 'react';
import { AnimateView } from './views/AnimateView';
import { BatchView } from './views/BatchView';
import { ConvertView } from './views/ConvertView';
import { EditorView } from './views/EditorView';
import { SettingsView } from './views/SettingsView';

const VIEWS = [
  { key: 'editor', label: '单图编辑', component: EditorView },
  { key: 'batch', label: '批量处理', component: BatchView },
  { key: 'convert', label: '格式转换', component: ConvertView },
  { key: 'animate', label: '动图制作', component: AnimateView },
  { key: 'settings', label: '设置与统计', component: SettingsView },
] as const;

type ViewKey = (typeof VIEWS)[number]['key'];

export default function App() {
  const [active, setActive] = useState<ViewKey>('editor');
  const Current = VIEWS.find((view) => view.key === active)!.component;

  return (
    <div className="app-shell">
      <nav className="side-nav" aria-label="主视图">
        <div className="brand">
          <strong>图匠</strong>
          <span>PixelForge</span>
        </div>
        {VIEWS.map((view) => (
          <button
            key={view.key}
            type="button"
            className={active === view.key ? 'active' : ''}
            onClick={() => setActive(view.key)}
          >
            {view.label}
          </button>
        ))}
      </nav>
      <main className="main-area">
        <Current />
      </main>
    </div>
  );
}
