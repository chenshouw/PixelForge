# TIFF/GIF/APNG 原生保护标记 - 需求规格

## 概述
- **摘要**：把 T-015 的原生保护标记从 PNG/JPEG/WebP 扩展到 TIFF、GIF、APNG，减少对 `.pfprotect` 侧车的依赖。
- **目的**：让这三类图片复制、改名或单独移动后，仍能从图片自身恢复打码保护区域。
- **目标用户**：处理 TIFF 截图/扫描图、GIF 教程和 APNG 动图后再次编辑或导出的用户。

## 已确认范围
- 本轮只做**标记层、打开探测、损坏警告与测试**，不新增 TIFF/GIF 静态导出界面，不实现 GIF/APNG 动画编码、帧保留或时间轴。
- 不改变当前“编辑首帧、输出静态图”的产品边界。
- 不实现 BigTIFF 写入；遇到 BigTIFF 或不受支持的变体时返回明确错误，由现有侧车机制降级。

## 功能需求
- **FR-1 TIFF**：在经典 little/big endian TIFF 的第一个 IFD 中写入或替换 Tag 700（XMLPacket，类型 UNDEFINED/BYTE），保留现有其它目录项、像素数据偏移和下一 IFD 指针；打开时读取第一个 IFD 的 Tag 700。
- **FR-2 GIF**：写入标准 `XMP DataXMP` 应用扩展，XMP 中包含现有 `pixelforge:protected` 标记；打开时扫描应用扩展并恢复。保留其它图形控制、图像帧和扩展字节。
- **FR-3 APNG**：识别含 `acTL` 的 PNG 为 APNG，复用 `PixelForgeProtected` tEXt 的写入与提取；不修改 `acTL/fcTL/fdAT` 和帧数据。
- **FR-4 统一探测**：`metadata::embed/extract` 支持 `Tiff/Gif/Apng`；打开流程按实际格式调用，损坏时沿用“警告并尝试侧车”的既有路径。
- **FR-5 安全边界**：解析 IFD/chunk/sub-block 时检查偏移、长度、整数溢出和 64 KiB 上限；重复保护标记视为损坏，不得导致 panic 或大内存分配。
- **FR-6 兼容与降级**：无标记返回 None；普通 PNG 仍识别为 PNG；APNG 可正常解码首帧；无法内嵌的变体保持侧车可用，不把“不支持”误报为图片损坏。

## 非功能需求
- 新增公开函数和关键复杂逻辑提供中文注释。
- 不引入网络、SQLite 或跨能力层依赖；优先复用现有 XMP/JSON/CRC 函数。
- 测试覆盖两种 TIFF 字节序、GIF 扩展、APNG chunk、损坏/截断输入和打开恢复。
- 全量 Rust 测试、前端既有测试、构建和架构守卫通过。

## 验收标准

### AC-1: TIFF Tag 700 往返
- **类型**：`rule`
- **Given**：小端和大端经典 TIFF 测试字节，以及含/不含下一 IFD 的样本。
- **When**：写入保护标记并重新提取、用 image 解码。
- **Then**：Tag 700 可恢复同一信封，像素可解码，原有其它 IFD 项与下一 IFD 指针保留；截断/非法偏移返回错误而非 panic。
- **证据**：`pf-codec` 单元测试与 `pf-ipc` 打开恢复测试。

### AC-2: GIF XMP 应用扩展往返
- **类型**：`rule`
- **Given**：含全局色表和图形控制扩展的 GIF。
- **When**：插入 XMP 应用扩展并重新扫描/解码。
- **Then**：保护区域恢复，GIF 首帧可解码，其它帧和扩展不被删除；重复标记被识别为异常。
- **证据**：GIF 容器级测试。

### AC-3: APNG tEXt 往返与识别
- **类型**：`rule`
- **Given**：带 `acTL/fcTL/fdAT` 的 APNG 测试字节。
- **When**：写入 tEXt 并重新打开/提取。
- **Then**：格式识别为 APNG，保护恢复，动画 chunk 顺序与字节内容保持，首帧可解码。
- **证据**：APNG chunk 断言及解码测试。

### AC-4: 统一打开与降级行为不回归
- **类型**：`rule`
- **Given**：三种带标记文件、损坏标记文件和无标记文件。
- **When**：经过现有 `open_path` 探测。
- **Then**：有效标记恢复来源为 embedded，损坏产生警告并尝试侧车，无标记仍显示人工复核；原有 PNG/JPEG/WebP/BMP 行为不变。
- **证据**：IPC 回归测试与全量工作区测试。

## 非目标
- 不开放 TIFF/GIF 导出按钮，不实现 APNG/GIF 多帧编码、帧延迟保留或 MP4。
- 不处理 EXIF、ICC、XMP 的完整解析与保留。
- 不实现 BigTIFF 原生写入、PSD/AVIF/HEIC/JXL 等其它格式。
