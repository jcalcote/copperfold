//! One host-selected job. Neither stdio tool accepts paths or patches.
use super::{publication::*, *};
use eda_engine::kicad_project::{
    PcbOptions, SchematicOptions, batch, configure_schematic, remap_layers,
};
use rmcp::{
    ErrorData as McpError, ServerHandler,
    model::*,
    service::{RequestContext, RoleServer, ServiceExt},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Job {
    version: u32,
    items: Vec<Item>,
}
#[derive(Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    #[default]
    Auto,
    Standalone,
    SchematicsOnly,
}
#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Item {
    source: PathBuf,
    destination: PathBuf,
    mode: Mode,
    libraries: Vec<PathBuf>,
    prior_project: String,
    log: record::Options,
    #[serde(deserialize_with = "present")]
    schematic: Option<SchematicOptions>,
    #[serde(deserialize_with = "present")]
    pcb: Option<PcbOptions>,
    #[serde(deserialize_with = "present")]
    layers: Option<Vec<eda_model::Layer>>,
    accept_layers: bool,
    accept_microvias: bool,
    repair: bool,
}
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

struct Grant {
    file: PathBuf,
    bytes: Vec<u8>,
    job: Job,
    anchors: Vec<(PathBuf, PathBuf, u64)>,
}
fn anchor(path: &Path) -> Result<(PathBuf, PathBuf, u64)> {
    let resolved = path
        .canonicalize()
        .with_context(|| format!("Check local path {}", path.display()))?;
    let id = eda_session::ipc::file_identity(&same_file::Handle::from_path(path)?);
    Ok((path.into(), resolved, id))
}
impl Grant {
    fn open(file: &Path) -> Result<Self> {
        let file = file.canonicalize()?;
        ensure!(file.is_file(), "Choose a local migration job file");
        let bytes = fs::read(&file)?;
        let mut job: Job = serde_json::from_slice(&bytes)?;
        // Serde also supports structs encoded as positional sequences. Only
        // named option objects are part of the migration contract.
        let raw: Value = serde_json::from_slice(&bytes)?;
        ensure!(
            raw.is_object()
                && raw["items"]
                    .as_array()
                    .is_some_and(|items| items.iter().all(|row| row.is_object()
                        && ["log", "schematic", "pcb"]
                            .iter()
                            .all(|key| row.get(key).is_none_or(Value::is_object)))),
            "Expected named migration job, item and option objects"
        );
        ensure!(
            job.version == 1 && !job.items.is_empty(),
            "Choose version 1 and at least one item"
        );
        let root = file.parent().context("Missing job directory")?;
        let mut anchors = vec![];
        let count = job.items.len();
        for item in &mut job.items {
            for path in std::iter::once(&mut item.source)
                .chain(&mut item.libraries)
                .chain([&mut item.destination])
            {
                if path.as_os_str().is_empty() {
                    continue;
                }
                let text = path.to_str().context("Choose UTF-8 paths")?;
                ensure!(
                    !text.starts_with("//")
                        && !text.starts_with(r"\\")
                        && !text.contains(char::is_control),
                    "Use local paths"
                );
                *path = root.join(&*path);
                anchors.push(anchor(
                    path.parent()
                        .context("Choose a local file or project folder")?,
                )?);
            }
            ensure!(
                !item.source.as_os_str().is_empty() || count == 1 && !item.libraries.is_empty(),
                "Provide each source or one library-only job"
            );
        }
        Ok(Self {
            file,
            bytes,
            job,
            anchors,
        })
    }
    fn verify(&self) -> Result<()> {
        ensure!(
            fs::read(&self.file)? == self.bytes,
            "Job changed. Restart with the intended job and analyze again."
        );
        for expected in &self.anchors {
            ensure!(
                anchor(&expected.0)? == *expected,
                "Parent moved or changed at {}. Restart and analyze again.",
                expected.0.display()
            );
        }
        Ok(())
    }
    fn groups(&self) -> Result<Vec<batch::Group>> {
        let items = &self.job.items;
        if items[0].source.as_os_str().is_empty() {
            return Ok(vec![batch::Group {
                index: 0,
                board: None,
                members: vec![0],
                files: Default::default(),
            }]);
        }
        let groups = batch::groups(
            &items
                .iter()
                .map(|i| (i.source.clone(), i.mode == Mode::Standalone))
                .collect::<Vec<_>>(),
        )?;
        for (index, item) in items.iter().enumerate() {
            if !groups.iter().any(|g| g.index == index) {
                let expected = Item {
                    source: item.source.clone(),
                    ..Default::default()
                };
                ensure!(
                    serde_json::to_value(item)? == serde_json::to_value(expected)?,
                    "Row {index} belongs to another design. Supply only its source, or use standalone to configure it separately."
                );
            }
        }
        Ok(groups)
    }
    fn prepare(&self, group: &batch::Group) -> Result<Plan> {
        let index = group.index;
        let item = &self.job.items[index];
        ensure!(
            !item.destination.as_os_str().is_empty(),
            "Choose a new destination for row {index}"
        );
        let target = Target::new(&item.destination)?;
        let design = (!item.source.as_os_str().is_empty()).then_some(item.source.as_path());
        let only = item.mode == Mode::SchematicsOnly;
        ensure!(
            !only || design.is_some_and(|p| Input::detect(p).ok() == Some(Input::Project)),
            "schematics_only requires a project"
        );
        ensure!(
            design.is_some() || item.mode == Mode::Auto && item.prior_project.is_empty(),
            "Remove design options from the library-only job"
        );
        for lib in &item.libraries {
            ensure!(
                lib.is_file() && !lib.is_symlink(),
                "Select a regular library file at {}",
                lib.display()
            )
        }
        let prior = if item.prior_project.is_empty() {
            Prior::Automatic
        } else {
            Prior::Named(&item.prior_project)
        };
        let mut preview =
            Preview::group(design, group.board.as_deref(), only, &item.libraries, prior)?;
        if let Some(options) = item.schematic {
            ensure!(
                preview.report.schematic.is_some(),
                "Remove schematic settings from a job without a schematic"
            );
            (preview.state, preview.report) =
                configure_schematic(&preview.state, &preview.report, options)?;
        }
        if preview.report.board_summary.is_some() {
            if let Some(layers) = &item.layers {
                (preview.state, preview.report) =
                    remap_layers(&preview.state, &preview.report, layers)?;
            }
            item.pcb
                .clone()
                .unwrap_or_default()
                .configure(&mut preview.state, &mut preview.report)?;
            preview.link = (preview.report.drc_count == 1)
                .then(|| suggested_link(&preview.state))
                .flatten();
        } else {
            ensure!(
                item.pcb.is_none()
                    && item.layers.is_none()
                    && !item.accept_microvias
                    && !item.accept_layers
                    && !item.repair,
                "Remove PCB options from a job without a converted board"
            )
        }
        record::check_name(&item.log.name, &preview.state.manifest)?;
        ensure!(
            !item.repair || preview.link.is_some(),
            "No proposed repair is available"
        );
        Ok(Plan {
            index,
            target,
            preview: Arc::new(preview),
            repair: item.repair,
            options: item.log.clone(),
        })
    }
    fn execute(&self, publish: Option<Publish>) -> Result<Value> {
        self.verify()?;
        let groups = self.groups()?;
        let mut chosen = groups.iter().map(|g| g.index).collect::<BTreeSet<_>>();
        if let Some(indices) = publish.as_ref().and_then(|p| p.indices.as_ref()) {
            let subset = indices.iter().copied().collect::<BTreeSet<_>>();
            ensure!(
                !indices.is_empty() && indices.len() == subset.len() && subset.is_subset(&chosen),
                "Choose unique zero-based design root indices from analysis"
            );
            chosen = subset;
        }
        let mut rows = vec![];
        let mut plans = vec![];
        let mut has_error = false;
        let mut hash = Sha256::new();
        hash.update(Sha256::digest(&self.bytes));
        hash.update(serde_json::to_vec(&(
            &self.file,
            &self.job,
            &groups,
            &self.anchors,
        ))?);
        for group in &groups {
            let i = group.index;
            let item = &self.job.items[i];
            let mut row = json!({"index":i,"group":group,"options":item,"status":"pending"});
            match self.prepare(group) {
                Ok(plan) => {
                    let p = &plan.preview;
                    let source = p.report.source_digest()?;
                    hash.update(serde_json::to_vec(&(i, &plan.target, &source))?);
                    row["source_fingerprint"] = json!(source);
                    row["dependencies"] = json!(p.report.dependencies().collect::<BTreeSet<_>>());
                    row["manifest"] = json!(
                        plan.target
                            .folder
                            .join(crate::imported_manifest_filename(&p.state.manifest.name)?)
                    );
                    row["report"] = json!(plan.target.folder.join(&plan.options.name));
                    row["documents"] = json!(
                        p.state
                            .manifest
                            .documents
                            .iter()
                            .map(|d| json!({"path":d.path,"kind":d.kind}))
                            .collect::<Vec<_>>()
                    );
                    row["analysis"] = serde_json::to_value(&p.report)?;
                    row["proposed_repair"] = json!(p.link.as_ref().map(|(label, _)| label));
                    let preflight = (|| -> Result<()> {
                        ensure!(
                            !p.report.layers.changed || item.accept_layers,
                            "Review layer mapping and set accept_layers"
                        );
                        ensure!(
                            p.report.microvias == 0 || item.accept_microvias,
                            "Review microvia stack and drill dimensions and set accept_microvias"
                        );
                        plan.preflight()
                    })();
                    if let Err(e) = preflight {
                        row["status"] = json!("unavailable");
                        row["error"] = json!(format!("{e:#}"));
                        has_error |= chosen.contains(&i);
                    }
                    plans.push(plan)
                }
                Err(e) => {
                    row["status"] = json!("failed");
                    row["error"] = json!(format!("{e:#}"));
                    has_error = true;
                }
            }
            rows.push(row);
        }
        let mut error = separate(&plans).err().map(|e| format!("{e:#}"));
        let fingerprint = format!("{:x}", hash.finalize());
        if let Some(request) = publish {
            if request.fingerprint != fingerprint {
                error=Some("Stale review. Check job, source dependencies and destinations, then analyze again.".into());
            }
            if error.is_none() && !has_error {
                // Recheck the entire chosen set after the last conversion,
                // before the first staging directory can be created.
                self.verify()?;
                ensure!(
                    self.groups()? == groups,
                    "Group membership changed. Analyze again."
                );
                for plan in &plans {
                    if chosen.contains(&plan.index) {
                        plan.preflight()?
                    }
                }
                for (row, plan) in rows.iter_mut().zip(&plans) {
                    if !chosen.contains(&plan.index) {
                        continue;
                    }
                    match self.verify().and_then(|()| plan.publish()) {
                        Ok(dest) => {
                            row["status"] = json!("completed");
                            row["project_id"] = json!(dest.imported);
                        }
                        Err(e) => {
                            row["status"] = json!("failed");
                            row["error"] = json!(format!("{e:#}"));
                            has_error = true;
                            break;
                        }
                    }
                }
            }
        }
        Ok(
            json!({"version":1,"ok":!has_error&&error.is_none(),"error":error,"fingerprint":fingerprint,"items":rows}),
        )
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Publish {
    fingerprint: String,
    #[serde(default, deserialize_with = "present")]
    indices: Option<Vec<usize>>,
}

fn failure(error: anyhow::Error) -> Value {
    json!({"version":1,"ok":false,"error":format!("{error:#}"),"items":[]})
}
#[derive(Clone)]
struct Server(Arc<Grant>);
fn tools() -> Vec<Tool> {
    let analyze = json!({"type":"object","additionalProperties":false,"properties":{}});
    let publish = json!({"type":"object","additionalProperties":false,"required":["fingerprint"],"properties":{"fingerprint":{"type":"string","pattern":"^[0-9a-f]{64}$"},"indices":{"type":"array","items":{"type":"integer","minimum":0},"minItems":1,"uniqueItems":true}}});
    vec![
        Tool::new(
            "eda.migration_analyze",
            "Read and check the host-selected migration job.",
            analyze.as_object().unwrap().clone(),
        ),
        Tool::new(
            "eda.migration_publish",
            "Publish reviewed designs once. Omit indices for all. Inspect output and reanalyze after interruption.",
            publish.as_object().unwrap().clone(),
        ),
    ]
}
impl ServerHandler for Server {
    fn get_info(&self) -> InitializeResult {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().build())
    }
    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, McpError> {
        Ok(ListToolsResult {
            tools: tools(),
            ..Default::default()
        })
    }
    fn get_tool(&self, name: &str) -> Option<Tool> {
        tools().into_iter().find(|t| t.name == name)
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, McpError> {
        let output=(||->Result<Value>{
            let args=request.arguments.unwrap_or_default();
            let publish=match request.name.as_ref(){
                "eda.migration_analyze" if args.is_empty()=>None,
                "eda.migration_publish"=>Some(serde_json::from_value(Value::Object(args))?),
                _=>anyhow::bail!("Use migration_analyze with no arguments or migration_publish with fingerprint and optional indices"),
            };
            self.0.execute(publish)
        })().unwrap_or_else(failure);
        Ok(if output["ok"] == true {
            CallToolResult::structured(output)
        } else {
            CallToolResult::structured_error(output)
        }
        .into())
    }
}

pub(crate) async fn run(file: &Path, args: &[String]) -> Result<()> {
    let grant = Grant::open(file);
    if args == ["mcp"] {
        let service = Server(Arc::new(grant?))
            .serve(rmcp::transport::stdio())
            .await?;
        service.waiting().await?;
        return Ok(());
    }
    let result = grant
        .and_then(|grant| {
            let request = match args {
                [action] if action == "analyze" => None,
                [action, fingerprint, indices @ ..] if action == "publish" => Some(Publish {
                    fingerprint: fingerprint.clone(),
                    indices: (!indices.is_empty())
                        .then(|| {
                            indices
                                .iter()
                                .map(|i| i.parse())
                                .collect::<std::result::Result<_, _>>()
                        })
                        .transpose()?,
                }),
                _ => anyhow::bail!(
                    "Use migrate JOB.json analyze | publish FINGERPRINT [INDEX ...] | mcp"
                ),
            };
            grant.execute(request)
        })
        .unwrap_or_else(failure);
    println!("{}", serde_json::to_string_pretty(&result)?);
    ensure!(
        result["ok"] == true,
        "Migration incomplete. Inspect item results and analyze again before retrying."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_job_and_subset_publication() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        for dir in ["One input", "Two"] {
            fs::create_dir(root.join(dir))?;
            super::super::tests::fixture(&root.join(dir));
        }
        let file = root.join("job.json");
        let job = json!({"version":1,"items":[{"source":"One input/Dual.kicad_pro","destination":"first output"},{"source":"Two/Channel.kicad_sch"},{"source":"Two/Dual.kicad_sch","destination":"second"},{"source":"Two/Dual.kicad_pcb"}]});
        fs::write(&file, serde_json::to_vec(&job)?)?;
        let grant = Grant::open(&file)?;
        let review = grant.execute(None)?;
        assert_eq!(review["ok"], true, "{review}");
        let request = |i| {
            Some(Publish {
                fingerprint: review["fingerprint"].as_str().unwrap().to_owned(),
                indices: Some(vec![i]),
            })
        };
        assert!(grant.execute(request(1)).is_err());
        let changed = root.join("Two/Channel.kicad_sch");
        let data = fs::read(&changed)?;
        fs::write(&changed, [data.as_slice(), b"\n"].concat())?;
        assert_eq!(grant.execute(request(0))?["ok"], false);
        assert!(!root.join("first output").exists());
        fs::write(&changed, data)?;
        let first = grant.execute(request(0))?;
        assert_eq!(first["ok"], true, "{first}");
        assert!(!root.join("second").exists());
        assert_eq!(grant.execute(request(0))?["ok"], false);
        let second = Grant::open(&file)?.execute(request(2))?;
        assert_eq!(second["ok"], true, "{second}");
        for name in ["first output", "second"] {
            let path = root.join(name).join("Dual.cfproj");
            let state = eda_format::project_io::load_project(&path)?;
            record::read(&path, &state.manifest)?;
            assert!(!state.pcb.components.is_empty());
        }
        fs::write(&file, r#"{"version":1,"items":[]}"#)?;
        assert!(grant.execute(None).is_err());
        Ok(())
    }
    #[test]
    fn invalid_flags_and_colliding_destinations() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = super::super::tests::fixture(dir.path());
        let file = dir.path().join("job");
        for field in [
            json!({"log":{"events":0}}),
            json!({"pcb":null}),
            json!({"schematic":{"edit":false}}),
            json!({"mode":"unknown"}),
            json!({"layers":"0"}),
        ] {
            let mut row = field;
            row["source"] = json!(project);
            row["destination"] = json!("out");
            fs::write(&file, json!({"version":1,"items":[row]}).to_string())?;
            assert!(Grant::open(&file).is_err());
        }
        for (left, right) in [("out", "OUT"), ("Straße", "STRASSE"), ("Café", "Café")] {
            fs::write(&file,json!({"version":1,"items":[{"source":project,"destination":left},{"source":"Dual.kicad_pcb","mode":"standalone","destination":right}]}).to_string())?;
            let grant = Grant::open(&file)?;
            let review = grant.execute(None)?;
            assert_eq!(review["ok"], false);
            assert!(review["error"].as_str().unwrap().contains("Overlapping"));
            let published = grant.execute(Some(Publish {
                fingerprint: review["fingerprint"].as_str().unwrap().to_owned(),
                indices: None,
            }))?;
            assert_eq!(published["ok"], false);
            assert!(!dir.path().join(left).exists() && !dir.path().join(right).exists());
            assert!(eda_engine::release::overlaps(
                &dir.path().join(left),
                &dir.path().join(right).join("dependency")
            ));
        }
        Ok(())
    }
}
