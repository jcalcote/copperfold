"""Check the built Pages tree and exercise its branded interactive pages in Chrome."""
import json
import xml.etree.ElementTree as ET
from html.parser import HTMLParser
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import tomllib
from urllib.parse import urljoin, urlsplit, unquote

ROOT = Path(__file__).resolve().parents[1] / "target/pages"
BASE = "https://jcalcote.github.io/copperfold/"


class Index(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.ids = set()
        self.links = []
        self.feed(path.read_text(encoding="utf8"))

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.add(attrs["id"])
        for attr in ("src", "href"):
            if attrs.get(attr):
                self.links.append(attrs[attr])


def check_links():
    pages = {f.relative_to(ROOT).as_posix(): Index(f) for f in ROOT.rglob("*.html")}
    for page in ("index.html", "atlas/index.html", "progress/index.html", "download/index.html"):
        assert page in pages, page
    references = []
    for page, data in pages.items():
        for link in data.links:
            if link.startswith("data:"):
                continue
            url = urlsplit(urljoin(BASE + page, link))
            assert url.scheme == "https", (page, link)
            if url.hostname == "www.altium.com":
                references.append((page, link))
            if url.hostname != "jcalcote.github.io":
                continue
            assert url.path.startswith("/copperfold/"), (page, link)
            path = unquote(url.path.removeprefix("/copperfold/"))
            if (ROOT / path).is_dir():
                path += "index.html"
            assert (ROOT / path).is_file(), (page, link, path)
            if url.fragment:
                assert unquote(url.fragment) in pages[path].ids, (page, link)
    assert references == [("guide/index.html", "https://www.altium.com/documentation/altium-designer")], references
    print(f"{len(pages)} pages passed local asset, link, fragment and reference checks")


def check_metadata(live):
    namespace = "{http://www.sitemaps.org/schemas/sitemap/0.9}"
    xml = ET.parse(ROOT / "sitemap.xml")
    assert xml.getroot().tag == namespace + "urlset"
    locations = [item.text for item in xml.findall(f"{namespace}url/{namespace}loc")]
    pages = {BASE + p.relative_to(ROOT).as_posix().removesuffix("index.html"): p
             for p in ROOT.rglob("index.html")}
    assert sorted(locations) == sorted(pages), "Sitemap must list every page exactly once"
    titles, descriptions = set(), set()
    for url, path in pages.items():
        html = path.read_text(encoding="utf8")
        head = html.split("<body", 1)[0].split("<header>", 1)[0]
        assert re.findall(r'<link rel="canonical" href="([^"]+)">', head) == [url], path
        assert re.findall(r'<meta property="og:url" content="([^"]+)">', head) == [url], path
        title, = re.findall(r"<title>([^<]+)</title>", head)
        description, = re.findall(r'<meta name="description" content="([^"]+)">', head)
        assert "Copperfold EDA" in title and title not in titles, path
        assert description.strip() and description not in descriptions, path
        titles.add(title)
        descriptions.add(description)
        if url == BASE:
            data, = re.findall(r'<script type="application/ld\+json">(.*?)</script>', head)
            app = json.loads(data)
            assert app["@type"] == "SoftwareApplication" and app["softwareVersion"] == live
            assert app["url"] == BASE and app["downloadUrl"] == BASE + "download/"
    print(f"{len(pages)} canonical pages match the sitemap and have unique titles and descriptions")


def check_versions(live=None):
    def read(page):
        return (ROOT / page / "index.html").read_text(encoding="utf8")

    repo = Path(__file__).resolve().parents[1]
    readme = (repo / "README.md").read_text(encoding="utf8")
    dev = tomllib.loads((repo / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["package"]["version"]
    live = live or re.search(r"\[(\d+\.\d+\.\d+) developer preview\]", readme)[1]
    check_metadata(live)
    label = "PREVIEW" if live == dev else "DEVELOPMENT"
    assert f"{label} LIBRARY / {dev}" in read("atlas")
    assets = [url for url in Index(ROOT / "download/index.html").links if "/releases/download/" in url]
    targets = ("x86_64-unknown-linux-gnu.tar.gz", "x86_64-pc-windows-msvc.zip", "aarch64-apple-darwin.tar.gz")
    assert sorted(assets) == sorted(
        f"https://github.com/jcalcote/copperfold/releases/download/v{live}/copperfold-{live}-{target}"
        for target in targets
    ), assets
    assert f"../releases/{live}/" in read("download")
    assert f"../releases/{live}/" in read("releases")
    roadmap = read("roadmap")
    assert roadmap.count("Latest preview") == 1 and f'../releases/{live}/">{live}</a> · Latest preview' in roadmap
    for page in [ROOT / "guide/index.html", *sorted((ROOT / "start").rglob("index.html"))]:
        content = page.read_text(encoding="utf8")
        assert f">Download {live}</a>" in content, page
        assert (f"covers the {dev} development build" in content) == (dev != live), page
        assert not re.search(r"New in \d+\.\d+|\d+\.\d+\.\d+ (?:preview guide|visual catalog|development builds)", content), page
    parts = read("start/parts")
    assert 'href="../../atlas/"' in parts and 'href="../../atlas/#wizard"' in parts
    assert 'href="start/projects/"' in read("")
    assert f'href="releases/{live}/"' in read("")
    assert 'id="board-revision"' in read("progress") and "016-m14.md" in read("progress")
    assert 'id="try-a-board-revision"' in read("releases/0.16.0")
    assert 'id="scale-recovery"' in read("progress") and "015-m13.md" in read("progress")
    assert 'id="try-a-track-slide"' in read("releases/0.15.0")
    assert 'id="try-a-bulk-edit"' in read("releases/0.14.0")
    assert 'id="desktop-audit"' in read("progress") and "014-m15.md" in read("progress")
    assert "Help → Check for Updates…" in read("download")
    assert "Help → Installation &amp; Recovery…" in read("guide")
    assert 'id="migration"' in read("progress")
    assert "013-m12.md" in read("progress")
    projects = read("start/projects")
    assert "<h1>Import a KiCad design or libraries</h1>" in projects
    assert "KiCad Library Files" in projects and "KiCad Library Files" not in parts
    assert "Check a design and generate outputs" in projects
    assert 'href="../../start/projects/"' in parts
    assert 'docs/specs/library-import.md#convert-kicad-library-files"' in projects
    assert 'docs/specs/kicad-project-import.md"' in projects
    print(f"Preview {live} matches guides, atlas links, roadmap, downloads and release notes")


def check_interactions():
    chrome = shutil.which("google-chrome") or shutil.which("chromium")
    if not chrome:
        raise SystemExit("Chrome or Chromium is required")
    tests = {
        "index.html": """
        expect(document.querySelector('.switch [data-image="cm5-io"]'));
        for (const button of document.querySelectorAll('.switch button')) {
            button.click();
            const path = 'assets/' + button.dataset.image + '.png';
            expect(document.querySelector('#zoom').href.endsWith(path));
            expect(document.querySelector('#screen').src.endsWith(path));
            expect(document.querySelector('#cm5-credit').hidden === (button.dataset.image !== 'cm5-io'));
        }
        """,
        "atlas/index.html": """
        expect(document.querySelector('.cf-logo').onclick === null);
        const filterBox = document.querySelector('#filter');
        filterBox.value='relay';filterBox.dispatchEvent(new Event('input'));
        const visible = document.querySelectorAll('main article:not([hidden])');
        expect(visible.length>0 && visible.length<document.querySelectorAll('main article').length);
        document.querySelector('#launch').click();
        expect(!document.querySelector('#wizard').hidden);
        expect(document.querySelector('#stock').options.length>1);
        document.querySelector('#closeWizard').click();
        expect(document.querySelector('#wizard').hidden);
        """,
    }
    with tempfile.TemporaryDirectory() as temp:
        for page, script in tests.items():
            path = ROOT / page
            html = path.read_text(encoding="utf8")
            test = Path(temp) / "check.html"
            html = html.replace("<title>", f'<base href="{path.as_uri()}"><title>', 1)
            test.write_text(html.replace("</html>", """<script>
            const expect = condition => {if(!condition) throw Error('Site assertion failed')};
            """ + script + "document.title='Website passed';</script></html>"), encoding="utf8")
            result = subprocess.run([chrome, "--headless", "--disable-gpu", "--window-size=390,850",
                                     f"--user-data-dir={temp}/profile", "--dump-dom", test.as_uri()],
                                    capture_output=True, text=True, check=True, timeout=45)
            assert "<title>Website passed</title>" in result.stdout, page
            print(f"{page} browser checks passed")


if __name__ == "__main__":
    check_links()
    check_versions()
    check_interactions()
