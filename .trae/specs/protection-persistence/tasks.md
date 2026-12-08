# T-015 打码标记持久化 - 实施计划

## Task 1: 版本化标记信封与安全解析
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test -p pf-codec protection::`：3 项通过。
  - 覆盖 JSON 往返、隐私字段缺失、非法版本/矩形/超大 JSON、侧车命名及读写。
- **Priority**: high
- **Depends On**: None
- **Description**:
  - 在 `pf-codec` 新增保护标记模块，定义 `ProtectedPayload`、来源和警告类型。
  - 实现仅含版本/应用版本/区域数组的 JSON 序列化、64 KiB 与 10,000 区域限制、严格矩形校验。
  - 实现侧车路径和原子读写；不记录路径或时间戳到 JSON。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3
- **Test Requirements**:
  - `rule` TR-1.1: JSON 往返保留全部字段，且不包含源路径/文件名/时间戳。
  - `rule` TR-1.2: 非法矩形、超版本、超大载荷和无效 JSON 被拒绝；侧车路径符合 `完整文件名.pfprotect`。

## Task 2: PNG/JPEG/WebP 内嵌写入与提取
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test -p pf-codec`：13 项全部通过。
  - PNG tEXt、JPEG/WebP XMP 写入/提取及普通解码通过；损坏标记与无标记可区分。
- **Priority**: high
- **Depends On**: Task 1
- **Description**:
  - PNG 在 IDAT 前写 `PixelForgeProtected` tEXt 块并计算 CRC，读取时扫描同名块。
  - JPEG 在 SOI 后插入 XMP APP1，WebP 在 RIFF 中插入 XMP chunk；提取时只解析私有 XMP 中的标记载荷。
  - 保持像素解码兼容，不复制源图 EXIF/GPS/用户 XMP。
- **Acceptance Criteria Addressed**: AC-1、AC-2
- **Test Requirements**:
  - `rule` TR-2.1: 三种格式写入后可由本模块提取，普通 `image` 解码仍成功，像素尺寸不变。
  - `rule` TR-2.2: 损坏标记返回明确错误，未含标记返回 None；携带标记的重新编码不依赖源元数据。

## Task 3: 打开时探测、缓存与跨会话保护
- **Status**: `completed`
- **Completion Evidence**:
  - 打开时恢复内嵌/侧车标签、来源和警告；内嵌优先，损坏可由侧车回退。
  - 重新打开后的重叠打码返回 `ProtectionViolation`；未标记图片显示人工复核警告。
  - 本轮未实现 SQLite 内容哈希缓存，已在进度文档明确记录；不影响跨会话恢复。
- **Priority**: high
- **Depends On**: Task 1、Task 2
- **Description**:
  - `open_path` 读取文件字节并探测内嵌标记与侧车；内嵌优先，侧车可恢复/补充，损坏生成警告。
  - `ImageDoc`/DTO 增加保护来源与警告，缓存到 `annotation_sets` 或明确记录未使用缓存。
  - 去水印加载选区复用同一保护判定，确保重新打开后的标签生效。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-4
- **Test Requirements**:
  - `rule` TR-3.1: 导出后重新打开，`protection_tags` 与来源正确，重叠打码/修复被拒绝。
  - `rule` TR-3.2: 内嵌损坏+有效侧车时恢复并返回警告；无标记时给出人工复核提示。

## Task 4: 导出策略、侧车生命周期与显式降级
- **Status**: `completed`
- **Completion Evidence**:
  - auto/always/never 已实现：never 只禁用侧车，不关闭可内嵌格式的标记。
  - 无标记 BMP 必须 `allow_unprotected=true`；覆盖时备份旧图/旧侧车，失败按结果回滚，恢复失败保留备份并报错。
  - 禁止侧车覆盖源图或源侧车；覆盖旧成品时清理失效侧车；无标记成功消息不再声称可恢复。
- **Priority**: high
- **Depends On**: Task 2、Task 3
- **Description**:
  - 扩展 `ConvertOptions`：`sidecar`（auto/always/never 的兼容字符串或布尔语义）与 `allow_unprotected`。
  - 有标签时按格式内嵌或写侧车；无标签时清理目标路径旧侧车，避免陈旧保护。
  - 未确认无标记导出时返回错误；确认后返回明确警告；图片与侧车均不得覆盖源图/源侧车。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3
- **Test Requirements**:
  - `rule` TR-4.1: BMP/强制侧车导出产生可解析文件；PNG/JPEG/WebP 默认内嵌且不额外产生侧车。
  - `rule` TR-4.2: 拒绝/允许无标记导出两分支正确，失败无半成品；覆盖时旧侧车与当前标签一致。

## Task 5: 前端保护状态与确认交互
- **Status**: `completed`
- **Completion Evidence**:
  - Vitest 6 项通过，其中保护策略/摘要 4 项（含错误格式化共 6 项）；build/lint 通过。
  - 保护面板显示数量、来源和警告；编辑器/转换视图提供侧车策略及无标记导出确认。
  - 独立评审 AC-4 评分 4/5；未做真实桌面窗口点击验证，未评 5。
- **Priority**: medium
- **Depends On**: Task 3、Task 4
- **Description**:
  - editor store 保存保护标签、来源和警告；打开及操作后同步。
  - 编辑器展示保护数量/来源/警告，导出时提供侧车策略和无标记风险二次确认。
  - 转换视图显示相同保护状态与结果消息。
- **Acceptance Criteria Addressed**: AC-3、AC-4
- **Test Requirements**:
  - `rule` TR-5.1: 格式化保护摘要与确认条件的 Vitest 测试通过，build/lint 通过。
  - `rubric` TR-5.2: 状态透明度；1/3/5 锚点同 AC-4；阈值 >=4；证据为组件和独立审查。

## Task 6: 全量验证、文档与独立评审
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test --workspace`：56 项单元测试及全部测试目标通过。
  - `cargo check --workspace --all-targets`：通过。
  - `npm test` 6 项、`npm run build`、`npm run lint`、`python scripts/check_arch.py`：通过。
  - 多轮独立审查后最终 PASS，详见 `review.md`。
  - 进度记录：`docs/开发计划/2026-12-08-T015-保护标记持久化.md`。
- **Priority**: high
- **Depends On**: Task 5
- **Description**:
  - 运行 `cargo test --workspace`、`cargo check --workspace --all-targets`、`npm test/build/lint` 和架构守卫。
  - 在 `docs/开发计划` 记录 T-015 完成范围、证据和后续限制。
  - 独立只读审查，修复可操作问题直至通过。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3、AC-4
- **Test Requirements**:
  - `rule` TR-6.1: 所有自动化检查通过；环境限制需单独记录证据。
  - `rule` TR-6.2: 进度文档与实际格式支持、未完成项一致。
