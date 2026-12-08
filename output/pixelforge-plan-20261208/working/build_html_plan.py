# -*- coding: utf-8 -*-
import io, re, html

BASE = r"C:\Users\chens\WorkBuddy\spaces\2026_12_08_15-06-54\output\pixelforge-plan-20261208"
src = io.open(BASE + r"\stage1\final_draft.md", encoding="utf-8").read()

CSS = """@page { @bottom-center { content: counter(page); } }
@page cover { @bottom-center { content: none; } }
section[role="cover"] { page: cover; }

:root {
  --typography-fontFamily-heading: "微软雅黑", "Microsoft YaHei", sans-serif;
  --typography-fontFamily-body: "微软雅黑", "Microsoft YaHei", sans-serif;
  --typography-fontFamily-code: Consolas, "Source Code Pro", monospace;
  --typography-fontSize-coverTitle: 22pt;
  --typography-fontSize-coverCategory: 14pt;
  --typography-fontSize-h1: 20pt;
  --typography-fontSize-h2: 15pt;
  --typography-fontSize-h3: 13pt;
  --typography-fontSize-body: 12pt;
  --typography-fontSize-small: 9pt;
  --typography-lineHeight-body: 1.6;
  --typography-fontWeight-heading: 700;
  --typography-fontWeight-body: 400;
  --color-primary: #1565C0;
  --color-heading: #1A237E;
  --color-text: #212121;
  --color-muted: #616161;
  --color-border: #E0E0E0;
  --color-surface: #F5F7FA;
  --color-accent: #00897B;
  --fs-h1: var(--typography-fontSize-h1);
  --fs-h2: var(--typography-fontSize-h2);
  --fs-h3: var(--typography-fontSize-h3);
  --fs-body: var(--typography-fontSize-body);
  --fs-small: var(--typography-fontSize-small);
  --fs-cover-title: var(--typography-fontSize-coverTitle);
  --fs-cover-cat: var(--typography-fontSize-coverCategory);
  --ff-heading: var(--typography-fontFamily-heading);
  --ff-body: var(--typography-fontFamily-body);
  --ff-mono: var(--typography-fontFamily-code);
  --lh-body: var(--typography-lineHeight-body);
  --fw-bold: var(--typography-fontWeight-heading);
  --fw-normal: var(--typography-fontWeight-body);
  --spacing-paragraph: 0.75em;
  --spacing-section: 2.2em;
  --spacing-block: 1.2em;
  --page-content-width: 15.6cm;
}

* { box-sizing: border-box; }
body { max-width: var(--page-content-width); margin-left: auto; margin-right: auto; font-family: var(--ff-body); font-size: var(--fs-body); line-height: var(--lh-body); color: var(--color-text); }

.cover-category { font-family: var(--ff-heading); font-size: var(--fs-cover-cat); font-weight: var(--fw-bold); color: var(--color-primary); text-align: center; margin-top: 4em; margin-bottom: 1em; }
.cover-title { font-family: var(--ff-heading); font-size: var(--fs-cover-title); font-weight: var(--fw-bold); color: var(--color-heading); text-align: center; line-height: 1.3; margin-bottom: 0.6em; }
.cover-subtitle { font-family: var(--ff-body); font-size: var(--fs-h2); color: var(--color-muted); text-align: center; margin-bottom: 3em; }
.cover-meta { font-family: var(--ff-body); font-size: var(--fs-body); color: var(--color-muted); text-align: center; line-height: 1.9; }

.doc-toc { margin-top: 1em; }
.toc-title { font-family: var(--ff-heading); font-size: var(--fs-h1); font-weight: var(--fw-bold); color: var(--color-heading); text-align: center; margin-bottom: 1.2em; }
.toc-list, .toc-list ol, .toc-list ul { list-style: none; list-style-type: none; padding-left: 1.2em; }
.toc-list { padding-left: 0; }
.toc-list li { font-family: var(--ff-body); font-size: var(--fs-body); color: var(--color-text); margin-bottom: 0.35em; text-indent: 0; }
.toc-list a { color: var(--color-primary); text-decoration: none; }

h1 { font-family: var(--ff-heading); font-size: var(--fs-h1); font-weight: var(--fw-bold); color: var(--color-primary); margin-top: var(--spacing-section); margin-bottom: var(--spacing-paragraph); line-height: 1.4; }
h2 { font-family: var(--ff-heading); font-size: var(--fs-h2); font-weight: var(--fw-bold); color: var(--color-heading); margin-top: var(--spacing-block); margin-bottom: var(--spacing-paragraph); line-height: 1.4; }
h3 { font-family: var(--ff-heading); font-size: var(--fs-h3); font-weight: var(--fw-bold); color: var(--color-heading); margin-top: var(--spacing-block); margin-bottom: var(--spacing-paragraph); line-height: 1.4; }
.body-p { font-family: var(--ff-body); font-size: var(--fs-body); line-height: var(--lh-body); color: var(--color-text); text-align: justify; text-indent: 2em; margin-bottom: var(--spacing-paragraph); }
.list-item { font-family: var(--ff-body); font-size: var(--fs-body); line-height: var(--lh-body); color: var(--color-text); margin-bottom: 0.4em; }
.executive-summary { margin-top: var(--spacing-block); }
.callout { border-left: 4px solid var(--color-accent); background: var(--color-surface); padding: 0.8em 1em; margin: var(--spacing-block) 0; font-family: var(--ff-body); font-size: var(--fs-body); color: var(--color-text); }

table { width: 100%; border-collapse: collapse; margin: var(--spacing-block) 0; }
th, td { font-family: var(--ff-body); font-size: var(--fs-small); color: var(--color-text); border: 1px solid var(--color-border); padding: 0.5em 0.7em; text-align: left; vertical-align: top; }
th { font-family: var(--ff-heading); font-weight: var(--fw-bold); color: var(--color-heading); background: var(--color-surface); }
code { font-family: var(--ff-mono); font-size: var(--fs-small); }
pre { font-family: var(--ff-mono); font-size: var(--fs-small); background: var(--color-surface); border: 1px solid var(--color-border); padding: 0.8em 1em; margin: var(--spacing-block) 0; line-height: 1.45; white-space: pre-wrap; }
pre code { font-family: var(--ff-mono); font-size: var(--fs-small); }
.lead { font-family: var(--ff-body); font-size: var(--fs-body); line-height: var(--lh-body); color: var(--color-text); text-align: justify; text-indent: 2em; margin-bottom: var(--spacing-paragraph); }
"""

LEADS = {
 "## 1. 引言": "本章说明文档的编写目的、适用范围、参考依据与术语约定，为后续设计内容的阅读建立统一语境。",
 "## 2. 总体设计": "总体设计确立系统的设计原则、外部交互边界、分层架构、运行时模型与技术栈，是后续详细设计的基线。",
 "## 3. 软件结构": "本章给出后端 crate 与前端模块的划分、目录结构、依赖关系与 IPC 接口契约，是开发任务分解的直接依据。",
 "## 4. 核心数据结构": "核心数据结构定义领域对象、规则抽象与持久化表结构，是全系统共享的数据契约。",
 "## 5. 关键算法与流程设计": "本章对解码、打码、修复、超分、动图优化、规则求值与反向压缩等关键算法给出可执行的设计说明。",
 "## 6. 并发与线程模型": "并发模型明确线程池划分、任务状态机、进度上报与取消机制，保证批量处理期间界面持续响应。",
 "## 7. 存储设计": "存储设计规定文件布局、缓存策略与事务边界，确保任务状态可靠且数据不外泄。",
 "## 8. 可行性分析": "可行性分析从技术、性能、经济、操作、进度与合规六个维度评估方案的落地条件并给出综合结论。",
 "## 10. 测试策略": "测试策略定义测试分层、测试集建设与隐私验证方法，作为发布门禁的执行依据。",
}


def inline(text):
    holders = []
    def stash(m):
        holders.append(m.group(1))
        return "\x00%d\x00" % (len(holders) - 1)
    text = re.sub(r"`([^`]+)`", stash, text)
    text = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
    for i, v in enumerate(holders):
        text = text.replace("\x00%d\x00" % i, "<code>%s</code>" % html.escape(v))
    return text


def slug(text, idx):
    return "sec-%d" % idx


lines = src.split("\n")
out = []
toc = []  # (level, text, anchor)
i = 0
heading_counter = 0
paragraph_buf = []

def flush_paragraph():
    if paragraph_buf:
        joined = " ".join(x.strip() for x in paragraph_buf)
        out.append('<p class="body-p">%s</p>' % inline(joined))
        paragraph_buf.clear()

def is_table_sep(line):
    s = line.strip()
    return s.startswith("|") and re.match(r"^\|[\s\-:|]+\|$", s) is not None

while i < len(lines):
    line = lines[i]
    stripped = line.strip()

    if stripped.startswith("```"):
        flush_paragraph()
        i += 1
        code_lines = []
        while i < len(lines) and not lines[i].strip().startswith("```"):
            code_lines.append(lines[i])
            i += 1
        out.append("<pre><code>%s</code></pre>" % html.escape("\n".join(code_lines)))
        i += 1
        continue

    m = re.match(r"^(#{1,6})\s+(.*)$", stripped)
    if m:
        flush_paragraph()
        level = len(m.group(1))
        title = m.group(2).strip()
        if level == 1 and title.startswith("图匠 PixelForge 开发任务清单与排期表"):
            i += 1
            continue
        if level == 2 and title == "文档信息":
            i += 1
            continue
        heading_counter += 1
        anchor = slug(title, heading_counter)
        mapped = level - 1  # ## -> h1, ### -> h2, #### -> h3
        if mapped < 1:
            mapped = 1
        if mapped <= 2:
            toc.append((mapped, title, anchor))
        elif title == "执行摘要":
            toc.append((1, title, anchor))
        # auto lead when next meaningful line is a deeper heading
        nxt = i + 1
        while nxt < len(lines) and not lines[nxt].strip():
            nxt += 1
        if nxt < len(lines):
            nm = re.match(r"^(#{1,6})\s+", lines[nxt].strip())
            if nm and len(nm.group(1)) > level and stripped in LEADS:
                out.append('<p class="lead">%s</p>' % inline(LEADS[stripped]))
        if title == "1. 编制说明":
            out.append('</div>')
        if title == "执行摘要":
            out.append('<div class="executive-summary">')
        out.append('<h%d id="%s">%s</h%d>' % (mapped, anchor, inline(title), mapped))
        i += 1
        continue

    if stripped.startswith("|") and i + 1 < len(lines) and is_table_sep(lines[i + 1]):
        flush_paragraph()
        cells = [c.strip() for c in stripped.strip("|").split("|")]
        out.append("<table>")
        out.append("  <thead><tr>%s</tr></thead>" % "".join("<th>%s</th>" % inline(c) for c in cells))
        out.append("  <tbody>")
        i += 2
        while i < len(lines) and lines[i].strip().startswith("|"):
            row = [c.strip() for c in lines[i].strip().strip("|").split("|")]
            out.append("    <tr>%s</tr>" % "".join("<td>%s</td>" % inline(c) for c in row))
            i += 1
        out.append("  </tbody>")
        out.append("</table>")
        continue

    om = re.match(r"^(\d+)\.\s+(.*)$", stripped)
    um = re.match(r"^-\s+(.*)$", stripped)
    if om or um:
        flush_paragraph()
        ordered = om is not None
        items = []
        while i < len(lines):
            s = lines[i].strip()
            mo = re.match(r"^(\d+)\.\s+(.*)$", s)
            mu = re.match(r"^-\s+(.*)$", s)
            if ordered and mo:
                items.append(mo.group(2))
            elif (not ordered) and mu:
                items.append(mu.group(1))
            else:
                break
            i += 1
        tag = "ol" if ordered else "ul"
        out.append("<%s>" % tag)
        for it in items:
            out.append('  <li class="list-item">%s</li>' % inline(it))
        out.append("</%s>" % tag)
        continue

    if not stripped:
        flush_paragraph()
        i += 1
        continue

    paragraph_buf.append(stripped)
    i += 1

flush_paragraph()

toc_html = []
for level, title, anchor in toc:
    if level == 1:
        toc_html.append('    <li><a href="#%s">%s</a>' % (anchor, html.escape(title)))
    else:
        toc_html.append('      <li><a href="#%s">%s</a></li>' % (anchor, html.escape(title)))
# close nested ol properly by re-rendering with structure
toc_struct = []
cur_open = False
for level, title, anchor in toc:
    if level == 1:
        if cur_open:
            toc_struct.append("      </ol>")
            toc_struct.append("    </li>")
            cur_open = False
        toc_struct.append('    <li><a href="#%s">%s</a>' % (anchor, html.escape(title)))
        cur_open = True
    else:
        toc_struct.append('      <li><a href="#%s">%s</a></li>' % (anchor, html.escape(title)))
if cur_open:
    toc_struct.append("      </ol>")
    toc_struct.append("    </li>")

doc = []
doc.append("<!DOCTYPE html>")
doc.append('<html lang="zh-CN">')
doc.append("<head>")
doc.append('<meta charset="UTF-8">')
doc.append('<meta name="docx-page-size" content="A4">')
doc.append("<title>图匠 PixelForge 开发任务清单与排期表</title>")
doc.append("<style>")
doc.append(CSS)
doc.append("</style>")
doc.append("</head>")
doc.append("<body>")
doc.append('')
doc.append('<section role="cover">')
doc.append('  <p class="cover-category">项目计划 · 任务清单与排期</p>')
doc.append('  <p class="cover-title">图匠 PixelForge<br>详细设计说明书</p>')
doc.append('  <p class="cover-subtitle">基于详细设计说明书 v1.2 的任务拆解与排期</p>')
doc.append('  <p class="cover-meta">上游文档：图匠 PixelForge 产品需求文档 v0.5<br>产品形态：跨平台桌面应用（Windows / macOS / Linux）<br>目标版本：v1.0<br>文档状态：评审稿<br>日期：2026 年 12 月 8 日</p>')
doc.append('</section>')
doc.append('')
doc.append('<section role="cover">')
doc.append('<nav class="doc-toc" aria-label="文档目录">')
doc.append('  <p class="toc-title">目录</p>')
doc.append('  <ol class="toc-list">')
doc.extend(toc_struct)
doc.append('  </ol>')
doc.append('</nav>')
doc.append('</section>')
doc.append('')
doc.append('<section role="body" data-page-restart="1">')
doc.extend(out)
doc.append('')
doc.append('<p class="body-p">本说明书与产品需求文档配套使用，后续变更以修订记录为准。</p>')
doc.append('')
doc.append('</section>')
doc.append('</body>')
doc.append('</html>')

result = "\n".join(doc)
io.open(BASE + r"\stage2\formatted-图匠PixelForge-Plan.html", "w", encoding="utf-8").write(result)
print("HTML OK, chars:", len(result), "headings:", len(toc))
