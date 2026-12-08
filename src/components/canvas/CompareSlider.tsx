interface CompareSliderProps {
  value: number;
  onChange: (value: number) => void;
}

export function CompareSlider({ value, onChange }: CompareSliderProps) {
  return (
    <label className="compare-slider">
      前后对比
      <input
        type="range"
        min={0}
        max={100}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      />
    </label>
  );
}
