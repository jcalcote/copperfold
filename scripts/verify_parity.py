"""Check the generated local and Pages reports without publishing anything."""
from pathlib import Path
import shutil
import subprocess
import tempfile

from parity import ROOT, inventory

# Exercise render and the click handlers in a disposable copy. No link is followed.
CHECKS = """
<script>
const expect = ok => {if (!ok) throw Error('Dashboard assertion failed')};
const shown = () => $('rows').children.length;
expect(shown() === EXPECTED_COUNT);
expect($('rule-rows').children.length===139);
$('rule-area').value='SCH';showRules();expect($('rule-rows').children.length===74);
$('rule-area').value='PCB';$('rule-query').value='DRC_DAISY_STUB';showRules();
expect($('rule-rows').children.length===1 && $('rule-rows').textContent.includes('PCB08'));
$('rule-status').value='Deferred';showRules();expect(!$('rule-rows').children.length);
$('rule-filter').reset();showRules();expect($('rule-rows').children.length===139);
expect($('history').querySelectorAll('.bar').length === audits.length + 1);
expect($('topics').children.length === areas.length);
expect(Boolean(commit) === EXPECTED_PUBLIC);
for(const anchor of document.links){
 const path=anchor.getAttribute('href');
 if (commit && (anchor.closest('.cf-top,.cf-foot') || ['../guide/','../roadmap/'].includes(path))) continue;
 if(path.startsWith('https://github.com/jcalcote/copperfold/issues/new') ||
    path==='https://github.com/jcalcote/copperfold/releases/latest')continue;
 expect(path.startsWith(base) && !path.slice(base.length).includes('../'));
}
for(const [i, link] of [...document.querySelectorAll('a.issue')].entries()){
 const url=new URL(link.href);
 expect(url.origin+url.pathname==='https://github.com/jcalcote/copperfold/issues/new');
 expect(url.searchParams.get('title').includes(entries[i][0]));
 expect(url.searchParams.get('body').includes(entries[i][1].name));
}
expect(document.querySelectorAll('a.issue').length===entries.length);
$('topics').querySelector('button').click();
expect(shown()===entries.filter(([,r])=>r.topic===areas[0]).length);
$('legend').querySelector('button').click();
expect(shown()===entries.filter(([,r])=>r.status===states[0]).length);
form.reset(); $('query').value=entries[0][0];render();expect(shown()===1);
form.reset(); $('status').value='open';render();expect(shown()===required.length-done);
form.reset();render();expect(shown()===entries.length);
document.title='Dashboard checks passed';
</script>
"""


def main():
    chrome = shutil.which("google-chrome") or shutil.which("chromium")
    if not chrome:
        raise SystemExit("Install Google Chrome or Chromium to check the dashboard")
    guide = (ROOT / "docs/for-altium-users.md").read_text(encoding="utf-8")
    assert guide.count("altium.com/") == 1
    assert "(https://www.altium.com/documentation/altium-designer)" in guide
    checks = CHECKS.replace("EXPECTED_COUNT", str(len(inventory())))
    with tempfile.TemporaryDirectory() as tmp:
        for name, public in [("parity.html", False), ("pages/progress/index.html", True)]:
            page = (ROOT / "target" / name).read_text(encoding="utf-8")
            assert "altium.com/" not in page
            test = Path(tmp) / "check.html"
            test.write_text(page.replace("</html>", checks.replace(
                "EXPECTED_PUBLIC", str(public).lower()) + "</html>"), encoding="utf-8")
            result = subprocess.run(
                [chrome, "--headless", "--disable-gpu", f"--user-data-dir={tmp}/browser",
                 "--dump-dom", test.as_uri()], capture_output=True, encoding="utf-8",
                timeout=45, check=True)
            assert "<title>Dashboard checks passed</title>" in result.stdout, name
            print(f"{name}: scope, history, filters, issue drafts and links passed")


if __name__ == "__main__":
    main()
