# T-019 四种场景预设真实渲染 - 实施计划

## Task 1: 预设模型、尺寸计算与像素合成
- **Status**: `completed`
- **Completion Evidence**:
  - 四模板默认背景/留白/圆角/阴影/边框、强度与参数校验完成；布局先检查 16384 单边和 1 亿像素上限。
  - 背景、多层阴影、圆角原图和边框真实合成；源像素 1:1 复制。
  - `cargo test -p pf-image`：8 项通过（含 4 项预设测试）。视觉评分待导出样本与独立审查。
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
- **Status**: `completed`
- **Completion Evidence**:
  - `remap_for_canvas_extension` 对矩形、顶点、图层和保护标签执行同一仿射变换，保留 ID/样式/版本。
  - 非对称内容区、箭头端点、保护标签映射与非法内容区测试通过。
  - IPC 验证预设后保护仍可拦截重叠打码。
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
- **Status**: `completed`
- **Completion Evidence**:
  - `apply_preset` 增加可选 options，未知字段拒绝；四模板经真实服务生成并导出 PNG。
  - 水印支持文本/位置/不透明度及深浅背景文字色；非法文本、颜色、数值、位置和缺字路径明确报错。
  - 所有渲染/坐标/DTO 成功后才提交图像和文档；失败时图像、尺寸、layers、tags、operations 不变。
  - `pf-ipc` 30 项测试通过；命令仍为 24 条、事件 5 类。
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
- **Status**: `completed`
- **Completion Evidence**:
  - 新增四模板卡片、强度、背景/边框色、水印开关/文本/位置/透明度及不可撤销提示。
  - `preset(id, options)` 通过统一 operation 同步尺寸、图层、保护并刷新预览。
  - Vitest 新增 3 项预设测试；前端共 18 项通过，build/lint 通过。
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
- **Status**: `completed`
- **Completion Evidence**:
  - R2 修复：保护标签增加可选整数 `pixel_bounds`（随标记持久化并校验），消除小图归一化往返侵入留白；新增 31×31 与 PNG 导出重开回归。
  - 图层缺失的 `style_reference_height` 在首次预设扩展时固化为旧图高度；普通缩放按比例同步；导出马赛克改用共用 `mosaic_block_size`。
  - `strength` 仅缩放未显式覆盖的模板默认值；前端仅提交手动几何覆盖项，并提供恢复联动按钮。
  - 圆角改为 SDF 覆盖率混合，阴影改为连续距离衰减，边框共用圆角 SDF；R3 独立视觉评分 4/5。
  - 2026-12-09 验证：Rust 110 项通过、前端 20 项通过、all-targets check、Vite build、ESLint、架构守卫通过；R3 视觉评分 4/5。
  - 完成记录：`docs/开发计划/2026-12-09-T019-场景预设完成记录.md`；桌面真实点击仍未验证，不据此给 AC-6 满分。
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

## Issue R2-01: 小图保护区域归一化往返侵入新增留白
- **Status**: `completed`
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R2
- **Completion Evidence**: 保护标签增加并持久化 `pixel_bounds`；预设/裁剪直接移动或截取整数边界；打开时校验尺寸和 rect 一致性并可回退。31×31→37×37 与 PNG 导出重开回归通过。
- **Description**:
  - 旧整数边界转归一化后再次 floor/ceil，f32 可能使原点从 3 退回 2。
- **Acceptance Criteria Addressed**: AC-3
- **Test Requirements**:
  - `rule` TR-R2-01.1: 新留白不被旧标签覆盖，原整数像素仍受保护，导出重开不回退。

## Issue R2-02: 导出马赛克块大小使用新图高度
- **Status**: `completed`
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R2
- **Completion Evidence**: 新增 `mosaic_block_size(layer,current_height)`，渲染和 IPC 烘焙共用；参考高度 1000、当前高度 2000 时块大小仍为 16 的测试通过。
- **Description**:
  - 预设扩展后导出按新高度放大 blocks，与画布预览不一致。
- **Acceptance Criteria Addressed**: AC-3、AC-5
- **Test Requirements**:
  - `rule` TR-R2-02.1: 烘焙优先使用 `style_reference_height`，旧图层缺省回退当前高度。

## Issue R2-03: 旧图层参考高度未在首次预设时固化
- **Status**: `completed`
- **Priority**: medium
- **Depends On**: None
- **Discovered By**: Review R2
- **Completion Evidence**: `remap_for_canvas_extension` 对 None 写入旧图高度；普通缩放按比例同步；新增几何与缩放服务测试。
- **Description**:
  - 旧数据没有 `style_reference_height`，预设后会按更高画布重新计算字号/线宽。
- **Acceptance Criteria Addressed**: AC-3、AC-5
- **Test Requirements**:
  - `rule` TR-R2-03.1: 首次预设固化旧高度，已有值不变，普通缩放保持等比行为。

## Issue R2-04: strength 被前端发送的默认绝对值覆盖
- **Status**: `completed`
- **Priority**: medium
- **Depends On**: None
- **Discovered By**: Review R2
- **Completion Evidence**: 后端先应用 strength 再覆盖显式几何；前端只发送手动覆盖项并提供恢复联动；Vitest 与 IPC 参数测试通过。
- **Description**:
  - 四个绝对值总是随请求发送，导致强度滑块实际无效。
- **Acceptance Criteria Addressed**: AC-5
- **Test Requirements**:
  - `rule` TR-R2-04.1: 默认项随 strength 缩放，显式项保持最终值，非法 strength 仍拒绝。

## Issue R2-05: 圆角锯齿和阴影分层明显
- **Status**: `completed`
- **Priority**: medium
- **Depends On**: None
- **Discovered By**: Review R2
- **Completion Evidence**: 圆角/边框采用 SDF 覆盖率，阴影采用连续距离衰减；新增部分覆盖像素测试并重新生成四模板样本。自评 4/5，最终分数由 R3 独立评审给出。
- **Description**:
  - 原圆角为二值取舍，阴影由最多 24 层矩形叠加，边缘粗糙。
- **Acceptance Criteria Addressed**: AC-6
- **Test Requirements**:
  - `rubric` TR-R2-05.1: 边缘平滑、阴影连续、边框与圆角协调；1～5，阈值 >=4；证据为真实样本与独立评审。

## Issue R3-01: 透明背景未正确参与 alpha 合成
- **Status**: `completed`
- **Priority**: low
- **Depends On**: None
- **Discovered By**: Review R3
- **Completion Evidence**: 预设混合改为 standard source-over，输出 alpha 由源/目标共同决定；透明与半透明背景像素回归通过。
- **Description**:
  - 背景先被直接写入，导致 `#00000000` 角像素 alpha 为 0 但其他混合路径可能输出 255。
- **Acceptance Criteria Addressed**: AC-1、AC-2
- **Test Requirements**:
  - `rule` TR-R3-01.1: 透明/半透明背景的角像素 RGBA 保持一致，不出现 alpha 突变。

## Issue R3-02: 普通打码的保守像素边界被误判为无效
- **Status**: `completed`
- **Priority**: medium
- **Depends On**: None
- **Discovered By**: Review R3
- **Completion Evidence**: 打开校验接受“等于 rect 的保守 floor/ceil 量化”或“与 rect 精确换算一致”；31×31 普通打码导出重开后边界保留且无警告。
- **Description**:
  - 原始选区与精确像素除法并不相等，R3 前的严格等值校验会丢弃普通打码的 `pixel_bounds`。
- **Acceptance Criteria Addressed**: AC-3
- **Test Requirements**:
  - `rule` TR-R3-02.1: 普通打码重开保留有效边界；尺寸不符、任意缩小或偏移边界仍回退。

## Issue R3-03: 前端马赛克块大小未取整和钳制
- **Status**: `completed`
- **Priority**: medium
- **Depends On**: None
- **Discovered By**: Review R3
- **Completion Evidence**: 新增前端 `mosaicBlockSize`，与后端一样四舍五入并限制 2..100；Vitest 覆盖参考高度和 100px 上限。
- **Description**:
  - 极端参考高度下 SVG/Canvas 预览块大小可能达到数百至上千像素，而导出最多 100px。
- **Acceptance Criteria Addressed**: AC-3、AC-5
- **Test Requirements**:
  - `rule` TR-R3-03.1: 前端与后端块大小计算一致，极端值不超过 100。

## Issue R3-04: 完成记录测试计数过期
- **Status**: `completed`
- **Priority**: low
- **Depends On**: None
- **Discovered By**: Review R3
- **Completion Evidence**: 最终记录更新为 Rust 108 项、前端 20 项；R3 视觉 4/5 已写入。
- **Description**:
  - 新增回归后未同步完成记录中的测试数量。
- **Acceptance Criteria Addressed**: AC-5
- **Test Requirements**:
  - `rule` TR-R3-04.1: 文档测试数与最终全量输出一致。

## Issue R4-01: 标注与水印混合器强制不透明输出
- **Status**: `completed`
- **Priority**: medium
- **Depends On**: None
- **Discovered By**: Review R4
- **Completion Evidence**: `Painter::blend_pixel` 改为 straight-alpha source-over，保留目标 alpha；新增底层像素与完整半透明矩形渲染回归，透明画布中心得到 `[255,255,255,140]`。
- **Description**:
  - 透明预设上的半透明标注/水印被写成 alpha=255，颜色也按不透明目标近似。
- **Acceptance Criteria Addressed**: AC-1、AC-4
- **Test Requirements**:
  - `rule` TR-R4-01.1: 全透明目标上的半透明图形保留源 alpha，不透明目标上的既有混合结果不回归。

## Issue R4-02: 保护边界精确校验容差过宽
- **Status**: `completed`
- **Priority**: low
- **Depends On**: None
- **Discovered By**: Review R4
- **Completion Evidence**: 抽出 `valid_protection_pixel_bounds`，精确分支要求 `NormalizedRect` 逐值相等，保守分支要求与 floor/ceil 结果完全一致；新增 x=0.099999 篡改拒绝与回退量化测试，真实 PNG 重开回归通过。
- **Description**:
  - `1e-6` 容差可能接受同步微调的 rect，使整数边界漏掉保守量化本应覆盖的左/上像素。
- **Acceptance Criteria Addressed**: AC-3
- **Test Requirements**:
  - `rule` TR-R4-02.1: 合法普通打码和预设边界通过，ULP 级篡改被拒绝并回退到保守量化。
