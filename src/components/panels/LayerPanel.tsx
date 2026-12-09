import { useEffect, useState } from 'react';
import type { LayerDto } from '../../types/ipc';
import { layerLabel } from '../../utils/annotation';

interface LayerPanelProps {
  layers: LayerDto[];
  selectedId: string | null;
  busy?: boolean;
  onSelect: (id: string | null) => void;
  onDelete: (layer: LayerDto) => void;
  onChange: (layer: LayerDto) => void;
}

/** 图层列表与选中对象的常用属性；组件本身不调用 IPC。 */
export function LayerPanel({ layers, selectedId, busy = false, onSelect, onDelete, onChange }: LayerPanelProps) {
  const selected = layers.find((layer) => layer.id === selectedId) ?? null;
  return (
    <aside className="panel layer-panel">
      <h3>标注图层</h3>
      {layers.length === 0 ? <p className="muted">尚无标注图层；选择上方工具后在图片上拖动创建。</p> : null}
      <ul className="layer-list">
        {[...layers].sort((a, b) => b.z_order - a.z_order).map((layer) => (
          <li key={layer.id} className={layer.id === selectedId ? 'selected' : ''}>
            <button type="button" className="layer-select" onClick={() => onSelect(layer.id)}>
              {layerLabel(layer.kind)} · {layer.z_order}
              {layer.kind === 'number' ? ` #${String(layer.style.number ?? '')}` : ''}
            </button>
            <button type="button" className="icon-button" disabled={busy}
              aria-label={`${layer.visible ? '隐藏' : '显示'}${layerLabel(layer.kind)}`}
              onClick={() => onChange({ ...layer, visible: !layer.visible })}>
              {layer.visible ? '显示' : '隐藏'}
            </button>
            <button type="button" className="icon-button danger" disabled={busy}
              onClick={() => onDelete(layer)}>删除</button>
          </li>
        ))}
      </ul>
      {selected && (
        <LayerEditor key={selected.id} layer={selected} busy={busy} onChange={onChange} />
      )}
    </aside>
  );
}

function LayerEditor({ layer, busy, onChange }: {
  layer: LayerDto;
  busy: boolean;
  onChange: (layer: LayerDto) => void;
}) {
  const [text, setText] = useState(typeof layer.style.text === 'string' ? layer.style.text : '');
  const [number, setNumber] = useState(Number(layer.style.number) || 1);
  const [color, setColor] = useState(typeof layer.style.color === 'string' ? layer.style.color : '#ff4d4f');
  const [strokeWidth, setStrokeWidth] = useState(Number(layer.style.stroke_width) || 4);
  const [fontSize, setFontSize] = useState(Number(layer.style.font_size) || 32);
  const [blockSize, setBlockSize] = useState(Number(layer.style.block_size) || 16);

  useEffect(() => {
    setText(typeof layer.style.text === 'string' ? layer.style.text : '');
    setNumber(Number(layer.style.number) || 1);
    setColor(typeof layer.style.color === 'string' ? layer.style.color : '#ff4d4f');
    setStrokeWidth(Number(layer.style.stroke_width) || 4);
    setFontSize(Number(layer.style.font_size) || 32);
    setBlockSize(Number(layer.style.block_size) || 16);
  }, [layer]);

  const commitStyle = (patch: Record<string, unknown>) => {
    onChange({ ...layer, style: { ...layer.style, ...patch } });
  };

  return (
    <div className="layer-properties">
      <h4>{layerLabel(layer.kind)}属性</h4>
      {layer.kind !== 'mosaic' && (
        <label className="field">
          颜色
          <input type="color" value={toColorInput(color)} disabled={busy}
            onChange={(event) => setColor(event.target.value)}
            onBlur={() => commitStyle({ color })} />
        </label>
      )}
      {(layer.kind === 'rectangle' || layer.kind === 'arrow' || layer.kind === 'brush') && (
        <label className="field">
          线宽（相对 1000px 图高）
          <input type="number" min={0.5} max={100} step={0.5} value={strokeWidth} disabled={busy}
            onChange={(event) => setStrokeWidth(Number(event.target.value))}
            onBlur={() => commitStyle({ stroke_width: strokeWidth })} />
        </label>
      )}
      {layer.kind === 'text' && (
        <>
          <label className="field">
            文字内容
            <textarea rows={3} value={text} disabled={busy}
              onChange={(event) => setText(event.target.value)}
              onBlur={() => {
                if (text.trim()) commitStyle({ text });
              }} />
          </label>
          <label className="field">
            字号（相对 1000px 图高）
            <input type="number" min={6} max={240} value={fontSize} disabled={busy}
              onChange={(event) => setFontSize(Number(event.target.value))}
              onBlur={() => commitStyle({ font_size: fontSize })} />
          </label>
        </>
      )}
      {layer.kind === 'number' && (
        <label className="field">
          序号
          <input type="number" min={1} max={9999} value={number} disabled={busy}
            onChange={(event) => setNumber(Number(event.target.value))}
            onBlur={() => commitStyle({ number })} />
        </label>
      )}
      {layer.kind === 'mosaic' && (
        <label className="field">
          马赛克块大小
          <input type="number" min={2} max={100} value={blockSize} disabled={busy}
            onChange={(event) => setBlockSize(Number(event.target.value))}
            onBlur={() => commitStyle({ block_size: blockSize })} />
          <span className="muted">导出并确认烘焙后，此图层会移除且不可恢复。</span>
        </label>
      )}
    </div>
  );
}

function toColorInput(value: string): string {
  return /^#[0-9a-fA-F]{6}$/.test(value) ? value : '#ff4d4f';
}
