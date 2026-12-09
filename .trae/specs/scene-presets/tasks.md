# T-019 四种场景预设真实渲染 - 实施计划

## Task 1: 预设模型、尺寸计算与像素合成
- **Status**: `pending`
- **Priority**: high
- **Depends On**: None
- **Description**:
  - 定义 `ScenePresetId`、规范化 `PresetOptions` 和四套默认参数；解析 padding/radius/shadow/border/background/watermark 等字段并校验。
  - 实现输出尺寸与内容区域计算，复用单边 16384、总像素 1 亿上限；处理极小图和边框大于留白的情况。
  - 在 `pf-image` 或独立合适模块实现背景、阴影、圆角、原图合成和边框；保持原图比例和全部像素，不拉伸。
  - 输出新的 `PixelImage`，调用方传入原图不被修改。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-6
- **Test Requirements**:
  - `rule` TR-1.1: 四模板在同一纹理图上产生可区分尺寸/背景/边框，原图内容区像素与输入一致（除圆角/边框覆盖边缘的既定区域外），隐藏/透明边缘有明确合成规则。
  - `rule` TR-1.2: 横图、竖图、1×1 图尺寸合法；超大 padding/非法颜色/非有限数值/未知位置被拒绝且无巨量分配。
  - `rubric` TR-1.3: 四模板辨识度和视觉协调性；scale 1-5；1=无差异或破坏内容，3=基本可用但粗糙，5=风格清晰协调；阈值 >=4；证据为导出样本与独立审查。

## Task 2: 标注与保护区域映射
- **Status**: `pending`
- **Priority**: high
- **Depends On**: Task 1
- **Description**:
  - 实现旧图像归一化矩形/顶点到新画布内容矩形的仿射映射：`new = content_origin + old * content_size`，再除以新尺寸。
  - 复用现有图层几何规范化和顶点校验；保护标签只更新坐标，保留版本和应用版本。
  - 确保新内容矩形外的留白不会被旧标签覆盖，浮点边界钳制到 0..=1。
- **Acceptance Criteria Addressed**: AC-3
- **Test Requirements**:
  - `rule` TR-2.1: 矩形、箭头、画笔和保护标签映射后的中心/端点与内容区域一致，尺寸比例正确且全部有效。
  - `rule` TR-2.2: 非对称留白和不同输出尺寸下，旧保护区域的整数像素覆盖仍包含原打码内容；新留白与旧保护区不相交。

## Task 3: apply_preset IPC、水印与失败原子性
- **Status**: `pending`
- **Priority**: high
- **Depends On**: Task 1、Task 2
- **Description**:
  - 为 `apply_preset` 增加可选 `options: Option<JsonValue>`，保持只传 `preset_id` 的旧调用兼容；未知字段采用明确策略并记录规范化参数。
  - 在编辑锁内读取文档和工作图像，先完成参数/尺寸/字体/渲染及坐标映射，再统一提交图像、尺寸、图层和保护标签。
  - 水印复用 `pf-annotation` 的字体能力；若 crate 依赖方向不合适，则把通用文字栅格化下沉到允许的共享模块并同步架构守卫，禁止循环依赖。
  - Operation 记录模板、规范化参数、输出尺寸和 content_rect；OperationResult 返回最新 layers/protection。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3、AC-4、AC-5
- **Test Requirements**:
  - `rule` TR-3.1: 四模板经服务层成功，DTO 尺寸/图层/保护与存储一致；未知 ID、非法选项、空/超长水印、缺字和超限参数返回错误。
  - `rule` TR-3.2: 渲染失败时图像、width/height、layers、protection_tags 和 operations 均不改变；成功后继续裁剪/导出/重叠打码保护判定不回归。
  - `rule` TR-3.3: 24 条命令与 5 类事件契约不变，新增 options 参数使用 snake_case，架构守卫通过。

## Task 4: 前端预设控件、参数测试与状态同步
- **Status**: `pending`
- **Priority**: high
- **Depends On**: Task 3
- **Description**:
  - `useImageDoc.preset(presetId, options?)` 传递 options，并通过统一 operation 同步尺寸、图层、保护和刷新预览。
  - 编辑器增加四模板选择、留白/圆角/阴影/边框颜色与宽度、水印开关/文本/位置控件；使用明确的默认值和输入范围。
  - 增加重复套用/不可撤销提示和成功/失败消息；保留现有“不提供自定义预设库”的边界。
  - 抽取参数构造/校验纯函数并补 Vitest，避免把非法数值直接发给后端。
- **Acceptance Criteria Addressed**: AC-4、AC-5、AC-6
- **Test Requirements**:
  - `rule` TR-4.1: 参数构造测试覆盖四模板默认值、水印关闭/开启、非法空文本/数值范围；请求字段为 snake_case，成功后调用统一状态同步。
  - `rule` TR-4.2: `npm test`、build、lint 通过；失败路径不清理旧图层/预览，重复套用提示在界面可见。

## Task 5: 全量验证、文档和独立评审
- **Status**: `pending`
- **Priority**: high
- **Depends On**: Task 4
- **Description**:
  - 运行 `cargo test --workspace`、`cargo check --workspace --all-targets`、`npm test`、`npm run build`、`npm run lint`、`python scripts/check_arch.py`。
  - 更新开发计划和完成记录，列出四模板参数、尺寸/坐标规则、水印字体限制、重复套用边界和真实桌面验证情况。
  - 独立只读评审至 PASS；主要功能通过后按用户规则提交。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3、AC-4、AC-5、AC-6
- **Test Requirements**:
  - `rule` TR-5.1: 所有自动化检查通过；环境限制和未执行的桌面验证明确记录。
  - `rule` TR-5.2: 文档不宣称自定义预设库、设备素材、撤销或 OCR 已完成；测试数与最终代码一致。
  - `rubric` TR-5.3: 预设视觉质量达到 AC-6 阈值；独立评审给分并说明证据。
