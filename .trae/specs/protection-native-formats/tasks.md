# TIFF/GIF/APNG 原生保护标记 - 实施计划

## Task 1: 容器公共校验与 APNG 支持
- **Status**: `completed`
- **Completion Evidence**:
  - APNG acTL 识别、tEXt 往返、acTL/fcTL 保持和首帧解码测试通过；普通 PNG 路径保留。

## Task 2: TIFF 经典 IFD Tag 700 读写
- **Status**: `completed`
- **Completion Evidence**:
  - 小端/大端 TIFF 写入→提取→解码通过，非法偏移/截断测试通过；采用追加 IFD 保留原数据偏移。

## Task 3: GIF XMP 应用扩展
- **Status**: `completed`
- **Completion Evidence**:
  - GIF XMP 扩展写入/提取、首帧解码、原图像字节保留及截断检测测试通过。
- **Priority**: high
- **Depends On**: None
- **Description**:
  - 复用 PNG chunk 扫描，识别 `acTL`，把 APNG 纳入 tEXt 嵌入/提取和格式探测。
  - 增加 chunk 边界、重复标记及动画 chunk 保留测试。
- **Acceptance Criteria Addressed**: AC-3、AC-4
- **Test Requirements**:
  - `rule` TR-1.1: APNG 写入/提取成功，acTL/fcTL/fdAT 字节保持，首帧可解码。
  - `rule` TR-1.2: 普通 PNG 仍按 PNG 处理，截断 chunk 返回明确错误。

## Task 2: TIFF 经典 IFD Tag 700 读写
- **Status**: `completed`
- **Completion Evidence**:
  - 与上方同名任务为计划合并遗留的重复条目；实现与验证已完成，独立审查 CP-R1 通过。
- **Priority**: high
- **Depends On**: Task 1
- **Description**:
  - 解析 II/MM、magic 42、首 IFD 偏移和目录项；安全处理类型/数量/偏移。
  - 写入或替换 Tag 700，保留其它 entries 和 next IFD；支持内外联值及必要的新数据区。
  - 提取 Tag 700 并复用 XMP 解析；BigTIFF/不支持布局明确报错。
- **Acceptance Criteria Addressed**: AC-1、AC-4
- **Test Requirements**:
  - `rule` TR-2.1: 小端/大端样本写入→提取→解码通过，旧 entries 与 next IFD 保留。
  - `rule` TR-2.2: 非法 offset/count/截断输入返回错误且不 panic；BigTIFF 返回可降级错误。

## Task 3: GIF XMP 应用扩展
- **Status**: `completed`
- **Completion Evidence**:
  - 与上方同名任务为计划合并遗留的重复条目；实现与验证已完成，独立审查 CP-R2 通过。
- **Priority**: high
- **Depends On**: Task 1
- **Description**:
  - 在逻辑屏幕/全局色表后插入 `0x21 0xFF 0x0B "XMP DataXMP"` 及分块 XMP 数据。
  - 扫描扩展块、重组子块并提取私有 XMP；不改动图像帧和其它扩展。
- **Acceptance Criteria Addressed**: AC-2、AC-4
- **Test Requirements**:
  - `rule` TR-3.1: 含 GCE 的 GIF 写入→提取→首帧解码通过，图像数据与其它扩展保留。
  - `rule` TR-3.2: 截断子块/重复保护扩展返回明确错误。

## Task 4: IPC 格式识别、打开恢复与回归
- **Status**: `completed`
- **Completion Evidence**:
  - `native_tiff_gif_apng_markers_restore_on_open` 通过：三种格式均识别正确、恢复 1 个标签且来源 embedded。
  - 全量工作区测试通过；能力矩阵明确“首帧解码与原生标记已接入，编码待后续”，未开放导出。
- **Priority**: high
- **Depends On**: Task 2、Task 3
- **Description**:
  - `decode_bytes_auto` 识别 APNG；`detect_protection_for_open` 使用实际格式。
  - 补充三种格式经 open_path 的恢复/损坏警告测试，保持侧车回退。
  - 更新能力矩阵说明，但不开放导出。
- **Acceptance Criteria Addressed**: AC-4
- **Test Requirements**:
  - `rule` TR-4.1: 三种样本打开后标签与来源正确，损坏时走侧车并产生警告。
  - `rule` TR-4.2: 原有 PNG/JPEG/WebP/BMP 测试与全量工作区测试通过。

## Task 5: 全量验证、文档与独立审查
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test --workspace`：最终 63 项通过；其中 pf-codec 19 项、pf-ipc 21 项。
  - `cargo check --workspace --all-targets`、`npm test` 6 项、build/lint、架构守卫通过。
  - 独立容器审查 PASS；补充 next IFD 与 BigTIFF 回归。
  - 完成文档：`docs/开发计划/2026-12-08-T015-TIFF-GIF-APNG-原生标记.md`。
- **Priority**: medium
- **Depends On**: Task 4
- **Description**:
  - 运行 Rust 全量测试、check all-targets、前端既有测试与架构守卫。
  - 更新 T-015 进度文档中的格式支持边界，独立审查至 PASS。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3、AC-4
- **Test Requirements**:
  - `rule` TR-5.1: 所有自动化检查通过；限制项有明确记录。
  - `rule` TR-5.2: 文档不宣称已支持 TIFF/GIF 导出或 APNG 动画编码。
