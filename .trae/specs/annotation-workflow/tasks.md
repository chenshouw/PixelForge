# T-016/T-017 矢量标注与画布编辑闭环 - 实施计划

## Issue I-10: 统一不足一行高度的文字显示
- **Status**: `in_progress`
- **Completion Evidence**:
  - 前端 `maxLines=floor(height/lineHeight)`，零行时不显示；后端普通文字按 `box_y+(index+1)*lineHeight` 判断，不足一行不绘制。
  - 新增 24/25px 边界、文字草稿最小 0.06 高度及后端 20px 浅框零像素测试；`pf-annotation` 18 项通过。
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R3 F10
- **Description**:
  - `layoutText` 在 `boxHeight < lineHeight` 时返回零行；补 `lineHeight-1` 与恰好 `lineHeight` 的边界测试，并确保正常创建文字框具有可见高度。
- **Acceptance Criteria Addressed**: AC-1、AC-6
- **Test Requirements**:
  - `rule` TR-I-10.1: 框高不足一行时前后端均不绘制；恰好完整行高时显示一行；文字创建最小高度符合字号比例。

## Issue I-7: 箭头创建草稿跟随实时端点
- **Status**: `completed`
- **Completion Evidence**:
  - 抽出 `makeDraftLayer`，箭头两个方向均保留原始起终点，画笔保留完整采样；Vitest 新增方向/顶点测试。
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R2 F7
- **Description**:
  - 创建箭头时把 drag.start/current 传入草稿 points，而不是空数组；覆盖反向拖动和最小尺寸。
- **Acceptance Criteria Addressed**: AC-2、AC-6
- **Test Requirements**:
  - `rule` TR-I-7.1: 左上→右下与右下→左上两种草稿端点与指针起终点一致，松手提交不翻转。

## Issue I-8: 画笔裁剪分段超限提前失败
- **Status**: `completed`
- **Completion Evidence**:
  - 扫描线段和生成图层均检查剩余预算；502 次往返的真实锯齿画笔在第 501 段前报错。
  - IPC 超限文档裁剪失败测试通过，图像、layers、尺寸均不写回。
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R2 F8
- **Description**:
  - 在遍历线段和生成图层时执行剩余额度检查，避免先收集全部分段后才报错；补真实锯齿画笔 >500 段测试和 IPC 不写回验证。
- **Acceptance Criteria Addressed**: AC-3、AC-5
- **Test Requirements**:
  - `rule` TR-I-8.1: 超过 MAX_LAYERS 的真实多段画笔在生成第 501 个结果前返回错误；已有图像/文档不被裁剪写回。

## Issue I-9: 统一末行文字可见策略
- **Status**: `completed`
- **Completion Evidence**:
  - 后端仅绘制能完整放入框高的行，与前端 `floor(height/lineHeight)` 截断一致；现有文字边界测试通过。
- **Priority**: low
- **Depends On**: None
- **Discovered By**: Review R2 F9
- **Description**:
  - 前后端都只绘制能完整放入文字框的行，避免一侧显示半行而另一侧整行消失。
- **Acceptance Criteria Addressed**: AC-1、AC-6
- **Test Requirements**:
  - `rule` TR-I-9.1: 框高不足完整下一行时，前后端均不返回/绘制该行；边界高度测试通过。

## Issue I-1: 修复非 ASCII 颜色解析 panic
- **Status**: `completed`
- **Completion Evidence**:
  - 颜色切片前验证长度与 ASCII hex；`aéxxx`、中文颜色回归通过。
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R1 F1
- **Description**:
  - `parse_hex_color` 先验证 ASCII 十六进制，再按字节切片；新增非 ASCII 输入回归测试，确保返回 InvalidInput。
- **Acceptance Criteria Addressed**: AC-1
- **Test Requirements**:
  - `rule` TR-I-1.1: `aéxxx`、多字节字符和超长字符串均被拒绝且不 panic；合法大小写颜色仍通过。

## Issue I-2: 修复创建草稿显示与工具事件命中
- **Status**: `completed`
- **Completion Evidence**:
  - 空 ID 草稿独立加入 SVG 显示集合；非选择工具通过 onBeginTool 直接进入区域/创建流程，不再被图层移动截获；build/lint 通过。真实 pointer capture 仍待桌面实测。
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R1 F2
- **Description**:
  - 让 `previewLayers` 中的空 ID 草稿直接参与显示，而不是被 ID map 过滤；创建/裁剪/打码工具下从已有图层起拖也必须进入对应工具流程。
  - 补组件/纯函数回归或浏览器可执行验证，确保 pointerdown 不被旧图层拦截。
- **Acceptance Criteria Addressed**: AC-2、AC-6
- **Test Requirements**:
  - `rule` TR-I-2.1: 草稿无需服务端 ID 即可渲染；非选择工具不因 `data-layer-id` 提前返回。
  - `rubric` TR-I-2.2: 创建反馈；1/3/5 锚点同 AC-6；阈值 >=4；证据为实现审查和可行的交互验证。

## Issue I-3: 统一导出 z-order 与马赛克烘焙顺序
- **Status**: `completed`
- **Completion Evidence**:
  - 明确马赛克为底图像素层、普通矢量始终在其上；Rust 与 SVG 排序一致，相反 z-order 的红色填充像素回归通过，规格已同步。
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R1 F3
- **Description**:
  - 马赛克覆盖会改变底图，不能简单与普通矢量按同一绘制调用排序而失去“先覆盖像素”的语义；需按 z-order 正确处理普通标注与马赛克的叠放，至少保证普通标注在马赛克下方时不会错误覆盖到马赛克之上。
  - 增加重叠顺序像素回归。
- **Acceptance Criteria Addressed**: AC-1、AC-4
- **Test Requirements**:
  - `rule` TR-I-3.1: 两种相反 z-order 的重叠样本导出像素符合既定层级，隐藏马赛克不烘焙。

## Issue I-4: 对齐文字预览与导出排版
- **Status**: `completed`
- **Completion Evidence**:
  - 新增 layoutText 逐字符换行、1.25 行高、最大行数裁剪；SVG 使用相同布局并加 clipPath，Vitest 覆盖显式换行/自动换行/超高裁剪。字体真实 advance 与近似字宽仍可能有小幅差异，已明确记录。
- **Priority**: high
- **Depends On**: None
- **Discovered By**: Review R1 F4
- **Description**:
  - 前端按后端相同的字号、1.25 行高、矩形宽度换行、顶部基线和裁剪规则显示文字；长文本不溢出。
- **Acceptance Criteria Addressed**: AC-1、AC-6
- **Test Requirements**:
  - `rule` TR-I-4.1: 换行计算纯函数覆盖显式换行、自动换行和超高截断；组件使用相同结果并裁剪。
  - `rubric` TR-I-4.2: 预览/导出一致性；scale 1-5；阈值 >=4；证据为排版测试与独立审查。

## Issue I-5: 同步保护状态、SDD 参数命名与命令注释
- **Status**: `completed`
- **Completion Evidence**:
  - 烘焙后按实际 embed/sidecar 策略设置来源并清除旧探测警告；SDD 新参数改为 snake_case，commands 头注释更新为 24 条。
- **Priority**: medium
- **Depends On**: None
- **Discovered By**: Review R1 F5
- **Description**:
  - 成功烘焙后按本次实际内嵌/侧车策略返回保护来源和明确提示，不保留“未检测到标记”的旧警告；SDD 新参数使用 snake_case；更新 commands.rs 头注释为 24 条。
- **Acceptance Criteria Addressed**: AC-4、AC-5
- **Test Requirements**:
  - `rule` TR-I-5.1: 烘焙导出后 DTO 标签/来源/警告一致；文档、源码注释和守卫均为 24 条命令且参数 snake_case。

## Issue I-6: 限制裁剪拆分后的图层总数
- **Status**: `completed`
- **Completion Evidence**:
  - 裁剪重映射结束执行 MAX_LAYERS 检查；501 图层输入返回“超过上限”，且 IPC 在写回图像前调用，避免部分提交。
- **Priority**: medium
- **Depends On**: None
- **Discovered By**: Review R1 F6
- **Description**:
  - 画笔多段拆分后执行 MAX_LAYERS 上限检查，避免一次裁剪生成超量文档对象。
- **Acceptance Criteria Addressed**: AC-3、AC-5
- **Test Requirements**:
  - `rule` TR-I-6.1: 构造接近上限的多段裁剪输入，超过上限返回明确错误且不写回裁剪结果。

## Task 1: 图层数据兼容、样式校验与默认几何
- **Status**: `completed`
- **Completion Evidence**:
  - `NormalizedPoint` 与 `Layer.points` 使用 serde default，旧 JSON 可读取；DTO 同步可选顶点。
  - 六类样式规范化、颜色/数值/文本/顶点/图层数量校验完成；新增 z_order 由服务端分配并检查溢出。
  - `cargo test -p pf-annotation -p pf-core`：20 项通过（含既有保护测试）。
- **Priority**: high
- **Depends On**: None
- **Description**:
  - 在 `pf-core`/IPC DTO 增加可选归一化顶点 `points`，`serde(default)` 兼容旧图层与旧测试数据。
  - 在 `pf-annotation` 实现六类样式的解析、默认值和边界：颜色、线宽、填充、字号、文字、序号、马赛克块大小。
  - 限制图层数量、文字长度、画笔顶点数和非有限/越界坐标；为缺少顶点的旧箭头/画笔生成默认几何。
  - 新增图层由服务端在编辑锁内分配递增 `z_order`，校验 ID、类型、可见性和矩形。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-5
- **Test Requirements**:
  - `rule` TR-1.1: 旧 JSON/DTO 缺少 `points` 可反序列化；六类合法样式规范化后可往返，非法颜色、非有限矩形、超长文字、越界顶点被拒绝。
  - `rule` TR-1.2: 新增两个图层得到不同且递增的 z_order，空 ID 会生成 UUID；未知类型和非法 ID 返回明确错误。

## Task 2: 后端六类矢量与马赛克渲染
- **Status**: `completed`
- **Completion Evidence**:
  - 六类图层真实 RGBA 栅格化、按 z_order/可见性合成、1000px 参考高度等比样式、边界裁剪完成。
  - 文字/序号使用 ab_glyph，支持 PIXELFORGE_FONT_PATH 与 Windows/macOS/Linux 常见中文字体回退；缺字形明确报错。
  - 形状/隐藏层/极小画布/文字测试通过；本机系统字体实际渲染通过。
  - 视觉评分待独立审查；未进行多平台字体一致性验证。
- **Priority**: high
- **Depends On**: Task 1
- **Description**:
  - 在 `pf-annotation` 增加渲染模块和 `render_layers` 入口，按 z_order 合成可见图层，隐藏层跳过。
  - 实现矩形、箭头、序号、画笔、文字和马赛克；线宽/字号/头部/块大小按图像尺寸等比换算并做最小像素与边界裁剪。
  - 文字采用可获得的离线字体方案，支持中文系统字体回退；找不到字体或文字栅格化失败时返回明确错误，不静默丢字。
  - 渲染只修改调用方传入的图像，不读写文件、不依赖浏览器；评估并记录字体来源/许可证或系统字体限制。
- **Acceptance Criteria Addressed**: AC-1、AC-6
- **Test Requirements**:
  - `rule` TR-2.1: 每类图层在固定小图上的目标区域产生可观测像素变化，隐藏层和图层外像素不变；箭头/画笔顶点与文字边界不导致 panic。
  - `rule` TR-2.2: 超长线宽、大量顶点、空文字、越界裁剪和极小画布均有测试；渲染前后输入图像所有权/副本语义明确。
  - `rubric` TR-2.3: 图形可辨识性与比例一致性；scale 1-5；1=无法区分类型，3=基本可辨识但比例/排版明显异常，5=六类清晰且随尺寸协调；阈值 >=4；证据为像素测试、导出样本和独立审查。

## Task 3: 选择几何、移动缩放与裁剪重映射
- **Status**: `completed`
- **Completion Evidence**:
  - Rust 移动/缩放/顶点同步、线段裁剪、画笔连续段拆分与新 ID 完成；前端八向手柄几何和命中测试完成。
  - 矩形相交、完全裁剪、箭头跨框、画笔多段与 ID 唯一测试通过；IPC 小图整数像素边界回归通过。
  - 前端 `annotation.test.ts` 5 项通过。
- **Priority**: high
- **Depends On**: Task 1
- **Description**:
  - 在 `pf-annotation` 实现归一化几何工具：整体移动、手柄缩放、顶点同步、边界钳制、命中测试所需的包围几何，以及从顶点重建合法矩形。
  - 实现裁剪后的普通图层求交/重映射；箭头裁剪线段，画笔按可见连续段拆分，完全裁掉者移除；文本/序号/矩形/马赛克使用矩形求交。
  - 缩放保持归一化坐标并重新验证顶点；不改变既有保护区域的整数像素判定口径。
  - 为前端提供同语义的纯 TypeScript 几何函数，避免拖拽结束提交非法矩形。
- **Acceptance Criteria Addressed**: AC-2、AC-3
- **Test Requirements**:
  - `rule` TR-3.1: 移动/缩放后矩形与箭头/画笔顶点同步且始终在 0..=1，最小尺寸有效；反向拖动和角手柄结果正确。
  - `rule` TR-3.2: 部分相交、完全在外、箭头跨裁剪框、画笔多个可见段的裁剪测试通过；缩放后图层仍有效，既有保护标签测试不回归。

## Task 4: 更新/删除 IPC、文档同步与契约扩展
- **Status**: `completed`
- **Completion Evidence**:
  - `update_annotation`、`delete_annotation` 已实现并注册；更新保持 ID/z_order，删除不改像素。
  - OperationResult/Output 返回 layers 与最新保护状态；裁剪重映射图层。
  - SDD、契约、Tauri handler、前端 IPC 和守卫统一为 24 条命令、5 类事件；`check_arch.py` 通过。
  - 新增更新/删除/不存在 ID/裁剪一致性服务测试通过。
- **Priority**: high
- **Depends On**: Task 1、Task 3
- **Description**:
  - 实现 `update_annotation_service/command` 与 `delete_annotation_service/command`，复用编辑事务锁；更新时保持路径中的 ID 不变，拒绝不存在或被替换的 ID。
  - `OperationResultDto` 增加当前 `layers`；新增/更新返回 LayerDto，删除返回包含最新图层、尺寸和保护状态的 OperationResult。
  - 裁剪服务接入图层重映射；打开文档继续返回图层，前端可恢复当前会话状态。
  - 将命令总数从 22 更新为 24，同步 `contracts.rs`、Tauri 注册、`useIpc.ts`、`types/ipc.ts`、SDD 3.5.1、架构守卫及相关说明；事件仍为 5 类。
  - 不启用未完成的 `annotation_sets` 内容哈希/命名方案库，文档明确当前图层仅随内存 ImageDoc 保存，避免夸大持久化范围。
- **Acceptance Criteria Addressed**: AC-2、AC-3、AC-5
- **Test Requirements**:
  - `rule` TR-4.1: 新增→更新→删除及不存在 ID 的服务测试通过；并发更新不丢失其它图层，裁剪后返回的 layers 与存储一致。
  - `rule` TR-4.2: 契约测试、Tauri 注册和架构守卫均识别 24 条命令、5 类事件，所有新参数显式 snake_case。

## Task 5: 导出合成、马赛克确认与失败后状态原子性
- **Status**: `completed`
- **Completion Evidence**:
  - 普通标注在导出副本合成；可见马赛克需 `bake_mosaic=true`，复用保护校验和可配置块大小。
  - 成功写盘后才提交仅含马赛克的工作底图、移除图层和新保护标签；普通标注不会扁平化。
  - 未确认、重叠保护、目录写入失败、成功重开恢复、重复导出不叠加测试通过；既有侧车回滚测试通过。
  - OutputDto 同步最新图层、保护标签/来源/警告。
- **Priority**: high
- **Depends On**: Task 2、Task 4
- **Description**:
  - `convert` 在工作图像副本上处理：先校验可见马赛克与既有保护区域，再生成仅包含马赛克烘焙结果的基础副本，最后合成普通可见图层；隐藏图层不处理。
  - `ConvertOptions` 增加显式马赛克烘焙确认；存在可见马赛克且未确认时返回专用确认错误，不编码、不写文件。
  - 烘焙区域复用 `pf_image::apply_mask`，成功导出后才移除对应图层、追加保护标签和操作历史；新标签参与 PNG/JPEG/WebP 内嵌或侧车策略。
  - 编码失败、保护冲突、输出/侧车写入失败时不得提交工作像素、图层删除或保护状态；成功后的 OutputDto 返回最新文档状态供前端同步。
  - `render_preview` 保持编辑底图能力，画布矢量层负责即时显示；另提供后端合成测试/导出样本，避免拖拽时显示旧合成帧。
- **Acceptance Criteria Addressed**: AC-1、AC-4、AC-5
- **Test Requirements**:
  - `rule` TR-5.1: 六类普通标注导出后可解码且与底图存在差异，隐藏层不出现；马赛克未确认被拒绝，确认成功后图层移除、保护标签增加且重新打开可拦截重叠打码。
  - `rule` TR-5.2: 与既有保护区域重叠、编码失败、侧车失败/回滚时，原工作图像、layers、protection_tags 不变，且无新增半成品；无旧保护但烘焙后产生的新标签仍按格式内嵌/写侧车。

## Task 6: 前端文档状态、工具默认值与几何测试
- **Status**: `completed`
- **Completion Evidence**:
  - Zustand 统一保存 layers/selectedId/工具；打开、新增、更新、删除、裁剪、导出均以 DTO 同步，切换文档清理状态。
  - 六类默认样式、序号递增、文字输入、移动缩放/命中几何完成；Vitest 13 项全部通过（含既有错误/保护测试）。
- **Priority**: high
- **Depends On**: Task 4
- **Description**:
  - `editor` store 增加 layers、selectedLayerId、活动工具及图层增删改/选择动作；打开新文档和 reset 清理旧状态与 docSize。
  - `useImageDoc` 打开时载入 `doc.layers`，新增/更新/删除/裁剪/导出烘焙后与服务端同步；操作失败时不采用乐观服务端状态。
  - 实现六类工具默认样式、序号递增、文字内容、颜色/线宽/可见性等表单状态及确认条件纯函数。
  - 为归一化几何、快捷键/删除保护条件和马赛克确认条件补充 Vitest；不把 IPC 放进组件。
- **Acceptance Criteria Addressed**: AC-2、AC-4、AC-5
- **Test Requirements**:
  - `rule` TR-6.1: Vitest 覆盖图层选择/upsert/删除/reset、移动缩放边界、自动序号和马赛克确认条件；`npm test` 全部通过。
  - `rule` TR-6.2: 打开文档与每次操作后的 layers 来自 DTO，切换文档不残留选中 ID 或旧图层。

## Task 7: 画布直接编辑、图层面板与导出确认交互
- **Status**: `completed`
- **Completion Evidence**:
  - 九种工具状态、SVG 六类预览、创建草稿、选择/移动/八向缩放、画笔采样、属性/可见性/删除、Delete/Escape、马赛克与无保护导出确认已接通。
  - `npm run build`、`npm run lint` 通过；浏览器验证无文档页面正常、无运行时错误、无横向溢出。
  - 未进行 Tauri 桌面真实鼠标/pointer capture 端到端测试，AC-6 由独立评审评分且不自评 5。
- **Priority**: high
- **Depends On**: Task 5、Task 6
- **Description**:
  - 重构 `ImageCanvas` 与 `LayerOverlay`：底图上绘制六类矢量标注、选中框和缩放手柄；支持工具拖框、自由画笔、点击选择、主体移动、角手柄缩放和指针捕获。
  - 坐标基于实际图片内容盒并考虑 CSS/DevicePixelRatio；拖拽中使用本地预览，释放后只提交一次更新，失败恢复服务端状态并显示错误。
  - `LayerPanel` 展示类型/序号/可见性，提供选择、显式删除、颜色、线宽、字号/文字等适用属性；忙碌时禁用冲突操作。
  - 编辑器接入工具条、文字输入、马赛克导出二次确认和最新结果消息；保留原有打码/裁剪/缩放/保护面板行为。
  - 补充响应式布局、键盘 Delete/Escape 的合理处理及“未做真实桌面验证”的准确提示。
- **Acceptance Criteria Addressed**: AC-2、AC-4、AC-6
- **Test Requirements**:
  - `rule` TR-7.1: `npm run build`、`npm run lint` 通过；组件代码不存在直接 IPC 调用，创建/选择/拖拽/删除/确认路径均连接到实际回调。
  - `rubric` TR-7.2: 画布可用性与预览/导出一致性；scale 1-5；1=无法完成核心编辑，3=基本可用但反馈/边界/排版有明显问题，5=六类工具流程顺畅且常见尺寸下准确一致；阈值 >=4；证据为组件实现、可执行的浏览器交互或独立审查，未做桌面实测不得给 5。

## Task 8: 全量回归、开发记录与交付核对
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test --workspace`：87 项单元测试通过；`cargo check --workspace --all-targets` 通过。
  - `npm test`：15 项通过；build、lint、`check_arch.py` 通过。
  - 完成 `docs/开发计划/2026-12-09-T016-T017-标注编辑闭环.md`，记录字体、持久化、桌面实测与非目标边界。
  - 独立评审 R6 PASS，AC-6 4/5；无剩余 actionable finding。
- **Priority**: high
- **Depends On**: Task 7
- **Description**:
  - 运行 `cargo test --workspace`、`cargo check --workspace --all-targets`、`npm test`、`npm run build`、`npm run lint`、`python scripts/check_arch.py`，修复本轮回归。
  - 更新 `docs/开发计划/2026-12-09-T016-T017-标注编辑闭环.md`：完成范围、验证命令与结果、字体策略、持久化边界、未完成项和真实桌面/浏览器验证情况。
  - 核对 SDD/PRD 对“方案复用、局部放大、撤销”的表述，不将本轮未实现能力标为完成；整理待独立审查的改动和证据。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3、AC-4、AC-5、AC-6
- **Test Requirements**:
  - `rule` TR-8.1: 所有自动化检查通过；若 rustfmt、字体或桌面环境受限，记录具体命令、错误和影响，不用推测代替结果。
  - `rule` TR-8.2: 文档与实际命令数、导出行为、马赛克不可逆语义和未完成范围一致，不包含未执行的验证结论。
