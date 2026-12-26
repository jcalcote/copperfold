"""Check the generated local and Pages reports without publishing anything."""
import json
import os
import select
import shutil
import subprocess
import tempfile

from parity import ROOT, findings, inventory

# Exercise render and the click handlers in a disposable profile. No link is followed.
CHECKS = """
(async () => {
const expect = ok => {if (!ok) throw Error('Dashboard assertion failed')};
const shown = () => $('rows').children.length;
expect(shown() === EXPECTED_COUNT);
expect($('rule-rows').children.length===139);
expect($('history').querySelectorAll('.bar').length === audits.length + 1);
expect($('topics').children.length === areas.length);
expect(Boolean(commit) === EXPECTED_PUBLIC);
for(const anchor of document.links){
 const path=anchor.getAttribute('href');
 if(path==='#findings'){
  expect(anchor.closest('#migration') && $('findings'));
  continue;
 }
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
const input=(id,value)=>{
 $(id).value=value;
 $(id).dispatchEvent(new Event('input',{bubbles:true}));
};
const tick=()=>new Promise(resolve=>setTimeout(resolve,0));
const list=$('finding-list');
expect(findings.length===EXPECTED_FINDINGS && list.children.length===findings.length);
for(const file of ['finding-roadmap','deferred-capabilities']){
 expect($('findings').querySelector('a[href="'+base+'docs/plans/'+file+'.md"]'));
}
for(const [i,row] of findings.entries()){
 const item=list.children[i];
 for(const value of [row.id,row.task,row.area,row.kind,row.need,row.size,row.milestone,
                     row.impact,row.owner,row.closure,...row.prerequisites]){
  expect(item.textContent.includes(value));
 }
 const refs=item.querySelectorAll('a');
 expect(refs.length===row.evidence.length && refs.length>0);
 row.evidence.forEach(([label,path],j)=>{
  expect(refs[j].textContent===label && refs[j].getAttribute('href')===base+path.slice(3));
 });
}
if(findings.length){
 const sample=findings[Math.floor(findings.length/2)];
 let matches=findings;
 for(const field of ['area','kind','need','size','milestone']){
  const value=sample[field], id='finding-'+field;
  input(id,value);
  if(['area','milestone'].includes(field)){
   const count=findings.filter(r=>r[field]===value).length;
   expect($(id).selectedOptions[0].textContent===value+' ('+count+')');
  }
  matches=matches.filter(r=>r[field]===value);
  expect(list.children.length===matches.length);
 }
 for(const term of [sample.task,sample.title,sample.impact,sample.id.toLowerCase()]){
  input('finding-query',term);
  const count=matches.filter(r=>[r.task,r.title,r.id,r.impact].some(t=>t.toLowerCase().includes(term.toLowerCase()))).length;
  expect(list.textContent.includes(sample.id) && list.children.length===count);
  expect($('finding-count').textContent===count+' of '+findings.length+' open findings');
 }
 expect(list.children.length===1);
 list.querySelector('summary').click();
 expect(list.querySelector('details').open);
}
input('finding-query','impossible DC-9999999999');
expect(!list.children.length && $('finding-count').textContent==='0 of '+findings.length+' open findings. No matches.');
$('topics').querySelector('button').click();
await tick();
expect(shown()===entries.filter(([,r])=>r.topic===areas[0]).length);
$('legend').querySelector('button').click();
await tick();
expect(shown()===entries.filter(([,r])=>r.status===states[0]).length);
input('status','open');expect(shown()===required.length-done);
input('status','');input('query',entries[0][0]);expect(shown()===1);
input('query','RUL-004');expect(shown()>0 && shown()<entries.length);
document.querySelector('#rules summary').click();
input('rule-area','SCH');expect($('rule-rows').children.length===74);
input('rule-area','PCB');input('rule-query','DRC_DAISY_STUB');
expect($('rule-rows').children.length===1 && $('rule-rows').textContent.includes('PCB08'));
input('rule-status','Deferred');expect(!$('rule-rows').children.length);
return shown();
})()
"""


# Chrome's native activation can run reset microtasks before restoring defaults.
# JavaScript button.click() keeps a script on the stack and masks that ordering.
def verify_dashboard(chrome, tmp, page, checks, total):
    # Pass Chrome DevTools protocol messages on descriptors 3 and 4, without a server.
    command = ['sh', '-c', 'exec "$@" 3<&0 4>&1 >/dev/null', 'sh', chrome,
               '--headless', '--disable-gpu', f'--user-data-dir={tmp}/browser',
               '--remote-debugging-pipe', '--disable-back-forward-cache', 'about:blank']
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL) as browser:
        session = {}
        pending = bytearray()

        def send(method, wait_load=False, **params):
            nonlocal pending
            packet = dict(id=1, method=method, params=params, **session)
            browser.stdin.write(json.dumps(packet).encode() + b'\0')
            browser.stdin.flush()
            while True:
                while 0 not in pending:
                    if not select.select([browser.stdout], [], [], 45)[0]:
                        raise TimeoutError(method)
                    chunk = os.read(browser.stdout.fileno(), 65536)
                    if not chunk:
                        raise RuntimeError(f'Chrome stopped during {method}')
                    pending.extend(chunk)
                message, _, pending = pending.partition(b'\0')
                reply = json.loads(message)
                if wait_load and reply.get('method') == 'Page.loadEventFired':
                    return
                if 'id' in reply:
                    if 'error' in reply:
                        raise RuntimeError(reply['error'])
                    if not wait_load:
                        return reply['result']

        def evaluate(expression):
            reply = send('Runtime.evaluate', expression=expression, awaitPromise=True,
                         returnByValue=True)
            if 'exceptionDetails' in reply:
                raise AssertionError(reply['exceptionDetails'])
            return reply['result']['value']

        try:
            target = send('Target.createTarget', url='about:blank')
            session.update(send('Target.attachToTarget', **target, flatten=True))
            send('Page.enable')
            send('Page.navigate', url=page.as_uri(), wait_load=True)
            filtered = evaluate(checks)
            send('Emulation.setDeviceMetricsOverride', width=360, height=760, mobile=False, deviceScaleFactor=1)
            for selector in ('#finding-filter', '#rule-filter', '#detail'):
                if selector != '#detail':
                    expected = [139, filtered, '', 'RUL-004']
                else:
                    # Workflow reset must leave an active check filter intact.
                    evaluate("document.getElementById('rule-area').value='SCH'; "
                             "$('rule-area').dispatchEvent(new Event('input',{bubbles:true}))")
                    expected = [74, total, 'SCH', '']
                point = evaluate(f'''(() => {{
                    const button=document.querySelector('{selector} button[type=reset]');
                    button.scrollIntoView({{block:'center'}});
                    const rect=button.getBoundingClientRect();
                    return {{x:rect.x+rect.width/2,y:rect.y+rect.height/2}};
                }})()''')
                for event in ('mousePressed', 'mouseReleased'):
                    send('Input.dispatchMouseEvent', type=event, button='left', clickCount=1, **point)
                if selector == '#finding-filter':
                    assert evaluate('''new Promise(resolve=>setTimeout(()=>resolve(
                        $('finding-list').children.length===findings.length &&
                        $('finding-list').scrollWidth<=$('finding-list').clientWidth &&
                        $('findings').scrollWidth<=$('findings').clientWidth &&
                        [...$('finding-filter').elements].every(el=>!el.value) &&
                        $('query').value==='RUL-004' && $('rule-status').value==='Deferred'
                    ),0))'''), (page, selector)
                    send('Emulation.clearDeviceMetricsOverride')
                    continue
                actual = evaluate('''new Promise(resolve=>setTimeout(()=>resolve([
                    $('rule-rows').children.length,$('rows').children.length,
                    $('rule-area').value,$('query').value,$('rule-query').value,$('rule-status').value,
                    $('rule-count').textContent,$('count').textContent
                ]),0))''')
                expected.extend(['', '', f'{expected[0]} of 139 reference entries',
                                 f'{expected[1]} of {total} tasks'])
                assert actual == expected, (page, selector, actual, expected)

            # Rebuild from history with real edits so Chrome restores both forms.
            for field, text in [('query', 'RUL-004'), ('rule-query', 'ERC_BUS')]:
                evaluate(f"$('{field}').focus(); true")
                send('Input.insertText', text=text)
            snapshot = """new Promise(resolve=>setTimeout(()=>resolve([
                $('query').value,$('rule-query').value,$('rule-area').value,
                $('rows').children.length,$('rule-rows').children.length,
                $('count').textContent,$('rule-count').textContent
            ]),0))"""
            before = evaluate(snapshot)
            assert before[:4] == ['RUL-004', 'ERC_BUS', 'SCH', filtered] and before[4] < 74, before
            history = send('Page.getNavigationHistory')
            entry = history['entries'][history['currentIndex']]
            send('Page.navigate', url='about:blank', wait_load=True)
            send('Page.navigateToHistoryEntry', entryId=entry['id'], wait_load=True)
            after = evaluate(snapshot)
            assert after == before, (page, 'Back', before, after)
        finally:
            session.clear()
            send('Browser.close')


def main():
    chrome = shutil.which("google-chrome") or shutil.which("chromium")
    if not chrome:
        raise SystemExit("Install Google Chrome or Chromium to check the dashboard")
    guide = (ROOT / "docs/for-altium-users.md").read_text(encoding="utf-8")
    assert guide.count("altium.com/") == 1
    assert "(https://www.altium.com/documentation/altium-designer)" in guide
    total = len(inventory())
    checks = CHECKS.replace("EXPECTED_COUNT", str(total))
    checks = checks.replace("EXPECTED_FINDINGS", str(len(findings())))
    with tempfile.TemporaryDirectory() as tmp:
        for name, public in [("parity.html", False), ("pages/progress/index.html", True)]:
            page = ROOT / "target" / name
            assert "altium.com/" not in page.read_text(encoding="utf-8")
            verify_dashboard(chrome, tmp, page,
                             checks.replace('EXPECTED_PUBLIC', str(public).lower()), total)
            print(f"{name}: scope, history, findings, filters, issue drafts and links passed")


if __name__ == "__main__":
    main()
