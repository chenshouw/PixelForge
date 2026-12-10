import { describe, expect, it } from 'vitest';
import { buildPresetOptions, defaultPresetForm, SCENE_PRESETS } from './preset';

describe('scene preset options', () => {
  it('provides four templates and snake_case request fields', () => {
    expect(SCENE_PRESETS.map((preset) => preset.id)).toEqual(['blog', 'readme', 'ppt', 'chat']);
    const options = buildPresetOptions(defaultPresetForm('ppt'));
    expect(options).toMatchObject({
      strength: 1,
      background: '#0f172a',
      border_color: '#2563eb',
      watermark: false,
      watermark_position: 'bottom_right',
    });
    expect(options).not.toHaveProperty('borderColor');
    expect(defaultPresetForm('blog').borderWidth).toBe(2);
    expect(defaultPresetForm('readme').borderWidth).toBe(1);
    expect(defaultPresetForm('ppt').borderWidth).toBe(8);
    expect(defaultPresetForm('chat').borderWidth).toBe(1);
  });

  it('requires watermark text only when watermark is enabled', () => {
    const disabled = defaultPresetForm('chat');
    expect(buildPresetOptions(disabled).watermark_text).toBe('');
    const enabled = { ...disabled, watermark: true, watermarkText: '   ' };
    expect(() => buildPresetOptions(enabled)).toThrow('非空文本');
    expect(() => buildPresetOptions({ ...enabled, watermarkText: 'PixelForge' })).not.toThrow();
  });

  it('sends only manually overridden geometry so strength remains effective', () => {
    const linked = buildPresetOptions({ ...defaultPresetForm('blog'), strength: 1.5 });
    expect(linked).not.toHaveProperty('padding');
    expect(linked).not.toHaveProperty('radius');
    expect(linked).not.toHaveProperty('shadow');
    expect(linked).not.toHaveProperty('border_width');
    const overridden = buildPresetOptions({
      ...defaultPresetForm('blog'),
      geometryOverrides: { ...defaultPresetForm('blog').geometryOverrides, padding: true },
      padding: 120,
    });
    expect(overridden.padding).toBe(120);
    expect(overridden).not.toHaveProperty('radius');
  });

  it('rejects out-of-range strength and opacity', () => {
    expect(() => buildPresetOptions({ ...defaultPresetForm(), strength: 2 })).toThrow('0.5 至 1.5');
    expect(() => buildPresetOptions({ ...defaultPresetForm(), watermarkOpacity: -0.1 })).toThrow('0 至 1');
    expect(() => buildPresetOptions({ ...defaultPresetForm(), background: 'red' })).toThrow('背景颜色');
  });
});
