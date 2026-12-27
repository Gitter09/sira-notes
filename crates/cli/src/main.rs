use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use kernel::{CaptureManifest, Error, Library, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json, value::RawValue};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

mod mcp;

#[derive(Parser)]
#[command(about = "Manage a local Sira library")]
struct Cli {
    /// Directory containing the local library.
    #[arg(long)]
    library: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct JsonArgs {
    #[arg(long, required = true, action = ArgAction::SetTrue)]
    json: bool,
}

#[derive(Clone, ValueEnum)]
enum ExportFormat {
    Jsonl,
    Markdown,
}

#[derive(Subcommand)]
enum Command {
    /// Receive phone captures and optionally serve a read-only mirror. Stop with Ctrl-C.
    Receive {
        #[arg(long, conflicts_with = "revoke")]
        pair: bool,
        #[arg(long)]
        revoke: Option<String>,
        /// Allow mirror reads from this already paired origin for this run only.
        #[arg(long, value_name = "ORIGIN", conflicts_with = "revoke")]
        mirror: Option<String>,
        #[arg(long)]
        address: Option<std::net::Ipv4Addr>,
        #[arg(long, default_value_t = 42791)]
        port: u16,
    },
    /// Initialize a new library.
    Init,
    /// Rebuild the disposable search index from saved content.
    Reindex,
    /// Capture a source, conversation or legacy manifest from JSON on stdin.
    Capture(JsonArgs),
    /// List captures pending review in commit order.
    Inbox(JsonArgs),
    /// Read an object or revision from JSON on stdin.
    Read(JsonArgs),
    /// Update an object with a version-checked JSON request on stdin.
    Update(JsonArgs),
    Create(JsonArgs),
    Relate(JsonArgs),
    History(JsonArgs),
    Search(JsonArgs),
    Resolve(JsonArgs),
    Connections(JsonArgs),
    /// Export the library to a new directory.
    Export {
        #[arg(long)]
        dest: PathBuf,
        #[arg(long, value_enum, default_value_t = ExportFormat::Jsonl)]
        format: ExportFormat,
    },
    /// Import JSONL into the new directory selected by --library.
    Import {
        #[arg(long)]
        source: PathBuf,
    },
    /// Start a read-only MCP server over stdio.
    Mcp,
    /// Snapshot the library into a new directory.
    Backup {
        dest: PathBuf,
    },
    /// Restore a snapshot into the new directory selected by --library.
    Restore {
        snapshot: PathBuf,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaptureInput {
    manifest: Box<RawValue>,
    staged_files: Vec<PathBuf>,
    request_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileInput {
    id: String,
    expected_version: i64,
    request_id: String,
}

fn operate(path: PathBuf, op: &str) -> Result<Value> {
    let mut raw = String::new();
    io::stdin()
        .lock()
        .read_to_string(&mut raw)
        .map_err(|error| match error.kind() {
            io::ErrorKind::InvalidData => Error::Invalid("stdin must be valid UTF-8".into()),
            _ => error.into(),
        })?;
    let input = kernel::parse_input(&raw)?;
    let library = &mut Library::open(path)?;
    match op {
        "capture" if input.get("manifest").is_some() && input.get("kind").is_none() => {
            let input: CaptureInput = serde_json::from_str(&raw)?;
            let manifest = CaptureManifest::parse(input.manifest.get())?;
            result(library.save_capture(&manifest, &input.staged_files, &input.request_id)?)
        }
        "read"
            if input.as_object().is_some_and(|fields| fields.len() == 1)
                && input.get("id").and_then(Value::as_str).is_some() =>
        {
            match library.read_capture(input["id"].as_str().unwrap()) {
                Err(Error::NotFound(_)) => library.operate(op, input),
                legacy => result(legacy?),
            }
        }
        "update" if input.get("action").is_none() => {
            let input: FileInput = serde_json::from_value(input)?;
            result(library.file_capture(&input.id, input.expected_version, &input.request_id)?)
        }
        _ => library.operate(op, input),
    }
}

fn result(value: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

fn run(cli: Cli) -> Result<Value> {
    let path = cli.library;
    match cli.command {
        Command::Init => Ok(json!({"id": Library::init(path)?.id()?})),
        Command::Receive {
            pair,
            revoke,
            mirror,
            address,
            port,
        } => {
            receiver::run(&path, pair, revoke, address, port, mirror.as_deref()).map_err(|e| {
                eprintln!("Receiver: {e}");
                Error::Invalid("receiver stopped".into())
            })?;
            Ok(json!({}))
        }
        Command::Inbox(_) => result(Library::open(path)?.list_inbox()?),
        Command::Capture(_) => operate(path, "capture"),
        Command::Create(_) => operate(path, "create"),
        Command::Update(_) => operate(path, "update"),
        Command::Relate(_) => operate(path, "relate"),
        Command::Read(_) => operate(path, "read"),
        Command::Reindex => {
            Library::open(path)?.reindex()?;
            Ok(json!({"reindexed":true}))
        }
        Command::History(_) => operate(path, "history"),
        Command::Search(_) => operate(path, "search"),
        Command::Resolve(_) => operate(path, "resolve"),
        Command::Connections(_) => operate(path, "connections"),
        Command::Export { dest, format } => {
            Library::open(path)?.export(&dest, matches!(format, ExportFormat::Markdown))
        }
        Command::Import { source } => Ok(json!({"id": Library::import(&source, &path)?.id()?})),
        Command::Backup { dest } => {
            Library::open(path)?.backup(dest)?;
            Ok(json!({}))
        }
        Command::Restore { snapshot } => Ok(json!({"id": Library::restore(snapshot, path)?.id()?})),
        Command::Mcp => unreachable!("MCP has its own stdio protocol"),
    }
}

fn diagnostic(code: &str) -> &'static str {
    // Do not echo kernel error strings that may contain input or filesystem paths.
    match code {
        "invalid_input" => "Invalid request or capture data.",
        "conflict" => "Operation conflicts with existing data or its version.",
        "stale_cursor" => "Query or library changed. Restart from the first page.",
        "not_found" => "Library or capture not found.",
        "corrupt_data" => "Library or snapshot data is corrupt.",
        "unsupported_version" => "Unsupported data version.",
        "busy" => "Library is busy.",
        _ => "Library operation failed.",
    }
}

fn write_reply(reply: &Value) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, reply)?;
    stdout.write_all(b"\n")?;
    stdout.flush()
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if matches!(cli.command, Command::Mcp) {
        return match mcp::serve(&cli.library) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                let code = error.code();
                eprintln!("{code}: {}", diagnostic(code));
                ExitCode::FAILURE
            }
        };
    }
    let (reply, status) = match run(cli) {
        Ok(value) => (
            json!({"api_version": 1, "ok": true, "result": value}),
            ExitCode::SUCCESS,
        ),
        Err(error) => {
            let code = error.code();
            let message = diagnostic(code);
            eprintln!("{code}: {message}");
            (
                json!({"api_version": 1, "ok": false, "error": {"code": code, "message": message, "details": {}}}),
                ExitCode::FAILURE,
            )
        }
    };
    if let Err(error) = write_reply(&reply) {
        eprintln!("io_error: Failed to write the result ({:?}).", error.kind());
        return ExitCode::FAILURE;
    }
    status
}
