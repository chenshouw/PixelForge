# T-015 TIFF/GIF/APNG 原生保护标记 - 完成记录

## 范围

本轮接续 T-015，完成 TIFF、GIF、APNG 的原生保护标记读写与打开探测。按确认范围，**不新增 TIFF/GIF 导出，不实现 GIF/APNG 动画编码或帧保留**；当前仍只编辑/解码首帧。

## 实现内容

- **TIFF**
  - 支持经典 little-endian（II）和 big-endian（MM）TIFF。
  - 使用 Tag 700（XMLPacket，UNDEFINED）保存 XMP。
  - 将包含原 entries 和新 Tag 700 的 IFD 追加到文件末尾，并更新首 IFD 指针；原像素条带、数据偏移和下一 IFD 指针保持不变。
  - 对 IFD 数量、entry 范围、Tag 700 偏移/长度做边界检查；BigTIFF 明确返回“不支持原生写入”，由侧车降级。
- **GIF**
  - 在逻辑屏幕和全局色表后插入 `XMP DataXMP` 应用扩展。
  - 扫描应用扩展、图形控制扩展、图像描述符、局部色表和数据子块，提取私有 XMP。
  - 不重编码帧，不删除其它扩展；重复保护扩展和截断子块会返回明确错误。
- **APNG**
  - 通过 `acTL` 识别 APNG，复用 PNG `PixelForgeProtected` tEXt。
  - 插入过程不修改 `acTL/fcTL/fdAT`，首帧仍可由现有 image 解码器读取。
  - 普通 PNG 继续识别为 PNG；APNG 在 ImageDoc 中保留独立格式值。
- **统一探测**
  - `metadata::embed/extract` 已支持 Tiff/Gif/Apng。
  - `open_path` 按实际文件格式探测，恢复来源 embedded；损坏时沿用“警告 + 侧车恢复”。
  - 能力矩阵更新为“首帧解码与原生保护标记已接入；动画/静态编码待后续”。

## 验证

- `cargo test --workspace`：最终 63 项通过（pf-codec 19 项、pf-ipc 21 项）。
- `cargo test -p pf-codec`：19 项通过。
- `cargo check --workspace --all-targets`：通过。
- `npm test`：6 项通过；`npm run build`、`npm run lint`：通过。
- `python scripts/check_arch.py`：通过。
- 独立容器审查：PASS，未发现阻断/高严重度问题。
- 新增 IPC 测试覆盖 TIFF/GIF/APNG 经 `open_path` 恢复标签和 embedded 来源。

## 限制与后续

- TIFF 仅支持经典 IFD；BigTIFF 写入未实现，仍可使用 `.pfprotect`。
- 本轮不提供 TIFF/GIF 导出按钮；后续开放静态导出时可直接复用 `metadata::embed`。
- APNG/GIF 多帧导出、帧延迟保持和完整动画编辑属于 T-025/T-050～T-052。
- 尚未进行真实多帧 GIF/APNG 大样本兼容性和模糊测试；建议动画任务启动时补充真实样本集。
- 当前目录不是 Git 仓库，未创建版本提交。
