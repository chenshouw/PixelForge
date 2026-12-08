/**
 * 将 Tauri 拒绝值转换为可读消息。
 *
 * 后端错误载荷为 `{ code, message }`，直接 String(error) 会显示
 * `[object Object]`；同时兼容普通 Error、字符串和未知异常。
 *
 * @param error IPC 调用或前端逻辑抛出的未知值。
 * @returns 可直接展示给用户的错误文本。
 */
export function formatIpcError(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === 'string') return error;
  if (error && typeof error === 'object') {
    const payload = error as { message?: unknown; code?: unknown };
    if (typeof payload.message === 'string' && payload.message.trim()) {
      return payload.message;
    }
    if (typeof payload.code === 'string' && payload.code) {
      return `操作失败（${payload.code}）`;
    }
  }
  return '发生未知错误，请查看应用日志';
}
