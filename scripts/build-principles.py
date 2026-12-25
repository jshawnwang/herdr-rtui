#!/usr/bin/env python3
"""Build docs/principles.md (+ .zh-TW.md) into site HTML.

Human editors edit the Markdown; generated HTML is never committed.
pages.yml runs this into _site/ at deploy time.

Local preview:
    python3 scripts/build-principles.py _site
    # then open _site/principles.html (copy assets/ next to it for the logo)

Markdown conventions (also documented at the top of each .md):
  --- front matter: title, description ---
  # H1            page title (positioning line)
  *sub slogan*    a paragraph that is only italic -> sub-slogan
  [shipped] [picked] [unverified]   badge tokens (zh: [已出貨] [已選定] [UNVERIFIED 未驗證],
                  also [picked · in implementation] / [已選定 · 實作中]);
                  a paragraph of only badge tokens -> legend row
  > quoted text   muted tag paragraph
  ## Section [badge]
  - list items, **bold**, *italic*, `code`, [text](url)
  ``` fenced ```  diagram block
  ::: cards ... ### Card title + paragraph ... :::   card grid
  <!-- footer --> before the last paragraph -> page footer

Stdlib only, on purpose: the Pages workflow needs no installs.
"""
import html
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

CSS = """:root{--bg:#0e131f;--panel:#111827;--card:#161e30;--fg:#e8ecf4;--muted:#9aa7bd;--border:#26324d;--green:#39ff14;--cyan:#00d4ff;--sel:#1d2a44;--term:#0a0f18;--amber:#ffb454}
[data-theme=light]{--bg:#f4f1e8;--panel:#ece7da;--card:#fffdf6;--fg:#22242a;--muted:#5c6270;--border:#c9c2ae;--green:#1a7f1a;--cyan:#0066aa;--sel:#ddd5bd;--term:#101623;--amber:#9a6200}
*{box-sizing:border-box}html,body{margin:0;padding:0}
body{background:var(--bg);color:var(--fg);font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;line-height:1.55;height:100vh;height:100dvh;display:flex;flex-direction:column;overflow:hidden}
a{color:var(--cyan)}code{color:var(--green);overflow-wrap:anywhere}
.topbar{display:flex;align-items:center;gap:.6rem;padding:.45rem .9rem;border-bottom:1px solid var(--border);background:var(--panel);flex-wrap:wrap}
.brand{font-weight:700;display:flex;align-items:center;gap:.45rem;color:var(--fg);text-decoration:none}.brand img{width:22px;height:22px;border-radius:5px;display:block}
.topbar .spacer{flex:1}
.topbar button,.topbar a.nav{font:inherit;background:none;border:1px solid var(--border);border-radius:6px;color:var(--fg);padding:.15rem .6rem;cursor:pointer;text-decoration:none;white-space:nowrap}
.topbar button:hover,.topbar a.nav:hover{border-color:var(--cyan)}
.statusbar{padding:.3rem .9rem;border-top:1px solid var(--border);background:var(--panel);color:var(--muted);font-size:.85rem;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
main{flex:1;overflow:auto;min-height:0;max-width:920px;width:100%;margin:0 auto;padding:1.2rem 1.25rem 4rem}
h1{font-size:1.9rem;line-height:1.3;margin:.4rem 0 .1rem}h2{color:var(--cyan);margin-top:2.2rem}
.sub{font-size:1.05rem;font-weight:600;color:var(--muted);margin:.1rem 0 1rem}
.tag{color:var(--muted)}
.badge{display:inline-block;border:1px solid var(--border);border-radius:999px;padding:.05rem .55rem;font-size:.8rem;vertical-align:middle;white-space:nowrap}
.badge.shipped{color:var(--green);border-color:var(--green)}
.badge.picked{color:var(--amber);border-color:var(--amber)}
.badge.unverified{color:var(--muted)}
.legend{display:flex;gap:.5rem;flex-wrap:wrap;margin:1rem 0}
main img{max-width:100%;height:auto;border-radius:10px;display:block;margin:.6rem 0}pre{background:var(--term);color:#e8ecf4;border:1px solid var(--border);border-radius:12px;padding:1rem;overflow-x:auto;font-size:.88rem;line-height:1.5}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(230px,1fr));gap:1rem}
.card{background:var(--card);border:1px solid var(--border);border-radius:12px;padding:1rem}.card h3{color:var(--green);margin:.2rem 0}.card p{color:var(--muted);margin:0}
ul{padding-left:1.2rem}li{margin:.35rem 0}
footer{color:var(--muted);margin-top:3rem;font-size:.9rem}
@media(max-width:600px){h1{font-size:1.45rem}main{padding:1rem .9rem 3rem}.topbar{gap:.35rem;font-size:.85rem;padding:.4rem .5rem}pre{font-size:.78rem;padding:.7rem}}"""

BADGES = {
    "shipped": "shipped", "已出貨": "shipped",
    "picked": "picked", "已選定": "picked",
    "picked · in implementation": "picked", "已選定 · 實作中": "picked",
    "unverified": "unverified", "UNVERIFIED": "unverified",
    "UNVERIFIED 未驗證": "unverified",
}
BADGE_RE = re.compile(r"\[([^\]]+)\](?!\()")


def inline(text):
    # code spans first, protected from other markup
    parts = re.split(r"(`[^`]+`)", text)
    out = []
    for part in parts:
        if part.startswith("`") and part.endswith("`") and len(part) > 2:
            out.append("<code>" + html.escape(part[1:-1]) + "</code>")
            continue
        s = html.escape(part)

        def badge(m):
            label = m.group(1)
            cls = BADGES.get(label)
            if cls is None:
                return m.group(0)
            return f'<span class="badge {cls}">{label}</span>'

        s = BADGE_RE.sub(badge, s)
        s = re.sub(r"!\[([^\]]*)\]\(([^)]+)\)",
                   r'<img src="\2" alt="\1" loading="lazy">', s)
        s = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r'<a href="\2">\1</a>', s)
        s = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", s)
        s = re.sub(r"\*([^*]+)\*", r"<em>\1</em>", s)
        out.append(s)
    return "".join(out)


def render(md):
    lines = md.splitlines()
    out, i, footer_next = [], 0, False
    while i < len(lines):
        line = lines[i].rstrip()
        if not line.strip():
            i += 1
            continue
        if line.strip() == "<!-- footer -->":
            footer_next = True
            i += 1
            continue
        if line.startswith("<!--"):
            # comment block ends at a line that is only "-->", so the
            # conventions doc may mention markers like <!-- footer -->
            while i < len(lines) and lines[i].strip() != "-->":
                i += 1
            i += 1
            continue
        if line.startswith("```"):
            block = []
            i += 1
            while i < len(lines) and not lines[i].startswith("```"):
                block.append(lines[i])
                i += 1
            i += 1
            out.append("<pre>" + html.escape("\n".join(block)) + "</pre>")
            continue
        if line.strip() == "::: cards":
            i += 1
            cards, title, body = [], None, []
            while i < len(lines) and lines[i].strip() != ":::":
                if lines[i].startswith("### "):
                    if title is not None:
                        cards.append((title, body))
                    title, body = lines[i][4:].strip(), []
                elif lines[i].strip():
                    body.append(lines[i].strip())
                i += 1
            i += 1
            if title is not None:
                cards.append((title, body))
            inner = "\n".join(
                f'<div class="card"><h3>{inline(t)}</h3>'
                f"<p>{inline(' '.join(b))}</p></div>"
                for t, b in cards
            )
            out.append(f'<div class="grid">\n{inner}\n</div>')
            continue
        if line.startswith("# "):
            out.append(f"<h1>{inline(line[2:].strip())}</h1>")
            i += 1
            continue
        if line.startswith("## "):
            out.append(f"<h2>{inline(line[3:].strip())}</h2>")
            i += 1
            continue
        if line.startswith("> "):
            block = []
            while i < len(lines) and lines[i].startswith("> "):
                block.append(lines[i][2:].strip())
                i += 1
            out.append(f'<p class="tag">{inline(" ".join(block))}</p>')
            continue
        if line.startswith("- "):
            items = []
            while i < len(lines) and (lines[i].startswith("- ") or lines[i].startswith("  ")):
                if lines[i].startswith("- "):
                    items.append(lines[i][2:].strip())
                elif items:
                    items[-1] += " " + lines[i].strip()
                i += 1
            out.append("<ul>\n" + "\n".join(f"<li>{inline(x)}</li>" for x in items) + "\n</ul>")
            continue
        # paragraph: gather until blank line / block start
        block = [line.strip()]
        i += 1
        while i < len(lines) and lines[i].strip() and not re.match(
            r"(# |## |> |- |```|:::|<!--)", lines[i]
        ):
            block.append(lines[i].strip())
            i += 1
        text = " ".join(block)
        tokens = BADGE_RE.findall(text)
        if tokens and BADGE_RE.sub("", text).strip() == "" and all(
            t in BADGES for t in tokens
        ):
            spans = "".join(
                f'<span class="badge {BADGES[t]}">{t}</span>' for t in tokens
            )
            out.append(f'<div class="legend">{spans}</div>')
        elif re.fullmatch(r"\*[^*]+\*", text):
            out.append(f'<p class="sub">{inline(text[1:-1])}</p>')
        elif footer_next:
            out.append(f"<footer>{inline(text)}</footer>")
            footer_next = False
        else:
            out.append(f"<p>{inline(text)}</p>")
    return "\n".join(out)


def parse_front_matter(text):
    meta = {}
    if text.startswith("---\n"):
        head, _, rest = text[4:].partition("\n---\n")
        for row in head.splitlines():
            if ": " in row:
                k, v = row.split(": ", 1)
                meta[k.strip()] = v.strip()
        return meta, rest
    return meta, text


PAGES = {
    "principles.md": dict(
        out="principles.html", lang="en", home="index.html",
        arch="architecture.html", arch_label="architecture",
        other="principles.zh-TW.html", other_label="繁體中文",
        status="web chrome · not hc live · principles",
    ),
    "principles.zh-TW.md": dict(
        out="principles.zh-TW.html", lang="zh-Hant-TW", home="index.zh-TW.html",
        arch="architecture.zh-TW.html", arch_label="架構",
        other="principles.html", other_label="EN",
        status="web chrome · not hc live · 設計原則",
    ),
}

TEMPLATE = """<!DOCTYPE html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{description}">
<link rel="icon" href="assets/logo-icon.png">
<link rel="alternate" hreflang="en" href="principles.html">
<link rel="alternate" hreflang="zh-Hant-TW" href="principles.zh-TW.html">
<script>try{{document.documentElement.dataset.theme=localStorage.getItem('hr-theme')||(matchMedia('(prefers-color-scheme: light)').matches?'light':'dark');}}catch(e){{document.documentElement.dataset.theme='dark';}}</script>
<style>
{css}
</style>
</head>
<body>
<header class="topbar"><a class="brand" href="{home}"><img src="assets/logo-icon.png" alt="herdr-rtui logo" width="22" height="22">herdr-rtui</a><span class="spacer"></span><a class="nav" href="{arch}">{arch_label}</a><a class="nav" href="rustdoc/">rustdoc</a><a class="nav" href="{other}">{other_label}</a><button id="theme-btn" type="button">☀ light</button></header>
<main>
{body}
</main>
<footer class="statusbar">{status}</footer>
<script>
var b=document.getElementById('theme-btn');
function label(){{b.textContent=document.documentElement.dataset.theme==='light'?'☾ dark':'☀ light';}}
b.onclick=function(){{var t=document.documentElement.dataset.theme==='light'?'dark':'light';document.documentElement.dataset.theme=t;try{{localStorage.setItem('hr-theme',t);}}catch(e){{}}label();}};
label();
</script>
</body>
</html>
"""


def main():
    dest = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "_site"
    dest.mkdir(parents=True, exist_ok=True)
    for src_name, page in PAGES.items():
        meta, md = parse_front_matter((ROOT / "docs" / src_name).read_text())
        body = render(md)
        page_html = TEMPLATE.format(
            css=CSS, body=body,
            title=html.escape(meta.get("title", "herdr-rtui")),
            description=html.escape(meta.get("description", "")),
            **page,
        )
        (dest / page["out"]).write_text(page_html)
        print(f"built {dest / page['out']}")


if __name__ == "__main__":
    main()
