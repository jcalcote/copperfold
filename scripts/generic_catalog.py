"""Emit a standalone, printable visual review of the engine's generic templates."""
import base64
import json
import re
import subprocess
import sys
import tomllib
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
    shapes = "".join(path(pts, w, scale, "#1e4277" if i in d["solid"] else
                          "#fff6ae" if filled else "none")
                     for i, (filled, w, pts) in enumerate(d["paths"]))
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
    for window in p.get("windows", []):
        w, h = window["width"]*k, window["height"]*k
        x, y = window["position"]["x"]*k, -window["position"]["y"]*k
        shapes += f'<rect x="{x-w/2}" y="{y-h/2}" width="{w}" height="{h}" fill="#d7e0e9" stroke="none"/>'
    for width, pts in p["legend"]:
        pts = [(x,-y) for x,y in pts]
        bounds.extend((x*k,y*k) for x,y in pts)
        shapes += path(pts,width,k)
    if "courtyard" in p:
        points = [(pt["x"]*k, -pt["y"]*k) for pt in p["courtyard"]]
        bounds.extend(points)
        shapes += '<g stroke="#6ad8af" stroke-dasharray="1 1">'+path(points,.55,1)+'</g>'
    return svg(bounds, shapes, "#fff")


def pattern_family(pkg):
    # Keep distinctive package outlines (e.g. DIP14Osc) separate from regular rows.
    for expression, family in (
        (r"Row(?:5x)?[0-9]+", "Pin headers and sockets"),
        (r"Terminal[0-9]+", "Terminal blocks"),
        (r"Axial[0-9.]+", "Axial leads"),
        (r"Radial[0-9.]+", "Radial leads"),
        (r"DIP[0-9]+", "DIP"),
        (r"SOIC[0-9]+", "SOIC"),
        (r"Grid[0-9]+", "Dual-row grids"),
        (r"SOT23(?:-5)?", "SOT-23"),
        (r"[0-9]{4}", "Chip passives"),
    ):
        if re.fullmatch(expression, pkg):
            return family
    return pkg


def pattern_card(title, names, data):
    choices = []
    diagrams = []
    for pkg in names:
        p = data["patterns"][pkg]
        _,_,_,w,h,d,_ = p["pads"][0]
        mm = 127/50000000
        kinds = ", ".join(f["key"] for f in data["families"] if pkg in f["packages"].split())
        drill = f"Ø {d*mm:.2f} mm" if d else "SMD"
        a = p["array"][0]
        pitch = a["pitch_y_um"] if a["rows"] > 1 else a["pitch_x_um"]
        count = len(p["pads"])
        choices.append(f'<option value="{pkg}">{pkg} · {count} pads · {pitch/1000:g} mm pitch</option>')
        diagrams.append(f'<div class="diagram" id="{pkg}"><small>Land pattern / top view</small>'
                        f'<h2>{pkg}</h2><section class="pcb">{footprint(p)}</section>'
                        f'<p>{count} {"pad" if count==1 else "pads"} · {w*mm:.2f} × {h*mm:.2f} mm · {drill}</p>'
                        f'<footer>{kinds}</footer></div>')
    selector = (f'<select aria-label="{escape(title)} preset">{"".join(choices)}</select>'
                if len(names) > 1 else '')
    return (f'<article class="pattern"><div class="pattern-tools">'
            f'<button class="customize">Customize</button><small>Footprint / top view</small>'
            f'<h2>{escape(title)}</h2>{selector}</div>{"".join(diagrams)}</article>')


def render(data):
    rows = []
    for f in data["families"]:
        a,b = f["ansi"],f["iec"]
        links = " ".join(f'<a href="#{p}">{p}</a>' for p in f["packages"].split())
        if len(f["packages"].split()) > 4:
            links = f'<details><summary>{len(f["packages"].split())} package presets</summary>{links}</details>'
        pins = " · ".join(escape(n+" "+name) for n,name,*_ in a["pins"])
        figures = (f'<figure><b>ANSI</b>{symbol(a)}</figure><figure><b>IEC</b>{symbol(b)}</figure>'
                   if a!=b else f'<figure><b>Shared</b>{symbol(a)}</figure>')
        rows.append(f'<article id="{f["key"]}"><small>{f["group"]} / {f["key"]}</small>'
                    f'<h2>{escape(f["name"])}</h2><section>{figures}</section>'
                    f'<p>{pins}</p><footer>{links}</footer></article>')
    for package in data["packages"]:
        rows.append(f'<article class="package"><small>Footprint Wizard / example</small>'
                    f'<h2>{package["name"]}</h2><section class="pcb">{footprint(package)}</section>'
                    f'<p>{len(package["pads"])} pads · {len(package["windows"])} paste windows</p></article>')
    groups = {}
    for pkg in data["patterns"]:
        groups.setdefault(pattern_family(pkg), []).append(pkg)
    for title, names in groups.items():
        names.sort(key=lambda k: (data["patterns"][k]["array"][0]["pitch_x_um"],
                                  len(data["patterns"][k]["pads"]), k))
        rows.append(pattern_card(title, names, data))
    presets = {k: v["array"] for k, v in data["patterns"].items() if v["array"]}
    radial = (ROOT / "scripts/radial_package.html").read_text(encoding="utf8")
    radial = radial.replace("<!--variants-->", "".join(
        f'<div class="canView" hidden data-d="{p["recipe"]["housing"]["diameter"]["nominal_um"]/1000}" '
        f'data-h="{p["recipe"]["housing"]["height"]["nominal_um"]/1000}">{footprint(p)}</div>'
        for p in data["radial"]))
    options, views = [], []
    for item in data["physical"]:
        recipe, body = item["recipe"], item["envelope"]
        label = f'{item["family"]} · {recipe["designation"]}'
        options.append(f'<option>{escape(label)}</option>')
        height = (body["height"]+body["standoff"])*.00254/1000
        fields = recipe["housing"]["dimensions"]
        dims = "".join(f'<tr><td>{k.replace("_", " ").title()}</td><td>{d["nominal_um"]/1000:g}</td></tr>'
                       for k,d in fields.items())
        _,_,_,w,h,drill,_ = item["pads"][0]
        land = f'{w*.00254/1000:.3f} × {h*.00254/1000:.3f} mm'
        hole = f'Ø {drill*.00254/1000:.3f} mm' if drill else 'SMD'
        views.append(f'<div class="physicalView" hidden data-height="{height:.3f}">'
                     f'<div class="landView">{footprint(item)}</div><div><strong>{escape(item["name"])}</strong>'
                     f'<p>{len(item["pads"])} pads · land 1 {land} · {hole} · {len(item["windows"])} paste windows</p>'
                     f'<table><caption>Nominal dimensions (mm)</caption>{dims}</table></div></div>')
    radial += (ROOT / "scripts/physical_packages.html").read_text(encoding="utf8").replace(
        "<!--choices-->", "".join(options)).replace("<!--views-->", "".join(views))
    cases = []
    for item in data["sizing"]:
        report = item["sizing"]
        c = report["calculated"]
        cases.append(f'<div class="physicalView densityCase" hidden data-width="{c["width_um"]}">'
                     f'<div class="landView">{footprint(item)}</div><div><strong>{escape(item["name"])}</strong>'
                     f'<p>Toe {report["toe_um"]/1000:.3f} · heel {report["heel_um"]/1000:.3f} · side {report["side_um"]/1000:.3f} mm</p>'
                     f'<p>Land {c["length_um"]/1000:.3f} × {c["width_um"]/1000:.3f} mm · centers {c["span_um"]/1000:.3f} mm</p>'
                     f'<p>Outer span {report["outer_um"]/1000:.3f} · inner gap {report["gap_um"]/1000:.3f} mm</p>'
                     f'<p>Courtyard excess {c["courtyard_um"]/1000:.3f} mm (green)</p></div></div>')
    radial += (ROOT / "scripts/density.html").read_text(encoding="utf8").replace("<!--cases-->", "".join(cases))
    radial += (ROOT / "scripts/package_models.html").read_text(encoding="utf8").replace(
        "/*MODELS*/", json.dumps(data["models"],separators=(",",":")).replace("<",r"\u003c"))
    radial += (ROOT / "scripts/batch.html").read_text(encoding="utf8").replace(
        "/*TABLES*/", json.dumps(data["batch"]).replace("<", r"\u003c"))
    wizard = (ROOT / "scripts/array_wizard.html").read_text(encoding="utf8")
    guides = {g["label"]: g["array"] for g in data["guides"]}
    wizard = wizard.replace("/*GUIDES*/", json.dumps(guides))
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    icon = base64.b64encode((ROOT / "apps/copperfold/assets/icons/copperfold-128.png").read_bytes()).decode()
    return (HTML.replace("ICON_DATA", icon).replace("<!--radial-->", radial).replace("<!--version-->", escape(version)).replace("<!--rows-->", "\n".join(rows))
            .replace("<!--wizard-->", wizard.replace("/*PRESETS*/", json.dumps(presets))))


HTML = """<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="icon" href="data:image/png;base64,ICON_DATA">
<title>Copperfold · Generic component atlas</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#eef2f5;font:15px system-ui;color:#172c43}
header{background:#101e30;color:white;padding:25px 4vw}h1{margin:4px 0 10px}strong{color:#ffc08e}
nav{position:sticky;top:0;z-index:1;background:#23364b;padding:12px 4vw;color:white}
input,button{font:inherit;padding:6px 12px;border:0;border-radius:5px}button{cursor:pointer}
main{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(420px,100%),1fr));gap:16px;margin:18px 4vw}
article{min-width:0;overflow-wrap:anywhere;background:white;padding:16px;border-radius:10px;scroll-margin:80px;break-inside:avoid}
article:target{outline:3px solid #bf632c}small,b{font:600 12px system-ui;color:#8a431f;text-transform:uppercase;letter-spacing:.08em}
h2{font-size:21px;margin:4px 0 12px}section{display:flex;gap:6px}figure{min-width:0;margin:0;flex:1;background:#faf9f6;text-align:center;padding:4px}
svg{display:block;width:100%;height:170px;font-family:Arial,sans-serif}.pcb{background:#14283e;padding:9px}
p,footer{font-size:13px;margin:9px 0 0}a{color:#245e83;display:inline-block;padding:3px}
.pattern-tools select{width:100%;padding:6px;font:inherit;border:1px solid #bac8d3;border-radius:5px;margin-bottom:10px}
footer summary{cursor:pointer;color:#245e83}
@media screen{.diagram{scroll-margin-top:210px}.diagram:not(.active),.diagram>small,.diagram>h2{display:none}
.pattern:has(:target){outline:3px solid #bf632c}}
@media print{.pattern-tools,footer summary{display:none}.pattern:not([hidden]){display:contents}
.diagram{height:68mm;padding:6px;border:1px solid #ddd;break-inside:avoid}
footer details::details-content{content-visibility:visible}}
@media(max-width:720px){nav{position:static;display:flex;flex-wrap:wrap;gap:6px}#filter{width:100%}header img{width:45px;height:45px}header h1{font-size:22px}section{flex-wrap:wrap}.pattern-tools select{max-width:100%}}
@page{size:A4;margin:10mm}
@media print{body{background:white;print-color-adjust:exact}header,nav{display:none}main{grid-template-columns:1fr 1fr;margin:0;gap:0}
article{height:68mm;padding:6px;border:1px solid #ddd}svg{height:34mm}h2{font-size:14px;margin:2px}small,b,p,footer{font-size:10px}a{padding:0}p,footer{margin-top:3px}}
</style>
<header><img alt="" src="data:image/png;base64,ICON_DATA" width="65" height="65" style="float:left;margin-right:16px"><strong>COPPERFOLD / <!--version--></strong><h1>Generic component atlas</h1>
Compare both drawings or inspect the shared symbol. Select a package below a symbol to see its pads.
Diagrams fit each panel independently. Verify nominal dimensions and pin order before manufacture.</header>
<nav><input id="filter" aria-label="Filter by family or package" placeholder="Filter by family or package"> <button onclick="show('')">All</button>
<button onclick="show('modes')">Compare styles</button> <button onclick="show('pcb')">Footprints</button> <button id="launch">Footprint Wizard</button> <span id="total"></span></nav>
<!--radial-->
<!--wizard-->
<main><!--rows--></main>
<script>
const input=document.querySelector('#filter'),items=[...document.querySelectorAll('article')];
function choose(card,name){
    for(const diagram of card.querySelectorAll('.diagram'))diagram.classList.toggle('active',diagram.id===name);
    const select=card.querySelector('select');
    if(select)select.value=name;
}
function reveal(){
    const diagram=document.getElementById(location.hash.slice(1));
    if(!diagram?.classList.contains('diagram'))return;
    const card=diagram.closest('article');
    choose(card,diagram.id);
    if(card.hidden){
        card.hidden=false;
        document.querySelector("#total").textContent=items.filter(i=>!i.hidden).length+" entries";
    }
    card.scrollIntoView();
}
for(const card of document.querySelectorAll('.pattern')){
    const select=card.querySelector('select');
    if(select)select.onchange=()=>{
        choose(card,select.value);
        history.replaceState(null,'','#'+select.value);
    };
    choose(card,card.querySelector('.diagram').id);
}
window.addEventListener('hashchange',reveal);
function show(kind,query=''){
document.querySelector('#wizard').hidden=true;input.value=query;let n=0;
for(const item of items){
item.hidden=kind==='pcb'?!item.querySelector('.pcb'):kind==='modes'?item.querySelectorAll('figure').length!==2:!item.textContent.toLowerCase().includes(query.toLowerCase());
if(!item.hidden){
    n++;
    if(query && item.classList.contains('pattern')){
        const exact=[...item.querySelectorAll('.diagram')].find(d=>d.id.toLowerCase()===query.trim().toLowerCase());
        if(exact)choose(item,exact.id);
    }
}}
document.querySelector('#total').textContent=n+' entries';window.scrollTo(0,0)}
input.oninput=()=>show('',input.value);
document.querySelectorAll('main a[href^="#"]').forEach(a=>a.onclick=e=>{
    e.preventDefault();
    history.pushState(null,'',a.hash);
    reveal();
});
show('');reveal();
</script></html>"""

if __name__ == "__main__":
    source = subprocess.check_output(["cargo","run","--locked","-q","-p","eda-engine",
                                      "--example","catalog_geometry"],cwd=ROOT)
    Path(sys.argv[1]).write_text(render(json.loads(source)),encoding="utf8")
