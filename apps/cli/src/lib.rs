//! `diw`: diagnostics and workflow commands over the Application services.
//! The CLI never opens SQL directly; it uses the same Application ports as the
//! API and MCP adapters.
use chrono::Utc;
use di_application::{
    phase2::ImportPort,
    phase2::{ImportService, ProjectService},
    FixedClock, SystemClock,
};
use di_domain::{ProjectId, WorkflowRunId};
use di_handoff::read_bundle;
use di_jobs::JobService;
pub mod recovery;
use di_storage::SqliteStore;
use serde_json::{json, Value};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const HELP: &str = "diw — design intelligence workbench CLI\n\
usage: diw [--json] <command> [options]\n\
commands:\n\
  project list                         list projects\n\
  import validate [--import ID]        validate import batches\n\
  task list --workflow ID              list workflow tasks\n\
  backup create --name NAME            create a VACUUM backup\n\
  backup verify --name NAME            verify backup manifest and hashes\n\
  backup restore --name NAME --confirm  restore a verified backup (destructive)\n\
  upgrade [--to-version N]             backed-up schema migration\n\
  data-dir validate --to PATH          dry-run data directory move\n\
  data-dir move --to PATH --apply      move data directory after validation\n\
  handoff verify --name NAME           verify a handoff bundle\n\
  version                              print version and format compatibility\n\
options:\n\
  --json     machine-readable output\n\
  --help     show this help\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    ProjectList,
    ImportValidate { import_id: Option<String> },
    TaskList { workflow_id: String },
    BackupCreate { name: String },
    BackupVerify { name: String },
    BackupRestore { name: String, confirm: bool },
    Upgrade { to_version: Option<u32> },
    DataDirValidate { to: String },
    DataDirMove { to: String, apply: bool },
    HandoffVerify { name: String },
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub command: Command,
    pub json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError(pub String);

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn fail(message: impl Into<String>) -> CliError {
    CliError(message.into())
}

/// Only allow bare identifiers and file names. No absolute paths, `..`,
/// separators, control characters or secrets are accepted as arguments.
pub fn safe_name(value: &str) -> Result<&str, CliError> {
    if value.is_empty() || value.len() > 128 {
        return Err(fail("name must be 1..128 characters"));
    }
    if value.starts_with('-')
        || value.contains("..")
        || value == "."
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':'))
    {
        return Err(fail("name contains unsupported characters"));
    }
    if value.split_whitespace().count() > 1 {
        return Err(fail("name must not contain whitespace"));
    }
    Ok(value)
}

fn option_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, CliError> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| fail(format!("{flag} needs a value")))
}

pub fn parse(args: &[String]) -> Result<Option<Cli>, CliError> {
    let mut index = 0;
    let mut json = false;
    while index < args.len() {
        match args[index].as_str() {
            "--json" => json = true,
            "--help" | "-h" => return Ok(None),
            arg if arg.starts_with('-') => return Err(fail(format!("unknown flag {arg}"))),
            _ => break,
        }
        index += 1;
    }
    let rest = &args[index..];
    let command = match rest.first().map(String::as_str) {
        Some("project") if rest.get(1).map(String::as_str) == Some("list") => Command::ProjectList,
        Some("import") if rest.get(1).map(String::as_str) == Some("validate") => {
            let mut import_id = None;
            let mut i = 2;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--import" => import_id = Some(option_value(rest, &mut i, "--import")?),
                    other => return Err(fail(format!("unexpected argument {other}"))),
                }
                i += 1;
            }
            Command::ImportValidate { import_id }
        }
        Some("task") if rest.get(1).map(String::as_str) == Some("list") => {
            let mut workflow_id = None;
            let mut i = 2;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--workflow" => workflow_id = Some(option_value(rest, &mut i, "--workflow")?),
                    other => return Err(fail(format!("unexpected argument {other}"))),
                }
                i += 1;
            }
            Command::TaskList {
                workflow_id: workflow_id.ok_or_else(|| fail("--workflow is required"))?,
            }
        }
        Some("backup") => match rest.get(1).map(String::as_str) {
            Some("create") => {
                let mut name = None;
                let mut i = 2;
                while i < rest.len() {
                    match rest[i].as_str() {
                        "--name" => name = Some(option_value(rest, &mut i, "--name")?),
                        other => return Err(fail(format!("unexpected argument {other}"))),
                    }
                    i += 1;
                }
                Command::BackupCreate {
                    name: name.ok_or_else(|| fail("--name is required"))?,
                }
            }
            Some("verify") => {
                let mut name = None;
                let mut i = 2;
                while i < rest.len() {
                    match rest[i].as_str() {
                        "--name" => name = Some(option_value(rest, &mut i, "--name")?),
                        other => return Err(fail(format!("unexpected argument {other}"))),
                    }
                    i += 1;
                }
                Command::BackupVerify {
                    name: name.ok_or_else(|| fail("--name is required"))?,
                }
            }
            Some("restore") => {
                let mut name = None;
                let mut confirm = false;
                let mut i = 2;
                while i < rest.len() {
                    match rest[i].as_str() {
                        "--name" => name = Some(option_value(rest, &mut i, "--name")?),
                        "--confirm" => confirm = true,
                        other => return Err(fail(format!("unexpected argument {other}"))),
                    }
                    i += 1;
                }
                Command::BackupRestore {
                    name: name.ok_or_else(|| fail("--name is required"))?,
                    confirm,
                }
            }
            _ => return Err(fail("unknown backup command")),
        },
        Some("upgrade") => {
            let mut to_version = None;
            let mut i = 1;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--to-version" => {
                        let raw = option_value(rest, &mut i, "--to-version")?;
                        to_version = Some(
                            raw.parse::<u32>()
                                .map_err(|_| fail("--to-version must be a number"))?,
                        );
                    }
                    other => return Err(fail(format!("unexpected argument {other}"))),
                }
                i += 1;
            }
            Command::Upgrade { to_version }
        }
        Some("data-dir") => {
            let mode = rest.get(1).map(String::as_str);
            if !matches!(mode, Some("validate") | Some("move")) {
                return Err(fail("unknown data-dir command"));
            }
            let mut to = None;
            let mut apply = false;
            let mut i = 2;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--to" => to = Some(option_value(rest, &mut i, "--to")?),
                    "--apply" if mode == Some("move") => apply = true,
                    other => return Err(fail(format!("unexpected argument {other}"))),
                }
                i += 1;
            }
            let to = to.ok_or_else(|| fail("--to is required"))?;
            if mode == Some("validate") {
                Command::DataDirValidate { to }
            } else {
                Command::DataDirMove { to, apply }
            }
        }
        Some("version") => Command::Version,
        Some("handoff") if rest.get(1).map(String::as_str) == Some("verify") => {
            let mut name = None;
            let mut i = 2;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--name" => name = Some(option_value(rest, &mut i, "--name")?),
                    other => return Err(fail(format!("unexpected argument {other}"))),
                }
                i += 1;
            }
            Command::HandoffVerify {
                name: name.ok_or_else(|| fail("--name is required"))?,
            }
        }
        Some(other) => return Err(fail(format!("unknown command {other}"))),
        None => return Err(fail("command is required")),
    };
    Ok(Some(Cli { command, json }))
}

pub fn data_dir() -> Result<PathBuf, CliError> {
    Ok(PathBuf::from(
        env::var("DIW_DATA_DIR").unwrap_or_else(|_| ".diw-data".into()),
    ))
}

fn file_in(dir: &Path, name: &str) -> Result<PathBuf, CliError> {
    let safe = safe_name(name)?;
    // `safe_name` admits no separator, `..`, leading dash or absolute path;
    // joining it to the caller-controlled data directory cannot escape it.
    Ok(dir.join(safe))
}

fn migrations_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn open_store(dir: &Path) -> Result<SqliteStore, CliError> {
    SqliteStore::open(&dir.join("diw.sqlite"), &migrations_dir())
        .map_err(|e| fail(format!("store: {e}")))
}

fn audit(dir: &Path, action: &str, resource: &str, outcome: &str) -> Result<(), CliError> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("audit.jsonl"))
        .map_err(|e| fail(format!("audit: {e}")))?;
    writeln!(
        file,
        "{}",
        json!({
            "at": Utc::now().to_rfc3339(),
            "actor": "cli",
            "action": action,
            "resource": resource,
            "outcome": outcome,
        })
    )
    .map_err(|e| fail(format!("audit: {e}")))
}

pub fn run(cli: &Cli, dir: &Path) -> Result<Value, CliError> {
    fs::create_dir_all(dir).map_err(|e| fail(format!("data dir: {e}")))?;
    match &cli.command {
        Command::ProjectList => {
            let store = open_store(dir)?;
            let service = ProjectService::new(store, Box::new(SystemClock));
            let projects = service.list_projects().map_err(|e| fail(e.to_string()))?;
            let rows: Vec<Value> = projects
                .iter()
                .map(|p| {
                    json!({
                        "id": p.id.as_str(),
                        "name": p.name,
                        "status": format!("{:?}", p.status),
                        "version": p.version,
                    })
                })
                .collect();
            Ok(json!({"command": "project.list", "projects": rows}))
        }
        Command::ImportValidate { import_id } => {
            let store = open_store(dir)?;
            let service = ImportService::new(store, Box::new(SystemClock));
            if let Some(id) = import_id {
                let safe = safe_name(id)?;
                let batch = service
                    .store()
                    .get_import_batch(safe)
                    .map_err(|e| fail(e.to_string()))?;
                Ok(
                    json!({"command": "import.validate", "batch": batch.map(|b| import_batch_json(&b))}),
                )
            } else {
                let batches = service
                    .store()
                    .list_import_batches()
                    .map_err(|e| fail(e.to_string()))?;
                let rows: Vec<Value> = batches.iter().map(import_batch_json).collect();
                Ok(json!({"command": "import.validate", "batches": rows}))
            }
        }
        Command::TaskList { workflow_id } => {
            let safe = safe_name(workflow_id)?;
            let id = WorkflowRunId::parse(safe).map_err(|e| fail(e.to_string()))?;
            let store = open_store(dir)?;
            let service = JobService::new(store);
            let tasks = service.list_tasks(&id).map_err(|e| fail(e.to_string()))?;
            let rows: Vec<Value> = tasks
                .iter()
                .map(|t| {
                    json!({
                        "id": t.id.as_str(),
                        "task_key": t.task_key,
                        "state": format!("{:?}", t.state),
                        "attempts": t.attempts,
                    })
                })
                .collect();
            Ok(json!({"command": "task.list", "workflow_id": id.as_str(), "tasks": rows}))
        }
        Command::BackupCreate { name } => recovery::create_backup(dir, name),
        Command::BackupVerify { name } => recovery::verify_backup(dir, name),
        Command::BackupRestore { name, confirm } => {
            if !*confirm {
                return Err(fail("backup restore requires --confirm"));
            }
            recovery::restore_backup(dir, name)
        }
        Command::Upgrade { to_version } => recovery::upgrade(dir, &migrations_dir(), *to_version),
        Command::DataDirValidate { to } => recovery::relocate_data_dir(dir, Path::new(to), false),
        Command::DataDirMove { to, apply } => {
            recovery::relocate_data_dir(dir, Path::new(to), *apply)
        }
        Command::Version => Ok(json!({
            "command": "version",
            "cli_version": recovery::CLI_VERSION,
            "data_format_version": recovery::DATA_FORMAT_VERSION,
            "min_schema_version": recovery::MIN_SCHEMA_VERSION,
            "compatibility": "SQLite schema migrations are forward-only; upgrade backs up first and rolls back on failure",
            "runtime": "standalone binary, bundled SQLite; no Docker/Node/Bun/separate DB required",
        })),
        Command::HandoffVerify { name } => {
            let safe = safe_name(name)?;
            let path = file_in(dir, &format!("{safe}.zip"))?;
            let bytes = fs::read(&path).map_err(|e| fail(format!("bundle: {e}")))?;
            let contents = read_bundle(&bytes).map_err(|e| fail(format!("bundle: {e}")))?;
            Ok(json!({
                "command": "handoff.verify",
                "name": safe,
                "verified": true,
                "manifest_version": contents.manifest.manifest_version,
                "artifacts": contents.files.len(),
            }))
        }
    }
}

pub fn format_output(value: &Value, json_mode: bool) -> String {
    if json_mode {
        serde_json::to_string(value).expect("json")
    } else {
        let command = value["command"].as_str().unwrap_or("cli");
        let mut lines = vec![format!("{command}:")];
        if let Some(projects) = value["projects"].as_array() {
            for project in projects {
                lines.push(format!(
                    "  {} {} (v{})",
                    project["id"].as_str().unwrap_or(""),
                    project["name"].as_str().unwrap_or(""),
                    project["version"]
                ));
            }
            if projects.is_empty() {
                lines.push("  (none)".into());
            }
        } else if let Some(tasks) = value["tasks"].as_array() {
            lines.push(format!(
                "  workflow {}",
                value["workflow_id"].as_str().unwrap_or("")
            ));
            lines.push(format!("  tasks: {}", tasks.len()));
        } else if let Some(batches) = value["batches"].as_array() {
            lines.push(format!("  imports: {}", batches.len()));
        } else if value.get("verified").and_then(Value::as_bool) == Some(true) {
            lines.push(format!("  verified {} artifact(s)", value["artifacts"]));
        } else if value.get("restored").and_then(Value::as_bool) == Some(true) {
            lines.push(format!(
                "  restored {}",
                value["name"].as_str().unwrap_or("")
            ));
        } else if value.get("upgraded").and_then(Value::as_bool) == Some(true) {
            lines.push(format!(
                "  schema {} -> {}",
                value["from_schema"], value["to_schema"]
            ));
        } else if value.get("dry_run").is_some() {
            lines.push(format!(
                "  data move validated files={} bytes={} moved={}",
                value["files"], value["bytes"], value["moved"]
            ));
        } else if value["command"] == "version" {
            lines.push(format!(
                "  cli {} / data format {}",
                value["cli_version"].as_str().unwrap_or(""),
                value["data_format_version"].as_str().unwrap_or("")
            ));
        } else if value.get("path").is_some() {
            lines.push(format!(
                "  created {}",
                value["path"].as_str().unwrap_or("")
            ));
        }
        lines.join("\n")
    }
}

pub fn main_with(args: &[String]) -> Result<String, CliError> {
    match parse(args)? {
        None => Ok(HELP.to_string()),
        Some(cli) => {
            let value = run(&cli, &data_dir()?)?;
            Ok(format_output(&value, cli.json))
        }
    }
}

#[allow(dead_code)]
fn _fixed_clock_kept_for_command_tests() -> FixedClock {
    FixedClock(Utc::now())
}

#[allow(dead_code)]
fn _project_id_is_a_supported_argument() -> Result<ProjectId, CliError> {
    ProjectId::parse("prj_test").map_err(|e| fail(e.to_string()))
}

fn import_batch_json(batch: &di_application::phase2::ImportBatch) -> Value {
    json!({
        "id": batch.id,
        "status": format!("{:?}", batch.status),
        "processed_files": batch.processed_files,
        "total_files": batch.total_files,
        "queued_files": batch.queued_files(),
        "quarantined_files": batch.quarantined_files(),
        "attempt": batch.attempt,
        "error": batch.error,
    })
}
