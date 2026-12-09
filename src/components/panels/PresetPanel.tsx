import { useState } from 'react';
import type { PresetOptions } from '../../types/ipc';
import {
  buildPresetOptions,
  defaultPresetForm,
  SCENE_PRESETS,
  type PresetGeometryKey,
  type ScenePresetId,
  type WatermarkPosition,
} from '../../utils/preset';

interface PresetPanelProps {
  disabled?: boolean;
  busy?: boolean;
  onApply: (presetId: ScenePresetId, options: PresetOptions) => Promise<void>;
  onError: (message: string) => void;
}

/** 四种固定场景预设及常用微调；不提供命名方案库。 */
export function PresetPanel({ disabled = false, busy = false, onApply, onError }: PresetPanelProps) {
  const [form, setForm] = useState(() => defaultPresetForm());
  const update = <K extends keyof typeof form>(key: K, value: (typeof form)[K]) => {
    setForm((current) => ({ ...current, [key]: value }));
  };
  const selectPreset = (presetId: ScenePresetId) => {
    setForm((current) => ({
      ...current,
      ...defaultPresetForm(presetId),
      watermark: current.watermark,
      watermarkText: current.watermarkText,
    }));
  };
  /** 修改数值即视为最终覆盖；点击“恢复模板几何”后重新随强度缩放。 */
  const updateGeometry = (key: PresetGeometryKey, value: number) => {
    setForm((current) => ({
      ...current,
      [key]: value,
      geometryOverrides: { ...current.geometryOverrides, [key]: true },
    }));
  };
  const resetGeometry = () => {
    setForm((current) => {
      const defaults = defaultPresetForm(current.presetId);
      return {
        ...current,
        padding: defaults.padding,
        radius: defaults.radius,
        shadow: defaults.shadow,
        borderWidth: defaults.borderWidth,
        geometryOverrides: { ...defaults.geometryOverrides },
      };
    });
  };
  const geometryInputs: { key: PresetGeometryKey; label: string; max: number }[] = [
    { key: 'padding', label: '留白（‰ 短边）', max: 300 },
    { key: 'radius', label: '圆角（‰）', max: 200 },
    { key: 'shadow', label: '阴影（‰）', max: 200 },
    { key: 'borderWidth', label: '边框宽（‰）', max: 80 },
  ];

  return (
    <section className="panel preset-panel">
      <h3>场景预设</h3>
      <div className="preset-grid">
        {SCENE_PRESETS.map((preset) => (
          <button key={preset.id} type="button"
            className={form.presetId === preset.id ? 'preset-card active' : 'preset-card secondary'}
            disabled={disabled || busy} onClick={() => selectPreset(preset.id)}>
            <strong>{preset.label}</strong>
            <span>{preset.description}</span>
          </button>
        ))}
      </div>
      <div className="form-grid preset-controls">
        <label className="field">
          模板几何强度：{form.strength.toFixed(2)}×
          <input type="range" min={0.5} max={1.5} step={0.05} value={form.strength}
            disabled={disabled || busy}
            onChange={(event) => update('strength', Number(event.target.value))} />
        </label>
        <p className="muted preset-strength-help">强度作用于未手动覆盖的几何项；手动数值为最终值。</p>
        <div className="preset-numeric-grid">
          {geometryInputs.map(({ key, label, max }) => (
            <label className="field" key={key}>
              {label}{form.geometryOverrides[key] ? '（手动）' : '（随强度）'}
              <input type="number" min={0} max={max} value={form[key]} disabled={disabled || busy}
                onChange={(event) => updateGeometry(key, Number(event.target.value))} />
            </label>
          ))}
        </div>
        <button type="button" className="secondary preset-reset-geometry"
          disabled={disabled || busy} onClick={resetGeometry}>恢复模板几何并启用强度联动</button>
        <div className="preset-colors">
          <label className="field">
            背景
            <input type="color" value={toColorInput(form.background)} disabled={disabled || busy}
              onChange={(event) => update('background', event.target.value)} />
          </label>
          <label className="field">
            边框
            <input type="color" value={toColorInput(form.borderColor)} disabled={disabled || busy}
              onChange={(event) => update('borderColor', event.target.value)} />
          </label>
        </div>
        <label className="checkbox">
          <input type="checkbox" checked={form.watermark} disabled={disabled || busy}
            onChange={(event) => update('watermark', event.target.checked)} />
          添加文字水印
        </label>
        {form.watermark && (
          <>
            <label className="field">
              水印文字
              <input aria-label="水印文字" value={form.watermarkText} maxLength={120}
                disabled={disabled || busy} onChange={(event) => update('watermarkText', event.target.value)} />
            </label>
            <label className="field">
              水印位置
              <select value={form.watermarkPosition} disabled={disabled || busy}
                onChange={(event) => update('watermarkPosition', event.target.value as WatermarkPosition)}>
                <option value="bottom_right">右下</option>
                <option value="bottom_left">左下</option>
                <option value="top_right">右上</option>
                <option value="top_left">左上</option>
              </select>
            </label>
            <label className="field">
              不透明度：{Math.round(form.watermarkOpacity * 100)}%
              <input type="range" min={0} max={1} step={0.05} value={form.watermarkOpacity}
                disabled={disabled || busy}
                onChange={(event) => update('watermarkOpacity', Number(event.target.value))} />
            </label>
          </>
        )}
        <button type="button" disabled={disabled || busy} onClick={() => {
          try {
            const options = buildPresetOptions(form);
            void onApply(form.presetId, options);
          } catch (error) {
            onError(error instanceof Error ? error.message : String(error));
          }
        }}>应用并更新工作副本</button>
      </div>
      <p className="muted">预设会扩展画布并直接更新当前工作副本；重复应用会叠加留白和边框，本轮不提供撤销。自定义预设库不在当前范围。</p>
    </section>
  );
}

function toColorInput(value: string): string {
  return /^#[0-9a-fA-F]{6}$/.test(value) ? value : '#182030';
}
