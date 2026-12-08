import { describe, expect, it } from 'vitest';
import { needsUnprotectedConfirmation, protectionSummary } from './protection';

describe('needsUnprotectedConfirmation', () => {
  it('无保护区域时不需要确认', () => {
    expect(needsUnprotectedConfirmation({ target: 'bmp', tagCount: 0, sidecarMode: 'never' })).toBe(false);
  });

  it('可内嵌格式即使不写侧车也仍受保护', () => {
    for (const target of ['png', 'jpeg', 'webp']) {
      expect(needsUnprotectedConfirmation({ target, tagCount: 2, sidecarMode: 'never' })).toBe(false);
    }
  });

  it('BMP 只有关闭侧车且存在标签时才要求确认', () => {
    expect(needsUnprotectedConfirmation({ target: 'bmp', tagCount: 1, sidecarMode: 'auto' })).toBe(false);
    expect(needsUnprotectedConfirmation({ target: 'bmp', tagCount: 1, sidecarMode: 'always' })).toBe(false);
    expect(needsUnprotectedConfirmation({ target: 'bmp', tagCount: 1, sidecarMode: 'never' })).toBe(true);
  });
});

describe('protectionSummary', () => {
  it('显示区域数量与来源', () => {
    expect(protectionSummary(3, 'embedded')).toContain('3 个');
    expect(protectionSummary(3, 'embedded')).toContain('内嵌');
    expect(protectionSummary(1, 'sidecar')).toContain('侧车');
    expect(protectionSummary(0, 'none')).toContain('未检测');
  });
});
