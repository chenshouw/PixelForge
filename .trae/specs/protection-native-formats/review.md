# TIFF/GIF/APNG 原生保护标记 - 独立评审

- [x] CP-R1: TIFF Tag 700 往返与目录保留
  - **Type**: `rule`
  - **Covers**: AC-1、TR-2.1、TR-2.2
  - **Evidence**: 小端/大端经典 TIFF 写入→提取→首帧解码通过；下一 IFD 指针保留测试、截断/非法偏移测试、BigTIFF 明确不支持测试通过。

- [x] CP-R2: GIF XMP 应用扩展往返
  - **Type**: `rule`
  - **Covers**: AC-2、TR-3.1、TR-3.2
  - **Evidence**: `XMP DataXMP` 应用扩展写入/提取通过，原图像字节保留且首帧可解码；截断子块返回错误。独立审查核对了 GCE、图像描述符和多帧遍历。

- [x] CP-R3: APNG tEXt 与格式识别
  - **Type**: `rule`
  - **Covers**: AC-3、TR-1.1、TR-1.2
  - **Evidence**: acTL/fcTL 数据在嵌入前后一致，tEXt 可恢复，首帧可解码；`decode_bytes_auto` 区分 APNG 与普通 PNG。

- [x] CP-R4: 统一打开与既有行为
  - **Type**: `rule`
  - **Covers**: AC-4、TR-4.1、TR-4.2
  - **Evidence**: IPC 测试验证三种格式经 open_path 恢复且来源 embedded；原有 PNG/JPEG/WebP/BMP 测试和全量工作区测试通过。

## Review History

### Review R1
- **Result**: `pass`
- **Evidence**: 独立只读审查未发现可证明的阻断/高严重度 correctness、数据损坏、越界或 panic 问题；确认 TIFF 新 IFD、GIF 多块遍历、APNG IEND 停止及损坏回退逻辑。
- **Advisory**: 未执行真实多帧样本动态模糊测试；本轮通过构造样本和静态审查覆盖主要边界。

### 补充验证
- 审查后新增 next IFD 指针保留和 BigTIFF 显式不支持测试；`cargo test -p pf-codec` 19 项通过。
- `cargo test --workspace`：最终 63 项 Rust 单元测试通过（pf-codec 19 项、pf-ipc 21 项），`cargo check --workspace --all-targets` 通过。
