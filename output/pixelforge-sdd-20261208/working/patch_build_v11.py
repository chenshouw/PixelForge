# -*- coding: utf-8 -*-
import io
p = r"C:\Users\chens\WorkBuddy\spaces\2026_12_08_15-06-54\output\pixelforge-sdd-20261208\working\build_html.py"
s = io.open(p, encoding="utf-8").read()

# 1) 去掉硬编码 summary 注入，改为直接 out
start = s.find("doc.append('<section role=\"body\" data-page-restart=\"1\">')")
end = s.find("doc.extend(out)", start)
if start < 0 or end < 0:
    print("FAILED locate summary block")
    raise SystemExit(1)
s = s[:start] + "doc.append('<section role=\"body\" data-page-restart=\"1\">')\n" + s[end:]

# 2) 在执行摘要 h1 处插入容器开始，在"文档信息" h1 前闭合容器。
#    通过转换循环识别标题文本，插入 div 包裹标记。
old = """        out.append('<h%d id="%s">%s</h%d>' % (mapped, anchor, inline(title), mapped))
        i += 1
        continue"""
new = """        if title == "执行摘要":
            out.append('<div class="executive-summary">')
        elif title == "文档信息":
            out.append('</div>')
        out.append('<h%d id="%s">%s</h%d>' % (mapped, anchor, inline(title), mapped))
        i += 1
        continue"""
if s.count(old) != 1:
    print("FAILED locate heading emit, count=", s.count(old))
    raise SystemExit(1)
s = s.replace(old, new, 1)

# 3) 目录里加入执行摘要条目（在生成 toc 时特殊处理）
old2 = """        if mapped <= 2:
            toc.append((mapped, title, anchor))"""
new2 = """        if mapped <= 2:
            toc.append((mapped, title, anchor))
        elif title == "执行摘要":
            toc.append((1, title, anchor))"""
if s.count(old2) != 1:
    print("FAILED locate toc emit, count=", s.count(old2))
    raise SystemExit(1)
s = s.replace(old2, new2, 1)

io.open(p, "w", encoding="utf-8").write(s)
print("PATCH OK")
