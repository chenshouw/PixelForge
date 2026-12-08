import type { LayerDto } from '../../types/ipc';

interface LayerPanelProps {
  layers: LayerDto[];
  onSelect: (id: string) => void;
}

export function LayerPanel({ layers, onSelect }: LayerPanelProps) {
  return (
    <aside className="panel">
      <h3>图层</h3>
      {layers.length === 0 ? <p className="muted">尚无标注图层</p> : null}
      <ul>
        {layers.map((layer) => (
          <li key={layer.id}>
            <button type="button" onClick={() => onSelect(layer.id)}>
              {layer.kind} · 层级 {layer.z_order}
            </button>
          </li>
        ))}
      </ul>
    </aside>
  );
}
