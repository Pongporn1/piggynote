# ถ่ายภาพแอนิเมชัน ณ เวลาต่างๆ เรียงเป็นตาราง เพื่อตรวจงานด้วยตา
import sys, json
from playwright.sync_api import sync_playwright
def render(svgs, css, times, out, cell=200, cols=None, bg="#fffaf0", ink="#3b3355", paper="#fffaf0"):
    """svgs: list ของ svg string (หนึ่งแถวต่อหนึ่งตัว), times: วินาที"""
    cols = cols or len(times)
    cells = []
    for svg in svgs:
        for t in times:
            cells.append(f'<div class="c" style="--d:-{t}s"><small>{t}s</small>{svg}</div>')
    html = f'''<html><head><style>
    :root {{ --ink:{ink}; --paper:{paper}; --hand: "Comic Sans MS", cursive; --card:#fff; --yellow:#ffe59a; }}
    body {{ margin:0; background:{bg}; display:grid; grid-template-columns: repeat({cols}, {cell}px); }}
    .c {{ width:{cell}px; height:{cell}px; position:relative; display:grid; place-items:center; outline:1px solid #0001; }}
    .c small {{ position:absolute; left:4px; top:2px; font:11px sans-serif; color:#888; }}
    .c svg {{ width:{int(cell*0.92)}px !important; max-height:{int(cell*0.92)}px; }}
    {css}
    .c * {{ animation-play-state: paused !important; animation-delay: var(--d) !important; }}
    </style></head><body>{''.join(cells)}</body></html>'''
    rows = -(-len(cells)//cols)
    with sync_playwright() as p:
        b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
        pg = b.new_page(viewport={"width": cols*cell, "height": rows*cell})
        pg.set_content(html); pg.wait_for_timeout(300)
        pg.screenshot(path=out); b.close()
if __name__ == "__main__":
    svg = open(sys.argv[1]).read().replace("{NOM}","nom!").replace("{FULL}","so full~").replace("{ALT}","")
    css = open(sys.argv[2]).read()
    times = [float(x) for x in sys.argv[3].split(",")]
    render([svg], css, times, sys.argv[4], cell=int(sys.argv[5]) if len(sys.argv)>5 else 260, cols=int(sys.argv[6]) if len(sys.argv)>6 else None)
