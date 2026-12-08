# 图匠 PixelForge 单图真实处理闭环 - 实施计划

## Task 1: 真实解码、编码与原子输出
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test -p pf-codec -p pf-core`：13 项测试及 doc-test 全部通过。
  - 覆盖 PNG/JPEG/WebP 往返、非法字节、源文件覆盖拦截和 `.tmp` 清理。
- **Priority**: high
- **Depends On**: None
- **Description**:
  - 为 `pf-codec` 接入 `image` 快速通道，提供从路径/字节解码和编码能力。
  - 保留扩展格式的明确错误，不把仅有文件头探测误认为完整解码。
  - 实现质量参数、JPEG 透明铺底和临时文件原子写入。
- **Acceptance Criteria Addressed**: AC-1、AC-3
- **Test Requirements**:
  - `rule` TR-1.1: PNG/JPEG 生成后可解码，尺寸和格式断言通过。
  - `rule` TR-1.2: 非法字节返回 `InvalidInput`/`UnsupportedFormat`，不产生输出文件。
  - `rule` TR-1.3: 导出不覆盖源路径，临时文件在成功或失败后清理。

## Task 2: 像素变换与不可逆打码
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test -p pf-image`：4 项测试全部通过。
  - 覆盖真实裁剪/缩放、缩放算法校验、纯色与马赛克区域内外像素不变量。
- **Notes**: 保护标记的重叠拦截复用 `pf-annotation::assert_unprotected`，将在 Task 3 集成测试中验证。
- **Priority**: high
- **Depends On**: Task 1
- **Description**:
  - 在 `pf-image` 实现真实裁剪、缩放、马赛克和纯色覆盖。
  - 复用归一化矩形映射，处理边界、最小块和区域外像素不变量。
- **Acceptance Criteria Addressed**: AC-2
- **Test Requirements**:
  - `rule` TR-2.1: 裁剪/缩放后的尺寸和代表性像素符合预期。
  - `rule` TR-2.2: 两种打码均改变目标区域且不修改区域外像素；无效区域被拒绝。
  - `rule` TR-2.3: 重复处理保护区域返回 `ProtectionViolation`。

## Task 3: IPC 工作副本与导出闭环
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test -p pf-ipc`：9 项测试通过，含打开→预览→打码→保护拦截→缩放→PNG/JPEG/WebP 导出→重新解码。
  - 新增 `OperationResultDto.width/height`，导出返回真实路径；已有文件默认不覆盖，源文件始终受保护。
  - 裁剪时对保护矩形求交并重映射，`pf-annotation` 新增回归测试。
- **Priority**: high
- **Depends On**: Task 1、Task 2
- **Description**:
  - 在 `AppState` 管理文档对应的内存工作图像，打开时解码，命令后更新。
  - 接通 `render_preview`、`crop_image`、`resize_image`、`apply_mask`、`convert` 和 `clear_metadata`。
  - 扩展现有 `ConvertArgs.options` 的输出路径/质量语义，不新增命令。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3
- **Test Requirements**:
  - `rule` TR-3.1: 通过服务层测试验证打开→处理→预览→导出→重新解码链路。
  - `rule` TR-3.2: 未找到文档返回 `InvalidInput`，源文件保持原字节。
  - `rule` TR-3.3: `cargo check/test` 相关 crate 全部通过。

## Task 4: 画布选区与导出交互
- **Status**: `completed`
- **Completion Evidence**:
  - `npm run build`、`npm run lint` 与 `npm run check:arch` 通过。
  - 画布显示后端真实预览，支持指针拖框、反向拖动规范化和处理后刷新；编辑器/转换视图均接入真实导出。
  - 未完成的 OCR、预设与矢量合成在界面明确标注，未伪装为已完成。
- **Priority**: medium
- **Depends On**: Task 3
- **Description**:
  - `ImageCanvas` 显示真实预览，支持指针框选并回传归一化区域。
  - 编辑器提供打码样式、格式/质量/输出路径控件、处理后刷新和导出结果展示。
  - 转换视图复用真实转换能力。
- **Acceptance Criteria Addressed**: AC-4
- **Test Requirements**:
  - `rule` TR-4.1: `npm run build`、`npm run lint`、`npm run check:arch` 通过。
  - `rubric` TR-4.2: 交互完整性与状态一致性；1/3/5 锚点同 AC-4；阈值 >=4；证据为组件实现和可用的渲染验证。

## Task 6: 独立审查问题修复
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 4
- **Description**:
  - 修复 Tauri 2 默认 camelCase 参数名与前端 snake_case 不匹配，22 条命令显式声明 `rename_all = "snake_case"`，架构守卫增加数量检查。
  - 增加编辑事务锁，覆盖打开、打码、标注、裁剪、缩放、预设、元数据和转换，防止并发丢失更新；并发打码测试验证两条操作与保护标记均保留。
  - 新增 `PixelRect` 统一 floor/ceil 像素映射，保护判重和裁剪重映射均使用实际像素交集；新增小区域取整重叠回归测试。
  - 缩放限制单边 16384、总像素 1 亿，避免尺寸截断与超大分配；预览在文档/revision 变化及失败时立即撤下旧图。
  - 修复空图层 ID 生成后未写回 DTO 的问题，新增服务层回归测试。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3、AC-4
- **Test Requirements**:
  - `rule` TR-6.1: 上述每项均有代码路径或回归测试；`cargo test --workspace` 43 项测试通过。
  - `rule` TR-6.2: 前端 build/lint 与架构守卫通过。

## Task 5: 全量验证与进度记录
- **Status**: `completed`
- **Completion Evidence**:
  - `cargo test --workspace`：43 项单元测试及全部测试目标通过；`cargo check --workspace --all-targets` 通过。
  - `npm test`：2 项通过；`npm run build`、`npm run lint`、`python scripts/check_arch.py` 通过。
  - 进度文档：`docs/开发计划/2026-12-08-单图处理闭环-进度记录.md`；独立评审：`.trae/specs/single-image-workflow/review.md` R4 PASS。
  - `cargo fmt --check` 因工具链未安装 rustfmt 未执行；目录不是 Git 仓库，无法提交版本控制。
- **Priority**: high
- **Depends On**: Task 4
- **Description**:
  - 运行 Rust 工作区测试、前端构建、架构守卫；处理本轮引入的回归。
  - 在 `docs/开发计划` 记录本轮完成范围、验证证据和未完成边界。
- **Acceptance Criteria Addressed**: AC-1、AC-2、AC-3、AC-4
- **Test Requirements**:
  - `rule` TR-5.1: 所有可执行检查通过，或明确记录受环境阻断的检查及证据。
  - `rule` TR-5.2: 进度文档中的任务编号、完成范围与实际代码一致。
