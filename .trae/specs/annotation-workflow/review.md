# T-016/T-017 矢量标注与画布编辑闭环 - 独立评审

- [x] CP-R1: 六类渲染、样式安全与真实导出
  - **Type**: `rule`
  - **Covers**: AC-1、TR-1.1、TR-2.1、TR-2.2、TR-5.1
  - **Evidence**: R6 通过：颜色先验证 ASCII hex；六类像素渲染、隐藏层、马赛克优先顺序、真实 PNG 导出和非法样式测试通过。

- [x] CP-R2: 画布创建、选择、移动缩放与 IPC 一致性
  - **Type**: `rule`
  - **Covers**: AC-2、AC-5、TR-3.1、TR-4.1、TR-4.2、TR-6.1、TR-6.2、TR-7.1
  - **Evidence**: R6 通过：空 ID 草稿、工具事件分流、双向箭头、移动缩放、更新删除 DTO 同步及 24 命令/5 事件契约一致。

- [x] CP-R3: 裁剪与跨尺寸几何
  - **Type**: `rule`
  - **Covers**: AC-3、TR-3.2
  - **Evidence**: R6 通过：求交、顶点重映射、连续段 ID、锯齿画笔预算内提前失败及 IPC 超限裁剪不写回均有测试。

- [x] CP-R4: 马赛克不可逆边界与失败原子性
  - **Type**: `rule`
  - **Covers**: AC-4、TR-5.2
  - **Evidence**: R6 通过：确认门禁、保护冲突、写盘失败不提交、成功后移除图层/登记保护、普通标注不重复合成及烘焙后来源/警告同步均有证据。

- [x] CP-U1: 编辑体验与预览/导出一致性
  - **Type**: `rubric`
  - **Covers**: AC-6、TR-2.3、TR-7.2
  - **Scale**: 1-5
  - **Anchors**: 1 = 无法创建/选择/移动或明显错位；3 = 基本可用但预览、手柄、文字排版或反馈有明显缺陷；5 = 六类流程顺畅、边界清晰、常见尺寸下预览与导出一致。
  - **Pass Threshold**: >= 4
  - **Evidence**: R6 评分 4/5：创建草稿/方向、选择移动缩放、文字换行裁剪和量化一致性已修复；未做真实桌面 pointer capture 端到端验证，因此未评 5。

## Review History

### Review R5
- **Result**: `fail`
- **Evidence**: F10-R4 仍有 JS double 与 Rust f32 差异：`y=0.2,height=0.039` 时两端整数右/下边界不同；后端字体 metrics 行高也与前端不一致。
- **修复**: 前端 `layoutNormalizedText` 对矩形及乘加运算显式 `Math.fround`；后端固定 `line_height=font_size*1.25` 并按整数框高截断，补非零 y 双端回归。

### Review R6
- **Result**: `pass`
- **Evidence**: 全新独立只读评审确认 F10-R5 闭环；CP-R1～R4 与 AC-1～AC-5 通过，CP-U1/AC-6 为 4/5，达到阈值；无 actionable finding。
- **Verification**: `cargo test -p pf-annotation` 20 项通过；`npm test` 15 项、build、lint 通过。全工作区最终验证由实现者在提交前重跑并记录于完成文档。
- **Advisory**: ASCII 文字字宽为近似值，复杂字体的换行位置可能有小幅差异；尚未执行 Tauri 桌面真实鼠标/pointer capture 端到端测试。

### Review R4
- **Result**: `fail`
- **Evidence**: F10 主路径已修复，但整数像素映射与前端浮点框高、0.5px 容差仍存在临界差异；CP-R1～R4 通过，CP-U1 为 3/5。
- **Findings**:
  - F10-R4 / actionable / 中：`height=0.0391` 时前端按 39.1px 计算为 0 行，后端映射为 40px 并因 +0.5 容差绘制；需统一量化口径并覆盖非零 y。
- **修复中**: 前端新增 `layoutNormalizedText`，使用与 `PixelRect::from_normalized` 相同的 floor/ceil；后端移除容差并直接按整数框高/行高截断，新增 0.0390/0.0391 成对回归。

### Review R3
- **Result**: `fail`
- **Evidence**: F7、F8 已修复，CP-R1～R4 通过，AC-1～AC-5 有独立证据；CP-U1 仍为 3/5。Rust 84 项测试、前端 15 项测试及构建/检查通过。
- **Findings**:
  - F10 / actionable / medium：前端 `Math.max(1, floor(height/lineHeight))` 在框高不足一行时仍显示被裁切的首行，后端因首行无法完整放入而不绘制；最小 0.02 归一化拖框可复现。
- **Gaps**: 未执行 Tauri 桌面真实点击或 pointer capture 实测，AC-6 不得给 5。

### Review R2
- **Result**: `fail`
- **Evidence**: F1-F5 已通过复审；AC-1、AC-2、AC-4、AC-5 通过，AC-3 几何正确但资源上限实现需加固，CP-U1 为 3/5。Rust 全量测试/check、前端 14 项测试/build/lint、架构守卫均通过。
- **Findings**:
  - F7 / actionable / 中：箭头创建草稿固定使用左下→右上默认端点，反向拖动时预览与最终结果不同。
  - F8 / actionable / 中：画笔裁剪先收集全部连续段、最后才检查 500 上限；合法 20,000 点轨迹可能在报错前产生大量分段和图层克隆。
  - F9 / advisory / 低：前端按整行截断，后端可能绘制被底边裁剪的下一行顶部，特定框高下末行不同。
- **Gaps**: 未执行 Tauri 桌面真实点击、pointer capture 或视觉实测；未注入马赛克+侧车写入失败组合。

### Review R1
- **Result**: `fail`
- **Evidence**: 独立只读审查；`cargo test --workspace` 80 项通过、`cargo check --workspace --all-targets` 通过、前端 13 项测试/build/lint/架构守卫通过。上述通过项不抵消可操作正确性问题。
- **Findings**:
  - F1 / actionable / 高：`style.rs` 对非 ASCII 十六进制颜色按字节切片，可能 panic。
  - F2 / actionable / 中高：`ImageCanvas` 的空 ID 草稿未进入 `LayerOverlay` 显示集合；创建/区域工具的事件命中需修正。
  - F3 / actionable / 中：导出先烘焙所有马赛克再画普通图层，未保持统一 z-order。
  - F4 / actionable / 中：前端文字不换行、不裁剪，基线/行高与后端不一致。
  - F5 / actionable / 低：烘焙后保留旧保护来源/警告；SDD 新参数仍写 camelCase，`commands.rs` 头注释仍写 22 条。
  - F6 / advisory / 低：画笔跨多个裁剪框连续段时，拆分后的图层总数应受 `MAX_LAYERS` 限制。
- **Gaps**: 未执行 Tauri 桌面真实点击、pointer capture 或视觉实测；未注入马赛克+侧车故障组合。
