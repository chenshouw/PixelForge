# -*- coding: utf-8 -*-
import io
p = r"C:\Users\chens\WorkBuddy\spaces\2026_12_08_15-06-54\output\pixelforge-sdd-20261208\working\build_html.py"
s = io.open(p, encoding="utf-8").read()

# 移除"文档信息"处闭合 div 的逻辑（该标题被跳过，导致闭合标签落到文末）
old = """        if title == "执行摘要":
            out.append('<div class="executive-summary">')
        elif title == "文档信息":
            out.append('</div>')
        out.append('<h%d id="%s">%s</h%d>' % (mapped, anchor, inline(title), mapped))"""
new = """        if title == "执行摘要":
            out.append('<div class="executive-summary">')
        out.append('<h%d id="%s">%s</h%d>' % (mapped, anchor, inline(title), mapped))"""
if s.count(old) != 1:
    print("FAILED locate div logic, count=", s.count(old))
    raise SystemExit(1)
s = s.replace(old, new, 1)

# 在执行摘要 h1 之后、下一个 h1（1. 引言）之前闭合 div。
# 做法：在生成"1. 引言"标题前插入 </div>
old2 = """        if title == "执行摘要":
            out.append('<div class="executive-summary">')
        out.append('<h%d id="%s">%s</h%d>' % (mapped, anchor, inline(title), mapped))"""
# 用状态变量：遇到"1. 引言"时先闭合
new2 = """        if title == "1. 引言":
            out.append('</div>')
        if title == "执行摘要":
            out.append('<div class="executive-summary">')
        out.append('<h%d id="%s">%s</h%d>' % (mapped, anchor, inline(title), mapped))"""
if s.count(old2) != 1:
    print("FAILED locate div logic 2, count=", s.count(old2))
    raise SystemExit(1)
s = s.replace(old2, new2, 1)

io.open(p, "w", encoding="utf-8").write(s)
print("PATCH OK")
