# T-015 打码标记持久化 - 独立评审

- [x] CP-R1: PNG/JPEG/WebP 内嵌标记跨会话恢复
  - **Type**: `rule`
  - **Covers**: AC-1、TR-2.1、TR-3.1
  - **Evidence**: 三种格式导出后重新打开均恢复区域且来源为 embedded；重叠打码返回 ProtectionViolation；`sidecar=never` 三格式仍可提取内嵌标记。

- [x] CP-R2: 侧车降级、损坏恢复与安全读取
  - **Type**: `rule`
  - **Covers**: AC-2、TR-1.2、TR-3.2、TR-4.1
  - **Evidence**: BMP 侧车往返通过；损坏内嵌+有效侧车恢复并产生警告；侧车读取限制为 64 KiB+1；侧车路径和 JSON 隐私字段测试通过。

- [x] CP-R3: 无标记导出确认与文件安全
  - **Type**: `rule`
  - **Covers**: AC-3、TR-4.2
  - **Evidence**: 未确认时 BMP+never 返回 ProtectionViolation；确认后成功且不宣称可恢复；源图/源侧车覆盖被拒绝；覆盖导出前备份，侧车失败恢复旧图，恢复失败保留备份并明确报错。

- [x] CP-U1: 用户可见的保护状态
  - **Type**: `rubric`
  - **Covers**: AC-4、TR-5.2
  - **Scale**: 1-5
  - **Anchors**: 1=无提示；3=仅数量；5=数量、来源、损坏/缺失与降级后果清晰且确认不可误触。
  - **Pass Threshold**: >= 4
  - **Evidence**: 独立审查评分 4/5。保护面板、来源摘要、警告列表、侧车策略与无标记二次确认均已接通；未进行真实桌面窗口点击验证，未评 5。

## Review History

### Review R1
- **Result**: `fail`
- **Evidence**: 发现覆盖导出失败可能删除旧图、源图可能等于目标侧车、超大侧车未限流。
- **Remediation**: 增加备份/回滚、路径冲突拒绝和限流读取，并补两项回归测试。

### Review R2
- **Result**: `fail`
- **Evidence**: `never` 误关闭内嵌；回滚忽略复制失败并可能误报已恢复。
- **Remediation**: 分离内嵌与侧车条件；回滚检查恢复结果、失败保留备份并上报；补三格式 never 断言。

### Review R3
- **Result**: `fail`
- **Evidence**: 无标记导出成功消息仍称可恢复，转换视图存在过期“后续版本”文案。
- **Remediation**: 仅在内嵌或侧车成功时追加恢复提示，更新界面文案并增加消息断言。

### Review R4
- **Result**: `pass`
- **Evidence**: 全新独立上下文确认 AC-1～AC-4 无阻断/高严重度问题；最终消息分支与界面文案正确。
- **Verification**: `cargo test --workspace` 56 项通过，`cargo check --workspace --all-targets` 通过，`npm test` 6 项、build/lint/架构守卫通过。
- **Remaining Advisory**: 未执行真实 Tauri 窗口端到端点击；SQLite 内容哈希缓存、TIFF/GIF 原生标记与批量导入探测不在本轮范围。
