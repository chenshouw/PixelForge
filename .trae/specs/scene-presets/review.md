# T-019 四种场景预设真实渲染 - 独立评审

## Review R1

- **Result**: `fail`
- **Findings**:
  - I-01 / high：归一化往返后 floor/ceil 可能丢失旧像素边界，导致保护漏盖；需按整数像素保守映射。
  - I-02 / high：预设扩展画布后，文字/线宽/马赛克按新图高度换算，外观变化且浅文字框可能零行；需保存缩放上下文或等效补偿。
  - I-03 / medium：底部水印框高度不足一行时可能成功但零绘制。
  - I-04 / medium：`Option<Option<T>>` 语义缺失导致显式 null 被接受；`##RRGGBB` 被错误接受。
  - I-05 / medium：前端缺少独立留白/圆角/阴影/边框宽度控件。
  - Advisory：公共 `compose` 应复核布局预算；双 HashMap 极端写失败可形成半提交。
- **Evidence**: 独立静态复算与代码审查；AC-1/3/4/5 fail，AC-2 pass，AC-6 3/5。

## Review R2

- **Result**: `fail`（根据独立复核发现的 R2-01～R2-05 修复）
- 已确认有效的修复：水印完整行盒、显式 null/颜色校验、独立几何控件、2850×1600 大尺寸保护回归。
- 新发现：
  - R2-01 / high：保护标签仍有归一化往返，31×31 小图原点会从 3 退回 2 并侵入留白。
  - R2-02 / high：导出马赛克烘焙仍按新图高度计算块大小，与预览参考高度不一致。
  - R2-03 / medium：旧图层 `style_reference_height=None` 在首次预设时未固化，字号/线宽会随新图高度变化。
  - R2-04 / medium：前端总发送绝对值，导致 `strength` 被覆盖而失效。
  - R2-05 / medium：圆角无抗锯齿、阴影分层明显，AC-6 仅 3/5。

## Review R3

- **Result**: `fail`
- CP-1 fail：R3-01 / low，透明背景被直接写入，alpha 与 source-over 契约不一致。
- CP-2 fail：R3-02 / medium，打开时要求 `rect` 与 `pixel_bounds` 精确相等，普通打码的保守量化边界被误丢弃并产生警告。
- CP-2 fail：R3-03 / medium，前端马赛克未取整/钳制 100，极端参考高度下预览与导出不一致。
- CP-4 fail：R3-04 / low，完成记录测试总数过期。
- CP-3 pass：水印、非法参数和失败原子性通过。
- CP-5 pass：4/5；四模板可区分、边缘和阴影达到阈值，未做桌面实测不给 5。
- 验证：Rust 108 项、前端 19 项及 build/lint/check/架构守卫通过；评审员生成真实样本并查看。

## Review R4

- **Result**: `fail`
- R4-01 / medium：普通标注和水印混合器仍强制输出 alpha=255，透明预设上的半透明颜色错误。
- R4-02 / low：保护边界精确分支的 `1e-6` 容差可接受同步微调的 rect，存在整数边缘漏保护风险。
- R3-03、R3-04 确认已修复；CP-4 pass，CP-5 维持 4/5。

## Review Checkpoints（R5 最终）

- [x] CP-1 / `rule` / 覆盖 AC-1、AC-2、TR-1.1～1.2、TR-3.1：`pass`；四模板真实合成、参数/资源边界、source-over 和失败原子性通过。
- [x] CP-2 / `rule` / 覆盖 AC-3、TR-2.1～2.2、TR-3.2：`pass`；六类图层、顶点、保护整数边界、裁剪/导出/重开和参考高度一致，ULP 篡改回退有效。
- [x] CP-3 / `rule` / 覆盖 AC-4、TR-3.1～3.2：`pass`；水印、颜色/null/未知字段/缺字校验、alpha 混合和失败不提交通过。
- [x] CP-4 / `rule` / 覆盖 AC-5、TR-4.1～4.2、TR-5.1～5.2：`pass`；snake_case、强度/覆盖、状态同步、提示、全量检查与文档计数一致。
- [x] CP-5 / `rubric` / 覆盖 AC-6、TR-1.3、TR-5.3：`pass`，**4/5**；四模板可区分、内容无拉伸/裁切、圆角阴影协调；桌面真实点击未执行，不给 5。

## Review R5

- **Result**: `pass`
- **Evidence**: 全新上下文只读复审；CP-1～CP-4 均为 pass，CP-5=4/5；无 actionable finding。
- **Verification**: `cargo test --workspace` 110 passed、0 failed；`cargo check --workspace --all-targets`、前端 20/20、build、lint、架构守卫均通过。
- **Visual Evidence**: 评审员查看 `target/r5-samples/` 四张真实样本，未发现明显拉伸、裁切或遮挡。
- **Remaining Gap**: R5 时桌面真实点击/导出走查未完成，不据此给 AC-6=5；该缺口已于 2026-12-10 补齐四种模板主链路（打开→预设→预览→PNG 导出→重新打开），其中 chat 另测强度与水印，详见完成记录。标注/保护交互仍未做桌面全量走查。
- **Follow-up（2026-12-10）**: `blog/readme/ppt` 桌面走查通过，尺寸分别为 1104×744、1006×646、1146×786，导出后均可重新打开。走查发现并修复前端 blog 边框默认显示值 1→2，补充四模板默认值断言；该修复不影响后端默认渲染。
