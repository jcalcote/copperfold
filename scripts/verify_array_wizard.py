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
    document.querySelector('button[onclick*="pcb"]').click();
    const batch=document.querySelector('#batchKind');
    check(batch.options.length===11,'batch templates');
    for(const key of ['radial','chip_calc','soic_calc']){
        batch.value=key; batch.onchange();
        const csv=document.querySelector('#batchCsv').textContent;
        check(csv.startsWith('package_v1,') && csv.includes('\\n'+key+','),'CSV '+key);
        check(csv.includes(',all,')===(key!=='radial'),'density defaults');
    }
    const can=document.getElementById('canSize'), result=document.getElementById('canResult');
    for(const [i,word] of ['Fits','Height','Neighbor'].entries()){
      can.selectedIndex=i; can.onchange();
      check(result.textContent.includes(word),'can '+i);
      check(document.querySelectorAll('.canView:not([hidden]) svg').length===1,'can preview');
    }
    const spacing=document.getElementById('canPitch'), side=document.getElementById('canSide');
    can.selectedIndex=0;
    for(const value of ['',0,10.01,21]){
      spacing.value=value;spacing.oninput();
      check(side.hidden && result.textContent.includes('Check'),'invalid can spacing '+value);
    }
    spacing.value=11;spacing.oninput();
    check(!side.hidden && result.textContent.includes('Fits'),'can recovery');
    const bodySelect=document.getElementById('bodySelect'), bodyCanvas=document.getElementById('bodyCanvas');
    check(bodySelect.options.length===16,'body samples');
    for(let i=0;i<16;i++){
        bodySelect.selectedIndex=i;bodySelect.onchange();
        const pixels=bodyCanvas.getContext('2d').getImageData(0,0,bodyCanvas.width,bodyCanvas.height).data;
        check(pixels.some((v,j)=>j%4===0&&v>65&&v<190),'body render '+i);
        check(document.getElementById('bodySize').textContent.includes('mm'),'body dimensions');
    }
    document.getElementById('bodyFront').click();
    const group=document.getElementById('sizingGroup'), density=document.getElementById('densityLevel');
    for (const [i,width] of [1024,924,824,633,593,553].entries()) {
        group.selectedIndex=Math.floor(i/3);density.selectedIndex=i%3;density.onchange();
        const chosen=document.querySelectorAll('.densityCase:not([hidden])');
        check(chosen.length===1 && +chosen[0].dataset.width===width && chosen[0].querySelector('svg'), 'sizing '+i);
    }
    const physical=document.getElementById('physicalChoice');
    check(physical.options.length===13,'package sample count');
    for (const [i,label] of [...physical.options].entries()){
        physical.selectedIndex=i; physical.onchange();
        const view=document.querySelectorAll('#physical .physicalView:not([hidden])');
        check(view.length===1 && view[0].querySelector('svg') && view[0].textContent.includes(label.text.split(' · ')[1]),label.text);
    }
    const limit=document.getElementById('physicalLimit');
    limit.value=.5;limit.oninput();
    check(document.getElementById('physicalResult').textContent.includes('Exceeds'),'physical height check');
    check(document.querySelectorAll('article.package:not([hidden]) svg').length===8,'package examples');
    const visible=()=>[...document.querySelectorAll('article.pattern:not([hidden])')];
    check(visible().length===22,'footprint group count');
    const row=document.getElementById('Row2').closest('article');
    check(row===document.getElementById('Row20').closest('article'),'shared header card');
    const sizes=row.querySelector('select');
    sizes.value='Row12';sizes.onchange();
    check(row.querySelector('.diagram.active').id==='Row12','size selector');
    row.querySelector('.customize').click();
    check(document.querySelectorAll('#board text').length===12,'customize selected size');
    document.getElementById('closeWizard').click();
    document.querySelector('a[href="#Row4"]').click();
    check(row.querySelector('.diagram.active').id==='Row4','package link');
    const filter=document.getElementById('filter');
    filter.value='row16';filter.oninput();
    check(visible().length===1&&row.querySelector('.diagram.active').id==='Row16','search by preset');
    document.getElementById('launch').click();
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
    const switchBank=i=>document.querySelectorAll('#tabs button')[i].click();
    const blocked=label=>check(!document.getElementById('recipe').value &&
        document.getElementById('error').textContent.includes(label) &&
        !document.getElementById('board').childElementCount,'invalid draft '+label);
    input('x_um','');
    switchBank(1);
    blocked('Array 1');
    input('x_um',2);
    blocked('Center X');
    switchBank(0);
    check(document.getElementById('array-x_um').value==='','retain blank center');
    input('x_um',0);
    check(JSON.parse(document.getElementById('recipe').value)[1].x_um===2000,'bank recovery');
    document.querySelectorAll('#templates button')[6].click();
    input('ring_um',0);
    input('shape','rectangle');
    blocked('Radius');
    check(document.getElementById('array-ring_um').value==='0','retain zero radius');
    input('ring_um',5);
    check(JSON.parse(document.getElementById('recipe').value)[0].shape==='rectangle','shape recovery');
    input('ring_um',0);
    [...document.querySelectorAll('#tabs button')].find(b=>b.textContent==='Grid').click();
    check(hint.textContent.includes('Discarded invalid Radius'),'removed field warning');
    document.querySelectorAll('#templates button')[6].click();
    for(const [key,bad,good] of [['ring_um',0,5],['x_um','',0],['spacing_mdeg',1.0001,0]]){
        input(key,bad);
        check(!document.getElementById('recipe').value && document.getElementById('error').textContent &&
              !document.getElementById('board').childElementCount,'invalid '+key);
        input(key,good);
        check(document.getElementById('recipe').value,'recover '+key);
    }
    input('spacing_mdeg',-45);
    check(Math.abs(layout(arrays)[2].y+5000)<0.001,'clockwise');
    const recipe=document.getElementById('recipe'),failure=document.getElementById('error');
    const toggle=(k,value)=>{const el=document.getElementById('array-'+k);el.checked=value;el.oninput()};
    toggle('rotate_items',true);
    input('omit','1');
    check(!recipe.value&&failure.textContent.includes('Site 2'),'rotated rectangular first');
    toggle('rotate_items',false);
    input('omit','9');
    check(!recipe.value&&failure.textContent.includes('omitted'),'invalid omission');
    input('omit','3');
    const exported=layout(JSON.parse(recipe.value));
    check(exported.map(p=>p.name).join()==='1,2,4,5,6,7,8'&&exported[3].x===-5000,'ring recovery');
    input('names','A B C D E F G');
    check(layout(JSON.parse(recipe.value))[2].name==='C','populated rank');
    load([{...stock.Row2[0],names:'2 1'}]);
    const line=document.querySelector('#board line');
    check((+line.getAttribute('x1') + +line.getAttribute('x2'))/2===1270,'renamed terminal');
    load([{...stock.Row2[0],columns:3,rows:3,names:'2 3 4 5 1 6 7 8 9'}]);
    check(!document.querySelector('#board line')&&failure.textContent.includes('omitted')&&recipe.value,'interior warning');
    for(const mode of ['bga','names','non_plated']){
        load([{...stock.Row2[0]},{...stock.Row2[0],y_um:3000,first:'3'}]);
        input('first','あいうえおかき');
        input('step',-1);
        check(!recipe.value,'invalid automatic numbering');
        if(mode==='bga')toggle('bga',true);
        else if(mode==='names')input('names','A B');
        else input('mount',mode);
        const repaired=JSON.parse(recipe.value)[0];
        check(repaired.step===1&&repaired.first==='1',mode+' numbering recovery');
    }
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
    input('columns',3);
    for(const names of ['2 1 3','A2 A1 A3']){
        input('names',names);
        const tip=artwork(layout(arrays),arrays[0].body).silk.at(-1)[1];
        check(tip[0]===0&&tip[1]>1750,'vertical mark '+names);
    }
    input('rows',3);
    input('names','2 3 4 5 1 6 7 8 9');
    check(!recipe.value&&document.getElementById('error').textContent.includes('No clear path'),'enclosed mark');
    setBody('mark','none');
    check(recipe.value,'remove enclosed mark');
    const guided=document.getElementById('guides');
    for(const model of GUIDE_DATA){
        guided.value=model.label;guided.onchange();
        const pads=layout(arrays),art=artwork(pads,arrays[0].body);
        check(document.getElementById('recipe').value&&pads.length===model.pads.length,model.label);
        const close=(a,b)=>check(Math.abs(a-b*0.00254)<0.025,model.label+' '+a+' vs '+b*0.00254);
        pads.forEach(({name,x,y,w,h,d},i)=>{
            check(name===model.pads[i][0],model.label);
            [x,y,w,h,d].forEach((v,j)=>close(v,model.pads[i][j+1]));
        });
        const paths=[art.assembly,art.courtyard,...art.silk];
        check(paths.length===model.silk.length+2,model.label);
        [model.assembly,model.courtyard,...model.silk].forEach((path,i)=>{
            check(paths[i].length===path.length,model.label);
            path.forEach(({x,y},j)=>{close(paths[i][j][0],x);close(paths[i][j][1],y)});
        });
        document.querySelector('#tabs button').click();
        check(!arrays[0].guide&&layout(arrays).length===pads.length,'manual');
    }
    guided.value="TSSOP";guided.onchange();
    input('pitch_y_um',0.8);input('height_um',0.4);
    const edited=arrays[0],tip=artwork(layout(arrays),edited.body).silk.at(-1)[1];
    check(edited.body.width_um===4400&&edited.body.height_um===5900,'TSSOP housing');
    check(Math.abs(tip[0]+4125)<0.025&&tip[1]===2400,'TSSOP native mark clearance');
    guided.value="Pin header";guided.onchange();input("columns",6);
    check(arrays[0].body.width_um===15240,"nominal width");
    setBody("width_um",16);input("columns",7);
    check(arrays[0].body.width_um===16000,"measured width");
    document.documentElement.dataset.verified='yes';
    """.replace("EXPECTED", json.dumps(expected)).replace("GUIDE_DATA", json.dumps(data["guides"]))
    # Inject only in the wizard closure, not the preceding CSV demo.
    before, after = render(data).rsplit("})();", 1)
    html = before + "window.addEventListener('load',()=>{" + test + "});})();" + after
    with tempfile.TemporaryDirectory() as tmp:
        page = Path(tmp) / "test.html"
        page.write_text(html, encoding="utf8")
        run = subprocess.run([chrome, "--headless", "--disable-gpu", "--dump-dom",
                              "--enable-logging=stderr", f"--user-data-dir={tmp}/profile", page.as_uri()],
                             capture_output=True, text=True, timeout=45, check=True)
        assert 'data-verified="yes"' in run.stdout, run.stderr[-1600:]
    print(f"Wizard matched {len(expected)} native presets, 10 guided packages with artwork, extended arrays and recovery.")


if __name__ == "__main__":
    main()
