import type { LayerDto } from '../../types/ipc';

interface LayerOverlayProps {
  layers: LayerDto[];
  onSelect: (id: string) => void;
}

export function LayerOverlay({ layers, onSelect }: LayerOverlayProps) {
  return (
    <div className="layer-overlay">
      {layers.map((layer) => (
        <button key={layer.id} type="button" onClick={() => onSelect(layer.id)}>
          {layer.kind} #{layer.z_order}
        </button>
      ))}
    </div>
  );
}
