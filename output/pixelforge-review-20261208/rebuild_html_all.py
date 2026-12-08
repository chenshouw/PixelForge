# -*- coding: utf-8 -*-
"""复用 SDD 的 Markdown→HTML 构建器，重建 PRD/SDD/Plan 三份 HTML。"""
import io, os, re

ROOT = r"D:\图匠 PixelForge\output"
TPL = ROOT + r"\pixelforge-sdd-20261208\working\build_html.py"
SRC = io.open(TPL, encoding="utf-8").read()

CONFIGS = [
    {
        "base": ROOT + r"\pixelforge-prd-20261208",
        "skip": "图匠 PixelForge 产品需求文档",
        "title": "图匠 PixelForge 产品需求文档",
        "category": "产品需求文档 · PRD",
        "cover_title": "图匠 PixelForge<br>产品需求文档",
        "subtitle": "面向技术内容创作者的本地优先图片处理工作台",
        "meta": "上游文档：无（产品定义起点）<br>产品形态：跨平台桌面应用（Windows / macOS / Linux）<br>目标版本：v1.0<br>文档状态：评审修订稿 v0.6<br>日期：2026 年 12 月 8 日",
        "first": "1. 产品概述",
        "outfile": "formatted-图匠PixelForge-PRD.html",
        "footer": "本需求文档与详细设计说明书配套使用，后续变更以修订记录为准。",
    },
    {
        "base": ROOT + r"\pixelforge-sdd-20261208",
        "skip": "图匠 PixelForge 详细设计说明书",
        "title": "图匠 PixelForge 详细设计说明书",
        "category": "详细设计说明书 · SDD",
        "cover_title": "图匠 PixelForge<br>详细设计说明书",
        "subtitle": "软件结构、技术方案与可行性分析",
        "meta": "上游文档：图匠 PixelForge 产品需求文档 v0.6<br>产品形态：跨平台桌面应用（Windows / macOS / Linux）<br>目标版本：v1.0<br>文档状态：评审修订稿 v1.3<br>日期：2026 年 12 月 8 日",
        "first": "1. 引言",
        "outfile": "formatted-图匠PixelForge-SDD.html",
        "footer": "本说明书与产品需求文档配套使用，后续变更以修订记录为准。",
    },
    {
        "base": ROOT + r"\pixelforge-plan-20261208",
        "skip": "图匠 PixelForge 开发任务清单与排期表",
        "title": "图匠 PixelForge 开发任务清单与排期表",
        "category": "项目计划 · 任务清单与排期",
        "cover_title": "图匠 PixelForge<br>开发任务清单与排期表",
        "subtitle": "基于详细设计说明书 v1.3 的任务拆解与排期",
        "meta": "上游文档：图匠 PixelForge 详细设计说明书 v1.3<br>产品形态：跨平台桌面应用（Windows / macOS / Linux）<br>目标版本：v1.0<br>文档状态：评审修订稿 v0.2<br>日期：2026 年 12 月 8 日",
        "first": "1. 编制说明",
        "outfile": "formatted-图匠PixelForge-Plan.html",
        "footer": "本计划与详细设计说明书配套使用，后续变更以修订记录为准。",
    },
]


def rep(s, old, new):
    if s.count(old) != 1:
        raise RuntimeError("模板替换失败，命中 %d 次：%r" % (s.count(old), old[:80]))
    return s.replace(old, new, 1)


for cfg in CONFIGS:
    s = SRC
    s = re.sub(r'^BASE = r".*?"$', lambda m: 'BASE = r"%s"' % cfg["base"], s, count=1, flags=re.M)
    s = rep(s, 'title.startswith("图匠 PixelForge 详细设计说明书")',
            'title.startswith("%s")' % cfg["skip"])
    s = re.sub(r"<title>.*?</title>", lambda m: "<title>%s</title>" % cfg["title"], s, count=1)
    s = re.sub(r'<p class="cover-category">.*?</p>',
               lambda m: '<p class="cover-category">%s</p>' % cfg["category"], s, count=1)
    s = re.sub(r'<p class="cover-title">.*?</p>',
               lambda m: '<p class="cover-title">%s</p>' % cfg["cover_title"], s, count=1, flags=re.S)
    s = re.sub(r'<p class="cover-subtitle">.*?</p>',
               lambda m: '<p class="cover-subtitle">%s</p>' % cfg["subtitle"], s, count=1)
    s = re.sub(r'<p class="cover-meta">.*?</p>',
               lambda m: '<p class="cover-meta">%s</p>' % cfg["meta"], s, count=1, flags=re.S)
    s = rep(s, 'if title == "1. 引言":', 'if title == "%s":' % cfg["first"])
    s = rep(s, "formatted-图匠PixelForge-SDD.html", cfg["outfile"])
    s = rep(s, "本说明书与产品需求文档配套使用，后续变更以修订记录为准。", cfg["footer"])
    # 忽略 Markdown 分隔线，避免生成无意义的正文段落
    s = rep(s, '    if stripped.startswith("```"):',
            '    if stripped == "---":\n        i += 1\n        continue\n\n    if stripped.startswith("```"):')
    # 目录改为平铺列表，避免嵌套 li 在 DOCX 转换时被合并为单个段落
    s = rep(s,
            'toc_struct = []\n'
            'cur_open = False\n'
            'for level, title, anchor in toc:\n'
            '    if level == 1:\n'
            '        if cur_open:\n'
            '            toc_struct.append("      </ol>")\n'
            '            toc_struct.append("    </li>")\n'
            '            cur_open = False\n'
            '        toc_struct.append(\'    <li><a href="#%s">%s</a>\' % (anchor, html.escape(title)))\n'
            '        cur_open = True\n'
            '    else:\n'
            '        toc_struct.append(\'      <li><a href="#%s">%s</a></li>\' % (anchor, html.escape(title)))\n'
            'if cur_open:\n'
            '    toc_struct.append("      </ol>")\n'
            '    toc_struct.append("    </li>")',
            'toc_struct = []\n'
            'for level, title, anchor in toc:\n'
            '    toc_struct.append(\'    <li><a href="#%s">%s</a></li>\' % (anchor, html.escape(title)))')
    tmp = os.path.join(ROOT, "pixelforge-review-20261208", "_tmp_%s.py" % cfg["outfile"][10:13])
    io.open(tmp, "w", encoding="utf-8").write(s)
    print("BUILD", cfg["outfile"])
    exec(compile(s, tmp, "exec"), {})
    os.remove(tmp)
print("ALL HTML REBUILT")
