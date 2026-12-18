"""Check the built Pages tree and exercise its branded interactive pages in Chrome."""
from html.parser import HTMLParser
from pathlib import Path
import shutil
import subprocess
import tempfile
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


def check_interactions():
    chrome = shutil.which("google-chrome") or shutil.which("chromium")
    if not chrome:
        raise SystemExit("Chrome or Chromium is required")
    tests = {
        "index.html": """
        for (const button of document.querySelectorAll('.switch button')) {
            button.click();
            const path = 'assets/' + button.dataset.image + '.png';
            expect(document.querySelector('#zoom').href.endsWith(path));
            expect(document.querySelector('#screen').src.endsWith(path));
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
    check_interactions()
