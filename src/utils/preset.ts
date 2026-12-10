import type { PresetOptions } from '../types/ipc';

export type ScenePresetId = 'blog' | 'readme' | 'ppt' | 'chat';
export type WatermarkPosition = NonNullable<PresetOptions['watermark_position']>;

export type PresetGeometryKey = 'padding' | 'radius' | 'shadow' | 'borderWidth';

export interface PresetFormState {
  presetId: ScenePresetId;
  strength: number;
  padding: number;
  radius: number;
  shadow: number;
  borderWidth: number;
  /** 手动修改过的几何项作为最终绝对值，不再随强度滑块缩放。 */
  geometryOverrides: Record<PresetGeometryKey, boolean>;
  background: string;
  borderColor: string;
  watermark: boolean;
  watermarkText: string;
  watermarkPosition: WatermarkPosition;
  watermarkOpacity: number;
}

export const SCENE_PRESETS: { id: ScenePresetId; label: string; description: string }[] = [
  { id: 'blog', label: '博客配图', description: '深色背景 · 大留白 · 圆角阴影' },
  { id: 'readme', label: 'README', description: '浅色背景 · 紧凑留白 · 细边框' },
  { id: 'ppt', label: 'PPT 汇报', description: '高对比 · 宽留白 · 品牌色粗边框' },
  { id: 'chat', label: '群聊分享', description: '中性背景 · 适中留白 · 轻边框' },
];

export const PRESET_DEFAULTS: Record<ScenePresetId, { background: string; border: string }> = {
  blog: { background: '#182030', border: '#374151' },
  readme: { background: '#f6f8fb', border: '#d1d5db' },
  ppt: { background: '#0f172a', border: '#2563eb' },
  chat: { background: '#eef2f7', border: '#cbd5e1' },
};

export function defaultPresetForm(presetId: ScenePresetId = 'blog'): PresetFormState {
  return {
    presetId,
    strength: 1,
    padding: presetId === 'ppt' ? 110 : presetId === 'blog' ? 90 : presetId === 'chat' ? 54 : 36,
    radius: presetId === 'blog' ? 22 : presetId === 'chat' ? 16 : presetId === 'ppt' ? 14 : 8,
    shadow: presetId === 'ppt' ? 36 : presetId === 'blog' ? 28 : presetId === 'chat' ? 8 : 0,
    borderWidth: presetId === 'ppt' ? 8 : presetId === 'blog' ? 2 : 1,
    geometryOverrides: { padding: false, radius: false, shadow: false, borderWidth: false },
    background: PRESET_DEFAULTS[presetId].background,
    borderColor: PRESET_DEFAULTS[presetId].border,
    watermark: false,
    watermarkText: '',
    watermarkPosition: 'bottom_right',
    watermarkOpacity: 0.55,
  };
}

/**
 * 校验并构造 apply_preset options。
 *
 * @throws 当强度、透明度越界，或开启水印但文本为空/超长时抛出中文错误。
 */
export function buildPresetOptions(form: PresetFormState): PresetOptions {
  if (!Number.isFinite(form.strength) || form.strength < 0.5 || form.strength > 1.5) {
    throw new Error('预设强度必须在 0.5 至 1.5 之间');
  }
  if (!Number.isFinite(form.watermarkOpacity) || form.watermarkOpacity < 0 || form.watermarkOpacity > 1) {
    throw new Error('水印不透明度必须在 0 至 1 之间');
  }
  if (!/^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(form.background)) {
    throw new Error('背景颜色必须是 #RRGGBB 或 #RRGGBBAA');
  }
  if (!/^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(form.borderColor)) {
    throw new Error('边框颜色必须是 #RRGGBB 或 #RRGGBBAA');
  }
  if (form.watermark) {
    if (!form.watermarkText.trim()) throw new Error('开启水印后请输入非空文本');
    if (Array.from(form.watermarkText).length > 120) throw new Error('水印最多 120 个字符');
  }
  for (const [key, value, max] of [
    ['padding', form.padding, 300],
    ['radius', form.radius, 200],
    ['shadow', form.shadow, 200],
    ['borderWidth', form.borderWidth, 80],
  ] as const) {
    if (!Number.isFinite(value) || value < 0 || value > max) {
      throw new Error(`${key} 必须在 0 至 ${max} 之间`);
    }
  }
  const fieldByGeometry = {
    padding: 'padding',
    radius: 'radius',
    shadow: 'shadow',
    borderWidth: 'border_width',
  } as const satisfies Record<PresetGeometryKey, keyof PresetOptions>;
  const overrides = Object.fromEntries(
    (Object.keys(fieldByGeometry) as PresetGeometryKey[])
      .filter((key) => form.geometryOverrides[key])
      .map((key) => [fieldByGeometry[key], form[key]]),
  ) as Partial<PresetOptions>;
  return {
    strength: form.strength,
    // 仅发送手动覆盖项；其余字段由后端按 strength 缩放模板默认值。
    ...overrides,
    background: form.background,
    border_color: form.borderColor,
    watermark: form.watermark,
    watermark_text: form.watermark ? form.watermarkText : '',
    watermark_position: form.watermarkPosition,
    watermark_opacity: form.watermarkOpacity,
  };
}
