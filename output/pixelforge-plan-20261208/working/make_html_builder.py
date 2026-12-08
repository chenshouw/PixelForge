# -*- coding: utf-8 -*-
import io
src_path = r"C:\Users\chens\WorkBuddy\spaces\2026_12_08_15-06-54\output\pixelforge-sdd-20261208\working\build_html.py"
dst_path = r"C:\Users\chens\WorkBuddy\spaces\2026_12_08_15-06-54\output\pixelforge-plan-20261208\working\build_html_plan.py"
src = io.open(src_path, encoding="utf-8").read()

old_base = r"C:\Users\chens\WorkBuddy\spaces\2026_12_08_15-06-54\output\pixelforge-sdd-20261208"
new_base = r"C:\Users\chens\WorkBuddy\spaces\2026_12_08_15-06-54\output\pixelforge-plan-20261208"
src = src.replace(old_base, new_base)
src = src.replace("图匠 PixelForge 详细设计说明书", "图匠 PixelForge 开发任务清单与排期表")
src = src.replace("formatted-图匠PixelForge-SDD.html", "formatted-图匠PixelForge-Plan.html")
src = src.replace('<p class="cover-category">详细设计说明书 · SDD</p>', '<p class="cover-category">项目计划 · 任务清单与排期</p>')
src = src.replace('<p class="cover-subtitle">软件结构、技术方案与可行性分析</p>', '<p class="cover-subtitle">基于详细设计说明书 v1.2 的任务拆解与排期</p>')
src = src.replace('if title == "1. 引言":', 'if title == "1. 编制说明":')

io.open(dst_path, "w", encoding="utf-8").write(src)
print("BUILDER OK, chars:", len(src))
