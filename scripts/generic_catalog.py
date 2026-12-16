"""Emit a standalone, printable visual review of the engine's generic templates."""
import json
import subprocess
import sys
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def path(points, width, scale, fill="none"):
    pts = " ".join(f"{x*scale:.3f},{y*scale:.3f}" for x, y in points)
    return f'<polyline points="{pts}" fill="{fill}" stroke-width="{width*scale:.3f}"/>'


def svg(bounds, shapes, color):
    x, y = zip(*bounds)
    box = f"{min(x)-6} {min(y)-6} {max(x)-min(x)+12} {max(y)-min(y)+12}"
    return f'<svg viewBox="{box}" stroke="{color}" stroke-linecap="round" stroke-linejoin="round">{shapes}</svg>'


def text(x, y, label, size, color="#193960", anchor="middle"):
    return (f'<text x="{x}" y="{y}" font-size="{size}" fill="{color}" stroke="none" '
            f'text-anchor="{anchor}" dominant-baseline="central">{escape(label)}</text>')


def symbol(d):
    scale = 1/100000
    bounds = [(x*scale, y*scale) for _, _, pts in d["paths"] for x, y in pts]
    shapes = "".join(path(pts, w, scale, "#fff6ae" if filled else "none")
                     for filled, w, pts in d["paths"])
    for label, x, y, h in d["labels"]:
        shapes += text(x*scale, y*scale, label, h*scale)
    for number, name, x, y in d["pins"]:
        a, b = next(pts for _, _, pts in reversed(d["paths"]) if len(pts)==2 and pts[0]==[x,y])
        dx, dy = [(end-start)*scale for start, end in zip(a,b)]
        x, y = x*scale, y*scale
        shapes += f'<circle cx="{x}" cy="{y}" r="1" stroke="none" fill="#087760"/>'
        if dx:
            shapes += text(x+dx/2, y-2.7, number, 4)
            if d["leads"]:
                shapes += text(x+dx+(2 if dx>0 else -2), y, name, 4.4, anchor="start" if dx>0 else "end")
        else:
            shapes += f'<g transform="translate({x-2.7} {y+dy/2}) rotate(-90)">'+text(0,0,number,4)+'</g>'
    return svg(bounds, shapes, "#1e4277")


def footprint(p):
    k = 127/50000000 * 10
    shapes, bounds = "", []
    for n, x, y, w, h, drill, shape in p["pads"]:
        x, y, w, h, drill = [v*k for v in (x,y,w,h,drill)]
        y = -y
        bounds.extend([(x-w/2,y-h/2),(x+w/2,y+h/2)])
        r = min(w,h)*dict(Rectangle=0, RoundedRectangle=.25, Circle=.5, Obround=.5)[shape]
        shapes += (f'<rect x="{x-w/2}" y="{y-h/2}" width="{w}" height="{h}" rx="{r}" '
                   f'fill="#eb995c" stroke="none"/>')
        if drill:
            shapes += f'<circle cx="{x}" cy="{y}" r="{drill/2}" fill="#23364b" stroke="none"/>'
        shapes += text(x,y,n,min(w,h)*.39,"white" if drill else "#211c1b")
    for width, pts in p["legend"]:
        pts = [(x,-y) for x,y in pts]
        bounds.extend((x*k,y*k) for x,y in pts)
        shapes += path(pts,width,k)
    return svg(bounds, shapes, "#fff")


def render(data):
    rows = []
    for f in data["families"]:
        a,b = f["ansi"],f["iec"]
        links = " ".join(f'<a href="#{p}">{p}</a>' for p in f["packages"].split())
        pins = " · ".join(escape(n+" "+name) for n,name,*_ in a["pins"])
        figures = (f'<figure><b>ANSI</b>{symbol(a)}</figure><figure><b>IEC</b>{symbol(b)}</figure>'
                   if a!=b else f'<figure><b>Shared</b>{symbol(a)}</figure>')
        rows.append(f'<article id="{f["key"]}"><small>{f["group"]} / {f["key"]}</small>'
                    f'<h2>{escape(f["name"])}</h2><section>{figures}</section>'
                    f'<p>{pins}</p><footer>{links}</footer></article>')
    for pkg,p in data["patterns"].items():
        _,_,_,w,h,d,_ = p["pads"][0]
        mm = 127/50000000
        kinds = ", ".join(f["key"] for f in data["families"] if pkg in f["packages"].split())
        drill = f"Ø {d*mm:.2f} mm" if d else "SMD"
        rows.append(f'<article id="{pkg}"><small>Land pattern / top view</small><h2>{pkg}</h2>'
                    f'<section class="pcb">{footprint(p)}</section><p>{len(p["pads"])} pads · '
                    f'{w*mm:.2f} × {h*mm:.2f} mm · {drill}</p><footer>{kinds}</footer></article>')
    presets = {k: v["array"] for k, v in data["patterns"].items() if v["array"]}
    wizard = (ROOT / "scripts/array_wizard.html").read_text(encoding="utf8")
    guides = {g["label"]: g["array"] for g in data["guides"]}
    wizard = wizard.replace("/*GUIDES*/", json.dumps(guides))
    return (HTML.replace("<!--rows-->", "\n".join(rows))
            .replace("<!--wizard-->", wizard.replace("/*PRESETS*/", json.dumps(presets))))


HTML = """<!doctype html><html lang="en"><meta charset="utf-8">
<title>Copperfold · Generic component atlas</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#eef2f5;font:15px system-ui;color:#172c43}
header{background:#14283e;color:white;padding:25px 4vw}h1{margin:4px 0 10px}strong{color:#ffc08e}
nav{position:sticky;top:0;z-index:1;background:#23364b;padding:12px 4vw;color:white}
input,button{font:inherit;padding:6px 12px;border:0;border-radius:5px}button{cursor:pointer}
main{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(420px,100%),1fr));gap:16px;margin:18px 4vw}
article{background:white;padding:16px;border-radius:10px;scroll-margin:80px;break-inside:avoid}
article:target{outline:3px solid #bf632c}small,b{font:600 12px system-ui;color:#8a431f;text-transform:uppercase;letter-spacing:.08em}
h2{font-size:21px;margin:4px 0 12px}section{display:flex;gap:6px}figure{margin:0;flex:1;background:#faf9f6;text-align:center;padding:4px}
svg{display:block;width:100%;height:170px;font-family:Arial,sans-serif}.pcb{background:#14283e;padding:9px}
p,footer{font-size:13px;margin:9px 0 0}a{color:#245e83;display:inline-block;padding:3px}
@page{size:A4;margin:10mm}
@media print{body{background:white;print-color-adjust:exact}header,nav{display:none}main{grid-template-columns:1fr 1fr;margin:0;gap:0}
article{height:68mm;padding:6px;border:1px solid #ddd}svg{height:34mm}h2{font-size:14px;margin:2px}small,b,p,footer{font-size:10px}a{padding:0}p,footer{margin-top:3px}}
</style>
<header><strong>COPPERFOLD / 0.4.0</strong><h1>Generic component atlas</h1>
Compare both drawings or inspect the shared symbol. Select a package below a symbol to see its pads.
Diagrams fit each panel independently. Verify nominal dimensions and pin order before manufacture.</header>
<nav><input id="filter" placeholder="Filter by family or package"> <button onclick="show('')">All</button>
<button onclick="show('modes')">Compare styles</button> <button onclick="show('pcb')">Footprints</button> <button id="launch">Footprint Wizard</button> <span id="total"></span></nav>
<!--wizard-->
<main><!--rows--></main>
<script>
const input=document.querySelector('#filter'),items=[...document.querySelectorAll('article')];
function show(kind,query=''){
document.querySelector('#wizard').hidden=true;input.value=query;let n=0;
for(const item of items){
item.hidden=kind==='pcb'?!item.querySelector('.pcb'):kind==='modes'?item.querySelectorAll('figure').length!==2:!item.textContent.toLowerCase().includes(query.toLowerCase());
if(!item.hidden)n++}
document.querySelector('#total').textContent=n+' entries';window.scrollTo(0,0)}
input.oninput=()=>show('',input.value);
document.querySelectorAll('a').forEach(a=>a.onclick=()=>{document.getElementById(a.hash.slice(1)).hidden=false});
show('');
</script></html>"""

if __name__ == "__main__":
    source = subprocess.check_output(["cargo","run","--locked","-q","-p","eda-engine",
                                      "--example","catalog_geometry"],cwd=ROOT)
    Path(sys.argv[1]).write_text(render(json.loads(source)),encoding="utf8")
