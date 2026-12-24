use super::*;
use std::io::Write;
pub(super) enum Dialog {
    Rename(bool, String),
    Options(bool, bool, u8),
    Wave(usize, Box<outputs::Editor>),
    Add(Option<Line>, bool),
    Import(Vec<u8>, String, Vec<Series>, usize),
    Export(usize, bool, String),
}
fn separator(ui: &mut egui::Ui, sep: &mut String) {
    ui.strong("Delimiter");
    ui.horizontal_wrapped(|ui| {
        for (name, value) in [
            ("Comma", ","),
            ("Semicolon", ";"),
            ("Tab", "\t"),
            ("Space", " "),
        ] {
            ui.radio_value(sep, value.into(), name);
        }
        studies::entry(ui, "Other", sep, 40.);
    });
}
fn byte(sep: &str) -> Result<u8> {
    ensure!(sep.len() == 1, "Enter one delimiter");
    Ok(sep.as_bytes()[0])
}
impl Editor {
    pub(super) fn import(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("CSV", &["csv", "tsv", "txt"])
            .pick_file()
        {
            if !path
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= sdf::MAX_BYTES)
            {
                self.message = "Missing or oversized CSV".into();
                return;
            }
            match std::fs::read(path) {
                Ok(bytes) => self.dialog = Some(Dialog::Import(bytes, ",".into(), vec![], 0)),
                Err(e) => self.message = e.to_string(),
            }
        }
    }
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut ok = false;
        let mut cancel = false;
        let response=crate::desktop::surface::dialog(ctx,"simulation data").show(ctx,|ui|{
   ui.set_width((ctx.content_rect().width()-60.).clamp(240.,505.));
   ui.heading(match &dialog{
    Dialog::Rename(true,_)=>"Edit Title",Dialog::Rename(false,_)=>"Edit Description",
    Dialog::Options(..)=>"Document Options",Dialog::Wave(..)=>"Edit Waveform",Dialog::Add(..)=>"Add Wave to Plot",
    Dialog::Import(..)=>"Import Data",Dialog::Export(..)=>"Export Data",
   });
   ui.separator();
   egui::ScrollArea::vertical().id_salt("dialog content").max_height((ctx.content_rect().height()-170.).max(125.)).show(ui,|ui|{
    if let Dialog::Options(similar,points,visible)=&mut dialog{
     ui.checkbox(similar,"Highlight Similar Waves");
     ui.checkbox(points,"Show Data Points");
     ui.horizontal_wrapped(|ui|{
      ui.label("Number of Plots Visible");
      for (i,name) in ["All","1","2","3","4"].into_iter().enumerate(){ui.selectable_value(visible,i as u8,name);}
     });
     ui.weak("All · overview only");
     return
    }
    let Some(c)=self.doc.charts.get(self.doc.active)else{cancel=true;return};
    match &mut dialog{
     Dialog::Rename(title,name)=>{if *title{ui.text_edit_singleline(name);}else{ui.text_edit_multiline(name);}}
     Dialog::Wave(i,editor)=>{
      let rows=c.lines.iter().map(|l|l.output.clone()).collect::<Vec<_>>();
      match c.lines[*i].source{
       Origin::Imported(_)=>ui.weak("Imported data · rename, change display or measure only"),
       Origin::Raw(p,_)|Origin::Expression(p)=>ui.weak(format!("{} · {}{}",c.title,c.run.prefix(),p+1))
      };
      editor.captured_form(ui,&c.run.setup,&rows);
     }
     Dialog::Add(selected,new)=>{
      ui.horizontal_wrapped(|ui|{
       ui.radio_value(new,true,"New Plot");
       if c.view.active!=0{ui.radio_value(new,false,format!("Plot {}",c.view.active));}
      });
      ui.strong("Source Data");
      if let Some(line)=selected{ui.label(format!("Selected · {}",line.output.name));}
      let mut item=|ui:&mut egui::Ui,line:Line,name:String|{
       if ui.selectable_label(*selected==Some(line.clone()),name).clicked(){*selected=Some(line)}
      };
      for (i,d) in c.imports.iter().enumerate(){item(ui,commands::import_line(c,i,1),format!("{} · {}",d.wave.name,d.pass));}
      for (i,p) in c.run.passes.iter().enumerate(){
       for (j,t) in p.traces.iter().enumerate(){
        item(ui,Line::raw(i,j,&t.label,1),format!("{} · {}{}",t.label,c.run.prefix(),i+1));
       }
      }
     }
     Dialog::Export(scope,complex,sep)=>{
      ui.horizontal_wrapped(|ui|{
       ui.strong("Waves to Export");
       for (i,name) in ["Chart · Plotted","Plot","Waveform","Chart · All"].into_iter().enumerate(){ui.radio_value(scope,i,name);}
      });
      ui.horizontal_wrapped(|ui|{ui.strong("Data to Export");ui.radio_value(complex,false,"Real");ui.radio_value(complex,true,"Complex");});
      ui.weak("Real exports displayed Y · Complex retains captured magnitude and phase in degrees where available");
      separator(ui,sep);
     }
     Dialog::Import(bytes,sep,series,page)=>{
      match *page{
       0=>{
        separator(ui,sep);
        ui.strong("Columns · preview");
        if let Ok(delim)=byte(sep){
         let mut r=csv::ReaderBuilder::new().delimiter(delim).has_headers(false).from_reader(bytes.as_slice());
         for row in r.records().take(6){
          match row{
           Ok(r)=>{ui.monospace(r.iter().take(12).map(|s|s.chars().take(25).collect::<String>()).collect::<Vec<_>>().join(" | "));}
           Err(e)=>{ui.colored_label(Color32::ORANGE,e.to_string());}
          }
         }
        }
       }
       1=>{
        ui.strong("Waveform Data");
        for s in series{ui.label(format!("{} · {} · {} samples · {}",s.wave.name,s.pass,s.wave.y.len(),if s.phase.is_empty(){"Real"}else{"Complex (magnitude / phase)"}));}
       }
       _=>{
        ui.strong("Valid Waveforms");
        ui.label("Rename if needed · imported sources are unlinked");
        for s in series{ui.text_edit_singleline(&mut s.wave.name);}
       }
      }
     }
     _=>()
    }
   });
   if !self.message.is_empty(){ui.colored_label(Color32::ORANGE,&self.message);}
   ui.separator();
   ui.horizontal(|ui|{
    let mut label="OK";
    if let Dialog::Import(_,_,_,page)=&mut dialog{
      if *page>0 && ui.button("Back").clicked(){*page-=1;self.message.clear()}
      label=if *page==2{"Finish"}else{"Next"}
    }
    ok=ui.button(label).clicked();
    cancel|=ui.button("Cancel").clicked();
   });
  });
        if cancel || response.should_close() {
            self.message.clear();
            return;
        }
        if ok {
            self.message.clear();
            match self.finish(&mut dialog) {
                Ok(true) => return,
                Ok(false) => (),
                Err(e) => self.message = format!("{e:#}"),
            }
        }
        self.dialog = Some(dialog);
    }
    fn finish(&mut self, dialog: &mut Dialog) -> Result<bool> {
        if let Dialog::Options(similar, points, visible) = dialog {
            self.checkpoint();
            self.doc.similar = *similar;
            self.doc.points = *points;
            self.doc.visible = *visible;
            return Ok(true);
        }
        let mut c = self.doc.charts[self.doc.active].clone();
        match dialog {
            Dialog::Rename(title, name) => {
                if *title {
                    ensure!(!name.trim().is_empty() && self.doc.charts.iter().enumerate().all(|(i,c)|i==self.doc.active||c.title.trim()!=name.trim()),"Enter a unique title");
                    c.title = name.trim().into();
                } else {
                    c.description.clone_from(name)
                }
            }
            Dialog::Wave(i, editor) => {
                let line = &mut c.lines[*i];
                let row = editor.draft.clone();
                if row.y != line.output.y || row.x != line.output.x {
                    let (Origin::Raw(pass, _) | Origin::Expression(pass)) = line.source else {
                        bail!("Imported source expressions are read only")
                    };
                    line.source = Origin::Expression(pass);
                    for cursor in &mut c.view.cursors {
                        if cursor.is_some_and(|x| x.line == *i) {
                            *cursor = None
                        }
                    }
                }
                line.output = row;
                c.view.active = line.output.plot;
            }
            Dialog::Add(selected, new) => {
                let mut line = selected.clone().context("Choose a waveform")?;
                line.output.plot = if *new { c.vacant()? } else { c.view.active };
                c.view.active = line.output.plot;
                c.view.selected = [c.lines.len()].into();
                c.lines.push(line)
            }
            Dialog::Import(bytes, sep, series, page) => {
                if *page == 0 {
                    let mut data = exchange::import(bytes, byte(sep)?)?;
                    for i in 0..data.len() {
                        data[i].wave.name = commands::unique(&c, &data[i].wave.name, &data[..i]);
                    }
                    *series = data;
                }
                if *page < 2 {
                    *page += 1;
                    return Ok(false);
                }
                ensure!(
                    c.imports.len() + series.len() <= 4096,
                    "Too many imported series"
                );
                for d in series.iter_mut() {
                    d.wave.name = d.wave.name.trim().to_string()
                }
                for (i, d) in series.iter().enumerate() {
                    let name = d.wave.name.trim();
                    ensure!(
                        !name.is_empty() && commands::unique(&c, name, &series[..i]) == name,
                        "Enter unique names"
                    );
                }
                c.imports.extend(series.iter().cloned().map(Arc::new));
                self.commit(c)?;
                self.message = format!("Imported {} series · Wave → Add Wave", series.len());
                return Ok(true);
            }
            Dialog::Export(scope, complex, sep) => {
                self.data_ready()?;
                let current = self.data.as_ref().unwrap();
                let series = match *scope {
                    0 => current.clone(),
                    1 => current
                        .iter()
                        .zip(&c.lines)
                        .filter(|(_, l)| l.output.plot == c.view.active)
                        .map(|(s, _)| s.clone())
                        .collect(),
                    2 => {
                        ensure!(c.view.selected.len() == 1, "Select one wave");
                        vec![current[*c.view.selected.first().unwrap()].clone()]
                    }
                    _ => {
                        let mut all = current.clone();
                        for (p, pass) in c.run.passes.iter().enumerate() {
                            for k in 0..pass.traces.len() {
                                if !c.lines.iter().any(|l| l.source == Origin::Raw(p, k)) {
                                    all.push(c.run.raw(p, k)?)
                                }
                            }
                        }
                        for (i, src) in c.imports.iter().enumerate() {
                            if !c.lines.iter().any(|l| l.source == Origin::Imported(i)) {
                                all.push((**src).clone());
                            }
                        }
                        all
                    }
                };
                let bytes = exchange::export(&series, *complex, byte(sep)?)?;
                let Some(mut path) = rfd::FileDialog::new()
                    .set_file_name("waves.csv")
                    .add_filter("CSV", &["csv"])
                    .save_file()
                else {
                    return Ok(false);
                };
                if path.extension().is_none() {
                    path.set_extension("csv");
                }
                ensure!(
                    path.extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("csv")),
                    "Choose a .csv file"
                );
                let mut f =
                    tempfile::NamedTempFile::new_in(path.parent().context("Missing directory")?)?;
                f.write_all(&bytes)?;
                f.as_file().sync_all()?;
                f.persist(path)?;
                self.message = "Export complete".into();
                return Ok(true);
            }
            _ => (),
        }
        self.commit(c)?;
        Ok(true)
    }
}
