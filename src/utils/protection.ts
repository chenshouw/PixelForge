import type { ProtectionSource } from '../types/ipc';

/** 导出时的侧车策略；auto 会按格式自动选择内嵌或侧车。 */
export type SidecarMode = 'auto' | 'always' | 'never';

export interface ExportProtectionState {
  target: string;
  tagCount: number;
  sidecarMode: SidecarMode;
}

const EMBEDDED_FORMATS = new Set(['png', 'jpeg', 'jpg', 'webp']);

/**
 * 判断当前导出是否会真正缺少跨会话保护。
 *
 * `never` 只关闭侧车，不会关闭 PNG/JPEG/WebP 内嵌；BMP 等格式在 `never`
 * 且存在保护区域时才需要用户显式确认无标记导出。
 *
 * @returns 需要确认返回 true；无保护区域或仍会写入标记/侧车时返回 false。
 */
export function needsUnprotectedConfirmation({
  target,
  tagCount,
  sidecarMode,
}: ExportProtectionState): boolean {
  if (tagCount === 0) return false;
  if (sidecarMode === 'always') return false;
  if (EMBEDDED_FORMATS.has(target.toLowerCase()) && sidecarMode !== 'never') return false;
  return sidecarMode === 'never' && !EMBEDDED_FORMATS.has(target.toLowerCase());
}

/** 将后端标记来源转换为用户可读标签。 */
export function protectionSourceLabel(source: ProtectionSource): string {
  switch (source) {
    case 'embedded':
      return '图片内嵌标记';
    case 'sidecar':
      return '同名侧车';
    case 'embedded_with_sidecar':
      return '侧车恢复（内嵌损坏）';
    default:
      return '未检测到标记';
  }
}

/** 生成保护状态摘要，避免各视图自行拼接数量与来源。 */
export function protectionSummary(tagCount: number, source: ProtectionSource): string {
  if (tagCount === 0) return protectionSourceLabel(source);
  return `已恢复 ${tagCount} 个保护区域 · ${protectionSourceLabel(source)}`;
}
