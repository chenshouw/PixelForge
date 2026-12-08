import { describe, expect, it } from 'vitest';
import { formatIpcError } from './error';

describe('formatIpcError', () => {
  it('提取 Tauri 后端错误对象中的中文消息', () => {
    expect(formatIpcError({ code: 'ProtectionViolation', message: '区域受保护' })).toBe('区域受保护');
  });

  it('兼容 Error、字符串和未知值', () => {
    expect(formatIpcError(new Error('读取失败'))).toBe('读取失败');
    expect(formatIpcError('参数错误')).toBe('参数错误');
    expect(formatIpcError({ code: 'Cancelled' })).toContain('Cancelled');
    expect(formatIpcError(null)).toContain('未知错误');
  });
});
