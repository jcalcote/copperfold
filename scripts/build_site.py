"""Build the Copperfold project site from the checkout, without publishing."""
from html import escape
from pathlib import Path
import json
import re
import shutil
import subprocess
import sys
import tomllib

import markdown
from parity import ROOT

SITE = ROOT / "scripts/site"
OUT = ROOT / "target/pages"
REPO = "https://github.com/jcalcote/copperfold"
SITE_URL = "https://jcalcote.github.io/copperfold/"
README = (ROOT / "README.md").read_text(encoding="utf-8")
SHA = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
DEV = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
LIVE = re.search(r"\[([\d.]+) developer preview\]\(https://github.com/jcalcote/copperfold/releases/tag/v\1\)", README)[1]
NAV = {"start/": "Guides", "atlas/": "Component atlas", "progress/": "Progress",
       "roadmap/": "Roadmap", "releases/": "Releases", "download/": "Download"}
GUIDES = {"start/": "Get started", "start/logic-light/": "Your first board",
          "start/routing/": "Buses and routing", "start/simulation/": "Simulation",
          "start/parts/": "Components", "start/projects/": "Projects and outputs",
          "start/agents/": "CLI and MCP", "start/mcp/": "MCP reference",
          "guide/": "For Altium users"}
SOURCES = {"docs/verification/logic-light/README.md": "start/logic-light/",
           "docs/for-altium-users.md": "guide/", "docs/plans/road-to-1.0.md": "roadmap/",
           "docs/specs/mcp.md": "start/mcp/"}


def version(v):
    return tuple(map(int, v.split(".")))


def links(page, menu):
    return "".join(f'<a href="{relative(page)}{dest}"' +
                   (' aria-current="page"' if page == dest else '') + f'>{title}</a>'
                   for dest, title in menu.items())


def relative(page):
    return "../" * page.count("/") or "./"


def chrome(page):
    base = relative(page)
    mark = f'<a class="cf-logo" href="{base}"><img alt="" src="{base}assets/icon.png">Copperfold</a>'
    header = f"""<div class="cf-top"><div class="cf-inner">{mark}
    <div class="cf-links" role="navigation" aria-label="Main">{links(page,NAV)}
    <a href="{REPO}">GitHub ↗</a></div></div></div>"""
    header = header.replace(f'<a href="{base}download/"', f'<a class="cf-download" href="{base}download/"')
    footer = f"""<div class="cf-foot"><div class="cf-inner">{mark}<div class="cf-links">
    <a href="{base}guide/">For Altium users</a><a href="{base}atlas/#wizard">Footprint wizard</a>
    <a href="https://discord.gg/G2psDGFWH2">Discord</a><a href="{REPO}/issues">Report an issue</a>
    <a href="{REPO}/blob/{SHA}/CONTRIBUTING.md">Contribute</a></div></div>
    <p>Copperfold is independent and has no affiliation with or endorsement from Altium.
    Open source under MIT or Apache 2.0. <a href="{REPO}/tree/{SHA}">Source · {SHA[:7]}</a></p></div>"""
    head = f'<link rel="stylesheet" href="{base}assets/site.css"><link rel="icon" href="{base}assets/icon.png">'
    return head, header, footer


DESCRIPTIONS = {
    "": "Copperfold EDA is free, open-source PCB design software for Windows, Linux and macOS. Draw schematics, simulate circuits with SPICE and route multilayer boards.",
    "start/": "Set up Copperfold EDA and explore the Power IO schematic, PCB layout, 3D view and manufacturing outputs.",
    "start/logic-light/": "Build your first PCB in Copperfold EDA, from a blank schematic through wiring, component placement, routing and fabrication files.",
    "start/routing/": "Try multilayer PCB routing, schematic buses and signal harnesses with the Copperfold EDA demo projects.",
    "start/simulation/": "Run ngspice simulations in Copperfold EDA. Place probes and inspect circuit voltages and frequency response.",
    "start/parts/": "Find components, import libraries, configure footprints and review supplier information for a Copperfold PCB project.",
    "start/projects/": "Import a KiCad design or libraries, run design checks, create Draftsman drawings and generate Gerber and drill files in Copperfold EDA.",
    "start/agents/": "Connect an MCP client to Copperfold EDA or use the command line to check a circuit board and export manufacturing files.",
    "start/mcp/": "Explore the Copperfold MCP server, project sessions, tool schemas and commands for schematic and PCB editing.",
    "guide/": "Learn where Copperfold EDA differs from Altium Designer in project setup, schematic capture, routing, simulation and drawing workflows.",
    "atlas/": "Browse Copperfold EDA components, compare ANSI and IEC schematic symbols and try the interactive PCB footprint wizard.",
    "progress/": "Explore Copperfold EDA workflow coverage, test evidence and remaining gaps in schematic capture, PCB layout and design checks.",
    "roadmap/": "Follow the Copperfold EDA roadmap to 1.0, including shipped features, proposed milestones and release criteria.",
    "releases/": "Browse Copperfold EDA release notes, new PCB and schematic features, compatibility guidance and past downloads.",
    "download/": f"Download Copperfold EDA {LIVE} for Linux, Windows or Apple silicon macOS with sample boards, ngspice and an offline component atlas.",
}


def metadata(page, title):
    url = SITE_URL + page
    if page.startswith("releases/") and page != "releases/":
        number = page.split("/")[1]
        title = f"Copperfold EDA {number} release notes"
        description = f"Read the changes and installation notes for Copperfold EDA {number} and find the original release downloads."
    else:
        title = f"{title} · Copperfold EDA" if page else "Copperfold EDA – Free PCB Design and Schematic Capture"
        description = DESCRIPTIONS[page]
    tags = [
        f"<title>{escape(title)}</title>",
        f'<meta name="description" content="{escape(description)}">',
        f'<link rel="canonical" href="{escape(url)}">',
    ]
    for key, value in {"title": title, "description": description, "url": url, "type": "website",
                       "site_name": "Copperfold EDA", "image": SITE_URL + "assets/power-io.png"}.items():
        tags.append(f'<meta property="og:{key}" content="{escape(value)}">')
    if not page:
        app = {
            "@context": "https://schema.org", "@type": "SoftwareApplication",
            "name": "Copperfold EDA", "alternateName": "Copperfold", "url": url,
            "description": description, "softwareVersion": LIVE,
            "applicationCategory": "DesignApplication", "operatingSystem": ["Linux", "Windows", "macOS"],
            "downloadUrl": SITE_URL + "download/", "screenshot": SITE_URL + "assets/power-io.png",
            "offers": {"@type": "Offer", "price": 0, "priceCurrency": "USD"},
        }
        tags.append(f'<script type="application/ld+json">{json.dumps(app)}</script>')
    return "\n".join(tags)


def sitemap():
    urls = sorted(SITE_URL + path.relative_to(OUT).as_posix().removesuffix("index.html") for path in OUT.rglob("index.html"))
    lines = ['<?xml version="1.0" encoding="UTF-8"?>',
             '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">']
    lines.extend(f"  <url><loc>{escape(url)}</loc></url>" for url in urls)
    (OUT / "sitemap.xml").write_text("\n".join(lines + ["</urlset>", ""]), encoding="utf-8")


def write(page, text):
    dest = OUT / page / "index.html"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(text, encoding="utf-8")


def shell(page, title, body):
    head, header, footer = chrome(page)
    write(page, f"""<!doctype html><html lang="en"><head><meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    {metadata(page, title)}{head}</head><body>{header}{body}{footer}</body></html>""")


def resource(page):
    # Share the public navigation without changing the standalone tools' offline links.
    head, header, footer = chrome(page)
    text = (OUT / page / "index.html").read_text(encoding="utf-8")
    title = {"atlas/": "Component atlas and PCB footprint wizard", "progress/": "Workflow coverage"}[page]
    text = re.sub(r"<title>.*?</title>", lambda _: metadata(page, title), text, count=1)
    text = text.replace("<header>", head + header + "<header>", 1)
    text = text.replace("</html>", footer + "</html>")
    if page == "atlas/":
        label = "PREVIEW LIBRARY" if DEV == LIVE else "DEVELOPMENT LIBRARY"
        text = text.replace(f"COPPERFOLD / {DEV}", f"{label} / {DEV}")
    else:
        for path in ("docs/for-altium-users.md", "docs/plans/road-to-1.0.md"):
            text = text.replace(f'href="{REPO}/blob/{SHA}/{path}"', f'href="../{SOURCES[path]}"')
    write(page, text)


def excerpt(start, end):
    return README.split("\n## " + start + "\n", 1)[1].split("\n## " + end + "\n", 1)[0]


def document(page, title, source, text=None, menu=GUIDES, intro=""):
    base = relative(page)
    path = ROOT / source
    if text is None:
        text = path.read_text(encoding="utf-8")
        text = re.sub(r"^# [^\n]+\n", "", text)
    # Detailed third-party references stay in the repository's engineering records.
    if page != "guide/":
        text = re.sub(r"\[([^\]]+)\]\(https://www\.altium\.com/[^)]+\)", r"\1", text)
    if page == "roadmap/":
        def milestone(match):
            number = match[1]
            if number in published:
                status = "Latest preview" if number == LIVE else "Released"
                return f"| [{number}]({SITE_URL}releases/{number}/) · {status} |"
            status = "In development" if number == DEV else "Proposed"
            return f"| {number} · {status} |"

        published = {Path(key).stem for key in SOURCES if key.startswith("docs/releases/")}
        text = re.sub(r"^\| (\d+\.\d+\.\d+) \|", milestone, text, flags=re.M)
    if page.startswith("start/") or page in ("guide/", "roadmap/"):
        intro = f'<p class="version"><a href="{base}download/">Download {LIVE}</a>'
        if DEV != LIVE:
            intro += f' · This page covers the {DEV} development build. Some features require building from source.'
        intro += '</p>'
    html = markdown.markdown(text, extensions=["tables", "fenced_code", "sane_lists", "toc"])

    def rewrite(match):
        attr, url = match.groups()
        if url.startswith(SITE_URL):
            url = base + url[len(SITE_URL):]
        elif not url.startswith(("https://", "http://", "#", "mailto:")):
            file, sep, anchor = url.partition("#")
            dest = (path.parent / file).resolve()
            key = dest.relative_to(ROOT).as_posix()
            if not dest.exists():
                raise ValueError(f"{source} links to missing {key}")
            if attr == "src":
                if dest.suffix != ".png" or not dest.is_relative_to(ROOT / "docs"):
                    raise ValueError(key)
                shutil.copyfile(dest, OUT / "assets" / dest.name)
                url = base + "assets/" + dest.name
            elif key in SOURCES and not sep:
                url = base + SOURCES[key]
            else:
                kind = "tree" if dest.is_dir() else "blob"
                url = f"{REPO}/{kind}/{SHA}/{key}{sep}{anchor}"
        return f'{attr}="{url}"'

    html = re.sub(r'(href|src)="([^"]+)"', rewrite, html)
    caption = "Guides" if menu is GUIDES else "Explore"
    shell(page, title, f"""<main class="wrap reader"><aside aria-label="{caption}">
    <div class="kicker">{caption}</div>{links(page,menu)}</aside>
    <article><h1>{escape(title)}</h1>{intro}{html}
    <div class="source"><a href="{REPO}/blob/{SHA}/{source}">View source on GitHub ↗</a></div>
    </article></main>""")


def downloads():
    options = [("Linux", "x86-64", "x86_64-unknown-linux-gnu.tar.gz"),
               ("Windows", "x86-64", "x86_64-pc-windows-msvc.zip"),
               ("macOS", "Apple silicon", "aarch64-apple-darwin.tar.gz")]
    buttons = "".join(f'<a href="{REPO}/releases/download/v{LIVE}/copperfold-{LIVE}-{target}">'
                      f'<strong>{os} ↓</strong><span>{arch} · {"ZIP" if target.endswith("zip") else "tar.gz"}</span></a>'
                      for os, arch, target in options)
    intro = f'<p>Developer preview · {LIVE}</p><div class="downloads">{buttons}</div>'
    text = f"[Release notes](docs/releases/{LIVE}.md) · [All archives and SHA-256 checksums]({REPO}/releases/tag/v{LIVE})\n\n"
    text += excerpt("Get started", "Try buses and routing").split("### Run from source")[0]
    document("download/", "Download Copperfold", "README.md", text, intro=intro)


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    (OUT / "assets").mkdir(parents=True)
    for asset in ("site.css", "traces.svg"):
        shutil.copyfile(SITE / asset, OUT / "assets" / asset)
    shutil.copyfile(ROOT / "apps/copperfold/assets/icons/copperfold-128.png", OUT / "assets/icon.png")
    shutil.copyfile(ROOT / "docs/images/desktop/cm5-io.png", OUT / "assets/cm5-io.png")
    shutil.copyfile(ROOT / "docs/images/desktop/power-io.png", OUT / "assets/power-io.png")
    subprocess.run([sys.executable, ROOT / "scripts/parity.py", "--pages", SHA], check=True)
    (OUT / "atlas").mkdir()
    subprocess.run([sys.executable, ROOT / "scripts/generic_catalog.py", OUT / "atlas/index.html"], check=True)
    resource("atlas/")
    resource("progress/")
    shell("", "Open-source PCB design", (SITE / "home.html").read_text(encoding="utf-8").replace("{{preview}}", LIVE))

    versions = sorted((p.stem for p in (ROOT / "docs/releases").glob("*.md")
                       if re.fullmatch(r"\d+\.\d+\.\d+", p.stem) and version(p.stem) <= version(LIVE)),
                      key=version, reverse=True)
    assert versions[0] == LIVE
    menu = {f"releases/{v}/": f"Version {v}" for v in versions}
    for v in versions:
        SOURCES[f"docs/releases/{v}.md"] = f"releases/{v}/"
    for v in versions:
        document(f"releases/{v}/", f"Copperfold {v}", f"docs/releases/{v}.md", menu=menu,
                 intro=f'<a href="{REPO}/releases/tag/v{v}">Download this preview ↗</a>')
    notes = "\n\n".join(f"## [Copperfold {v}](docs/releases/{v}.md)\n\n" +
                        (ROOT / f"docs/releases/{v}.md").read_text(encoding="utf-8").split("\n\n")[1]
                        for v in versions)
    document("releases/", "Release notes", "README.md", notes, menu)
    downloads()
    document("roadmap/", "Roadmap to 1.0", "docs/plans/road-to-1.0.md", menu=NAV)
    document("guide/", "For Altium Designer users", "docs/for-altium-users.md")
    document("start/logic-light/", "Build a logic indicator", "docs/verification/logic-light/README.md")
    document("start/mcp/", "MCP reference", "docs/specs/mcp.md")
    sections = [("start/", "Get started", "Try buses and routing"),
                ("start/routing/", "Try buses and routing", "Simulate a circuit"),
                ("start/simulation/", "Simulate a circuit", "Find or create a part"),
                ("start/parts/", "Find or create a part", "Import a KiCad design or libraries"),
                ("start/projects/", "Import a KiCad design or libraries", "Use the CLI or connect an agent"),
                ("start/agents/", "Use the CLI or connect an agent", "Community and development")]
    for page, title, end in sections:
        text = excerpt(title, end)
        if page == "start/agents/":
            text = text.replace("With the Power IO copy above", "With the Power IO copy from [Get started](" + SITE_URL + "start/#explore-power-io)")
        document(page, title, "README.md", text)
    sitemap()
    print(f"Built {len(list(OUT.rglob('index.html')))} pages for {SHA[:7]} in {OUT}")


if __name__ == "__main__":
    main()
