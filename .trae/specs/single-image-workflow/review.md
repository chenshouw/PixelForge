# 单图真实处理闭环 - 独立评审

- [x] CP-R1: 常见格式解码与真实预览
  - **Type**: `rule`
  - **Covers**: AC-1、TR-1.1、TR-3.1
  - **Evidence**: PNG/JPEG 打开与预览测试通过；JPEG 用例断言 6×4 原尺寸、PNG 签名及 3×2 预览。`cargo test --workspace` 43 项通过。

- [x] CP-R2: 像素编辑、不可逆覆盖与保护语义
  - **Type**: `rule`
  - **Covers**: AC-2、TR-2.1～2.3、TR-6.1
  - **Evidence**: 裁剪/缩放/纯色/马赛克测试、保护区域拦截、微小区域像素交集、裁剪重映射和并发事务测试通过；源文件字节不变断言通过。

- [x] CP-R3: 真实编码导出与失败清理
  - **Type**: `rule`
  - **Covers**: AC-3、TR-1.2、TR-1.3、TR-3.2
  - **Evidence**: PNG/JPEG/WebP 导出后重新解码且尺寸正确；源文件/已有文件覆盖被拒绝；非法目录、错误扩展名和临时文件清理测试通过。

- [x] CP-U1: 单图交互闭环与错误反馈
  - **Type**: `rubric`
  - **Covers**: AC-4、TR-4.2
  - **Scale**: 1-5
  - **Anchors**: 1=占位图与模拟操作；3=可处理但状态/错误不完整；5=打开、选区、处理、刷新、导出与错误反馈一致。
  - **Pass Threshold**: >= 4
  - **Evidence**: 独立代码审查评分 4/5。真实预览、指针选区、处理后刷新、格式/质量/路径/覆盖选项及 `{code,message}` 可读错误均已接通。未做真实 Tauri 窗口点击验证，且系统文件对话框/矢量合成属于非目标，因此未评 5。

## Review History

### Review R1
- **Result**: `fail`
- **Evidence**: 独立审查发现 Tauri 参数命名、并发丢失更新、像素级保护偏差、旧预览残留、缩放溢出 5 项问题。
- **Remediation**: 已物化为 Task 6 并全部修复。

### Review R2
- **Result**: `fail`
- **Evidence**: 首轮问题已修复，但空图层 ID 生成后未写回 DTO，导致标注保存失败。
- **Remediation**: 修复并新增 `new_annotation_id_is_returned_and_saved` 回归测试。

### Review R3
- **Result**: `fail`
- **Evidence**: 后端错误对象显示为 `[object Object]`；JPEG 预览和失败导出清理缺少规格要求的直接证据。
- **Remediation**: 新增统一错误格式化与 Vitest 测试，补充 JPEG 预览和失败导出清理测试。

### Review R4
- **Result**: `pass`
- **Evidence**: 全新独立上下文复核 AC-1～AC-4 未见阻断；`cargo test --workspace` 43 项、`npm test` 2 项、`npm run build`、`npm run lint`、`python scripts/check_arch.py` 均通过。
- **Remaining Advisory**: 尚未执行真实桌面窗口的端到端点击验证；`cargo fmt --check` 因本机未安装 rustfmt 未运行。二者不影响本轮代码验收，但应在具备桌面环境和工具链时补充。
