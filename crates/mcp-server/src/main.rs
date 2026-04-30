use std::env;
use std::io;
use std::path::PathBuf;

use zellij_mcp_shared::{Cursor, PaneIdentity};
use zellij_mcp_sidecar::doctor::Doctor;
use zellij_mcp_sidecar::mcp::McpServer;
use zellij_mcp_sidecar::store::StoreReader;
use zellij_mcp_sidecar::tools::ToolService;

fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let Some(command) = args.next() else {
        usage();
        return Ok(());
    };

    match command.as_str() {
        "init" => {
            let state_dir = state_dir_arg(args.next())?;
            let token = StoreReader::new(&state_dir).init_state()?;
            println!("initialized {}", state_dir.display());
            println!("token {}", token.expose_for_cli());
        }
        "read" => {
            let state_dir = state_dir_arg(args.next())?;
            let (token, limit_arg) = token_before_usize(args.next(), &mut args);
            let limit = limit_arg
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(20);
            let records = StoreReader::new(state_dir).read_recent(token.as_deref(), limit)?;
            for record in records {
                println!(
                    "{}",
                    serde_json::to_string(&record).map_err(|error| {
                        io::Error::new(io::ErrorKind::InvalidData, error.to_string())
                    })?
                );
            }
        }
        "status" => {
            let state_dir = state_dir_arg(args.next())?;
            let token = explicit_token_or_env(args.next());
            let output = ToolService::new(StoreReader::new(state_dir))
                .get_watch_status(token.as_deref())
                .map_err(tool_error)?;
            println!("{}", serde_json::to_string(&output).unwrap());
        }
        "list-watched" => {
            let state_dir = state_dir_arg(args.next())?;
            let token = explicit_token_or_env(args.next());
            let output = ToolService::new(StoreReader::new(state_dir))
                .list_watched_panes(token.as_deref())
                .map_err(tool_error)?;
            println!("{}", serde_json::to_string(&output).unwrap());
        }
        "read-snapshot" => {
            let state_dir = state_dir_arg(args.next())?;
            let (token, pane_arg) = token_before_json(args.next(), &mut args);
            let pane = parse_json_arg::<PaneIdentity>(pane_arg, "pane identity json")?;
            let limit = parse_optional_usize_arg(args.next(), 20, "limit")?;
            let output = ToolService::new(StoreReader::new(state_dir))
                .read_pane_snapshot(token.as_deref(), &pane, limit)
                .map_err(tool_error)?;
            println!("{}", serde_json::to_string(&output).unwrap());
        }
        "read-events" => {
            let state_dir = state_dir_arg(args.next())?;
            let (token, pane_arg) = token_before_json(args.next(), &mut args);
            let pane = parse_json_arg::<PaneIdentity>(pane_arg, "pane identity json")?;
            let after_seq = parse_optional_u64_arg(args.next(), 0, "after seq")?;
            let limit = parse_optional_usize_arg(args.next(), 20, "limit")?;
            let output = ToolService::new(StoreReader::new(state_dir))
                .read_pane_events(token.as_deref(), &pane, Cursor::after(after_seq), limit)
                .map_err(tool_error)?;
            println!("{}", serde_json::to_string(&output).unwrap());
        }
        "request-watch" => {
            let state_dir = state_dir_arg(args.next())?;
            let (token, tab_id_arg) = token_before_u32(args.next(), &mut args);
            let tab_id = parse_u32_arg(tab_id_arg, "tab id")?;
            let pane_id = parse_u32_arg(args.next(), "pane id")?;
            let label = args
                .next()
                .unwrap_or_else(|| format!("tab {tab_id} pane {pane_id}"));
            let request = StoreReader::new(state_dir).write_watch_request(
                token.as_deref(),
                Some(tab_id),
                Some(pane_id),
                label,
                None,
            )?;
            println!("{}", serde_json::to_string(&request).unwrap());
        }
        "request-status" => {
            let state_dir = state_dir_arg(args.next())?;
            let token = explicit_token_or_env(args.next());
            let output = ToolService::new(StoreReader::new(state_dir))
                .get_watch_request_status(token.as_deref())
                .map_err(tool_error)?;
            println!("{}", serde_json::to_string(&output).unwrap());
        }
        "serve" => {
            let state_dir = state_dir_arg(args.next())?;
            let token = env::var("ZELLIJ_MCP_TOKEN").ok();
            let stdin = io::stdin();
            let stdout = io::stdout();
            McpServer::new(state_dir, token).serve(stdin.lock(), stdout.lock())?;
        }
        "doctor" => {
            let state_dir = state_dir_arg(args.next())?;
            let token = explicit_token_or_env(args.next());
            let report = Doctor::new(state_dir, token).run();
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            if report.status == zellij_mcp_sidecar::doctor::CheckStatus::Fail {
                return Err(io::Error::new(
                    io::ErrorKind::Other,
                    "doctor reported failed checks",
                ));
            }
        }
        _ => usage(),
    }

    Ok(())
}

fn usage() {
    eprintln!("usage: zellij-mcp-sidecar <init|read|status|list-watched|read-snapshot|read-events|request-watch|request-status|serve|doctor> <state-dir> [args]");
}

fn explicit_token_or_env(explicit: Option<String>) -> Option<String> {
    explicit.or_else(|| env::var("ZELLIJ_MCP_TOKEN").ok())
}

fn token_before_u32(
    first: Option<String>,
    args: &mut impl Iterator<Item = String>,
) -> (Option<String>, Option<String>) {
    match (env::var("ZELLIJ_MCP_TOKEN").ok(), first) {
        (Some(env_token), Some(first)) if first.parse::<u32>().is_ok() => {
            (Some(env_token), Some(first))
        }
        (env_token, first) => (first.or(env_token), args.next()),
    }
}

fn token_before_usize(
    first: Option<String>,
    args: &mut impl Iterator<Item = String>,
) -> (Option<String>, Option<String>) {
    match (env::var("ZELLIJ_MCP_TOKEN").ok(), first) {
        (Some(env_token), Some(first)) if first.parse::<usize>().is_ok() => {
            (Some(env_token), Some(first))
        }
        (env_token, first) => (first.or(env_token), args.next()),
    }
}

fn token_before_json(
    first: Option<String>,
    args: &mut impl Iterator<Item = String>,
) -> (Option<String>, Option<String>) {
    match (env::var("ZELLIJ_MCP_TOKEN").ok(), first) {
        (Some(env_token), Some(first)) if first.trim_start().starts_with('{') => {
            (Some(env_token), Some(first))
        }
        (env_token, first) => (first.or(env_token), args.next()),
    }
}

fn parse_json_arg<T>(value: Option<String>, name: &str) -> io::Result<T>
where
    T: serde::de::DeserializeOwned,
{
    let value = value.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, format!("{name} is required"))
    })?;
    serde_json::from_str(&value).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid {name}: {error}"),
        )
    })
}

fn parse_optional_usize_arg(
    value: Option<String>,
    default: usize,
    name: &str,
) -> io::Result<usize> {
    value.map_or(Ok(default), |value| {
        value
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, format!("invalid {name}")))
    })
}

fn parse_optional_u64_arg(value: Option<String>, default: u64, name: &str) -> io::Result<u64> {
    value.map_or(Ok(default), |value| {
        value
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, format!("invalid {name}")))
    })
}

fn parse_u32_arg(value: Option<String>, name: &str) -> io::Result<u32> {
    value
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("{name} is required")))?
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, format!("invalid {name}")))
}

fn state_dir_arg(value: Option<String>) -> io::Result<PathBuf> {
    value.map(PathBuf::from).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "state directory argument is required",
        )
    })
}

fn tool_error(error: zellij_mcp_sidecar::tools::ToolError) -> io::Error {
    io::Error::new(io::ErrorKind::Other, format!("tool error: {error:?}"))
}
