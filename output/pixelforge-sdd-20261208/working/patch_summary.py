# -*- coding: utf-8 -*-
import io
p = r"C:\Users\chens\WorkBuddy\spaces\2026_12_08_15-06-54\output\pixelforge-sdd-20261208\working\build_html.py"
s = io.open(p, encoding="utf-8").read()

old = "doc.append('<section role=\"body\" data-page-restart=\"1\">')\ndoc.extend(out)"
new = """doc.append('<section role=\"body\" data-page-restart=\"1\">')
summary = [
 '<div class=\"executive-summary\">',
 '<h1 id=\"executive-summary\">执行摘要</h1>',
 '<p class=\"body-p\">本说明书将图匠 PixelForge v1.0 的产品需求转化为可实施的工程方案。系统采用 React 表现层与 Rust 能力层分离的四层架构，以 IPC 为唯一通信边界；后端按九个 crate 划分职责，能力层各模块互不依赖，可直接单元测试。经技术、性能、经济、操作、进度、合规六维评估，方案整体可行，核心风险集中在 AI 模型的跨平台一致性、解码器集成复杂度与模型许可核验三个方面。</p>',
 '<table>',
 '  <thead><tr><th>设计维度</th><th>关键结论</th><th>说明</th></tr></thead>',
 '  <tbody>',
 '    <tr><td>软件结构</td><td>四层架构 + 九 crate</td><td>表现层与能力层解耦，IPC 类型安全</td></tr>',
 '    <tr><td>技术路线</td><td>Tauri + Rust + ONNX</td><td>全栈成熟开源方案，无技术不可行点</td></tr>',
 '    <tr><td>并发模型</td><td>线程池 + 独立推理线程</td><td>批量处理期间界面持续响应</td></tr>',
 '    <tr><td>性能预算</td><td>超分 10 秒内 / 批量 30 秒内</td><td>基准设备测算，满足 PRD 指标</td></tr>',
 '    <tr><td>可行性</td><td>六维整体可行</td><td>许可核验与 AI 预研为前置条件</td></tr>',
 '  </tbody>',
 '</table>',
 '<p class=\"callout\">&nbsp;&nbsp;建议在 M2 阶段并行启动模型预研与解码器多平台验证，对冲关键路径后段风险。</p>',
 '</div>',
]
doc.extend(summary)
doc.extend(out)"""

if s.count(old) != 1:
    print("FAILED to locate insertion point, count=", s.count(old))
    raise SystemExit(1)

s = s.replace(old, new, 1)
style_old = ".callout { border-left: 4px solid var(--color-accent);"
style_new = ".executive-summary { margin-top: var(--spacing-block); }\n.callout { border-left: 4px solid var(--color-accent);"
if s.count(style_old) != 1:
    print("FAILED to locate style point, count=", s.count(style_old))
    raise SystemExit(1)
s = s.replace(style_old, style_new, 1)

io.open(p, "w", encoding="utf-8").write(s)
print("PATCH OK")
