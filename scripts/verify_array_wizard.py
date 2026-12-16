"""Compare the offline preview with native generic geometry using headless Chromium."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

from generic_catalog import ROOT, render


def main():
    chrome = next((shutil.which(name) for name in ("google-chrome", "chromium", "chromium-browser")
                   if shutil.which(name)), None)
    if not chrome:
        raise SystemExit("Install Chromium or Google Chrome to verify the interactive atlas")
    source = subprocess.check_output(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                                      "--example", "catalog_geometry"], cwd=ROOT)
    data = json.loads(source)
    # Read rendered centers in PCB coordinates. Outputs are rounded to the native
    # grid (2.54 nm), so permit a difference of 0.002 micrometers.
    expected = {name: [[n, x*0.00254, y*0.00254, w*0.00254, h*0.00254, drill*0.00254]
                       for n, x, y, w, h, drill, _ in model["pads"]]
                for name, model in data["patterns"].items() if model["array"]}
    test = """
    document.getElementById('launch').click();
    const select = document.getElementById('stock');
    const check = (condition, label) => {if (!condition) throw Error(label)};
    for (const [key, values] of Object.entries(EXPECTED)) {
        select.value = key;
        select.onchange();
        const pads = layout(arrays);
        check(pads.length === values.length, key);
        pads.forEach(({name,x,y,w,h,d},i) => {
            check(name === values[i][0],key);
            [x,y,w,h,d].forEach((v,j)=>check(Math.abs(v-values[i][j+1])<0.002,key));
        });
    }
    document.querySelectorAll('#templates button')[1].click();
    check(document.querySelectorAll('#board text').length===10, 'preset');
    const input = (k,v) => {
        const el = document.getElementById('array-'+k);
        el.value=v; el.oninput();
    };
    input('shape','circle');
    const copper = () => document.querySelectorAll('#board rect[fill="#e8a06b"]')[1];
    const round = copper().outerHTML;
    input('shape','obround');
    const hint = document.getElementById('shapeHint');
    check(hint.textContent.includes('circle') && copper().outerHTML===round,'equal oval');
    input('height_um',2.2);
    check(!hint.textContent && copper().getAttribute('height')==='2200' &&
          2*copper().getAttribute('rx')===Number(copper().getAttribute('width')),'elongated oval');
    const pitch = document.getElementById('array-pitch_x_um');
    pitch.value=1.27; pitch.oninput();
    check(document.getElementById('error').textContent.includes('overlap'),'overlap');
    pitch.value=2; pitch.oninput();
    check(JSON.parse(document.getElementById('recipe').value)[0].pitch_x_um===2000,'pitch');
    document.querySelectorAll('#templates button')[5].click();
    check(document.querySelectorAll('#board text').length===8,'banks');
    document.querySelectorAll('#templates button')[6].click();
    input('spacing_mdeg',-45);
    check(Math.abs(layout(arrays)[2].y+5000)<0.001,'clockwise');
    document.querySelectorAll('#templates button')[7].click();
    const stagger=layout(arrays);
    check(stagger.length===10&&stagger[0].name==='A2'&&stagger[3].name==='B1'&&stagger[3].x===-2540,'stagger');
    load([{...stock.Row2[0]}]);
    document.querySelector("#fields button").click();
    const setBody=(k,v)=>{const el=document.getElementById("body-"+k);el.value=v;el.oninput()};
    setBody("x_um",1);
    check(document.querySelectorAll("#board polyline").length===8,"offset housing");
    setBody("clearance_um",5);
    check(!document.getElementById("recipe").value,"invalid silk");
    setBody("clearance_um",0.2);
    check(JSON.parse(document.getElementById("recipe").value)[0].body.x_um===1000,"recovery");
    document.documentElement.dataset.verified='yes';
    """.replace("EXPECTED", json.dumps(expected))
    html = render(data).replace("})();", "window.addEventListener('load',()=>{" + test + "});})();")
    with tempfile.TemporaryDirectory() as tmp:
        page = Path(tmp) / "test.html"
        page.write_text(html, encoding="utf8")
        run = subprocess.run([chrome, "--headless", "--disable-gpu", "--dump-dom",
                              "--enable-logging=stderr", f"--user-data-dir={tmp}/profile", page.as_uri()],
                             capture_output=True, text=True, timeout=45, check=True)
        assert 'data-verified="yes"' in run.stdout, run.stderr[-1600:]
    print(f"Wizard matched {len(expected)} native presets, overlap recovery and two banks.")


if __name__ == "__main__":
    main()
