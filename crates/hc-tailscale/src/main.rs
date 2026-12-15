//! Thin CLI adapter over the library. Subcommand names mirror the
//! proposed upstream surface (`hc tailscale enable|status|allow`);
//! `serve` is the prototype-only foreground listener that in-core
//! would be part of the core process itself.
//!
//! Hand-rolled parsing on purpose: this workspace has no clap, and
//! upstream's `cli.rs` (clap derive) replaces this file wholesale on
//! the move in-core. The library below it is the part that travels.

use hc_tailscale::config::{self, TailscaleConfig};
use hc_tailscale::platform;
use hc_tailscale::proxy::Bridge;
use hc_tailscale::whois::LocalApiWhoIs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const HELP: &str = "\
hc-tailscale — prototype Tailscale bridge for herdr-core (peer side)

USAGE:
  hc-tailscale [--config <path>] <command> [options]

COMMANDS:
  enable                 set [tailscale] enabled = true in the config
  status                 show config, bind, allowlist, socket discovery
  allow <kind> <value>   add to the allowlist: user|device|tag|capability
  allow --remove <kind> <value>
                         remove from the allowlist (revocation)
  pair                   one-time pairing code (design only, unimplemented)
  allow --remove <kind> <value>
                         remove from the allowlist (revocation)
  pair                   one-time pairing code (design only, unimplemented)
  serve                  run the listener in the foreground

SERVE OPTIONS:
  --bind <ip[:port]>     tailnet IP to listen on (else config bind)
  --port <n>             port (default 7420)
  --socket <path>        local hc Unix socket (else discovery)
  --session <name>       hc session (else $HC_SESSION, else default)
  --whois-socket <path>  tailscaled LocalAPI socket
                         (default /var/run/tailscale/tailscaled.sock)
  --allow-any-bind       allow 0.0.0.0/:: (tests only, loud warning)

CONFIG:
  ~/.config/hc-tailscale/config.toml, [tailscale] table — the same
  table/keys proposed for ~/.config/herdr-core/config.toml.
  Get this machine's tailnet IP with: tailscale ip -4

The bridge proxies raw hc RPC bytes over TCP after a WhoIs allowlist
check. hc RPC is shell-equivalent: only allowlist identities you
would trust with a shell. Never expose it with Tailscale Funnel.
Docs: docs/hc-tailscale.md
";

struct Args {
    config_path: Option<PathBuf>,
    command: String,
    rest: Vec<String>,
}

fn parse_args(argv: Vec<String>) -> Result<Args, String> {
    let mut config_path = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--config" => {
                i += 1;
                config_path = Some(PathBuf::from(argv.get(i).ok_or("--config needs a path")?));
            }
            "--help" | "-h" | "help" => return Err("help".into()),
            "--version" | "-V" | "version" => return Err("version".into()),
            _ => rest.push(argv[i].clone()),
        }
        i += 1;
    }
    let command = rest.first().cloned().unwrap_or_else(|| "help".into());
    Ok(Args {
        config_path,
        command,
        rest: rest.into_iter().skip(1).collect(),
    })
}

fn flag_value(rest: &[String], flag: &str) -> Result<Option<String>, String> {
    let mut value = None;
    let mut i = 0;
    while i < rest.len() {
        if rest[i] == flag {
            i += 1;
            value = Some(
                rest.get(i)
                    .ok_or_else(|| format!("{flag} needs a value"))?
                    .clone(),
            );
        }
        i += 1;
    }
    Ok(value)
}

fn write_config(path: &Path, cfg: &TailscaleConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("config {}: {e}", path.display()))?;
    }
    std::fs::write(path, cfg.render()).map_err(|e| format!("config {}: {e}", path.display()))
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let code = match parse_args(argv) {
        Err(kind) if kind == "help" => {
            print!("{HELP}");
            0
        }
        Err(kind) if kind == "version" => {
            println!("hc-tailscale {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Err(e) => {
            eprintln!("hc-tailscale: {e}\n\n{HELP}");
            2
        }
        Ok(args) => match run(&args) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("hc-tailscale: {e}");
                1
            }
        },
    };
    std::process::exit(code);
}

fn run(args: &Args) -> Result<(), String> {
    let read_path = config::resolve_config_path(args.config_path.as_deref());
    // Writes go to the prototype path (or explicit --config), never
    // silently into herdr-core's config file.
    let write_path = args
        .config_path
        .clone()
        .unwrap_or_else(config::default_config_path);
    match args.command.as_str() {
        "help" => {
            print!("{HELP}");
            Ok(())
        }
        "enable" => {
            let mut cfg = config::load(&write_path)?;
            cfg.enabled = true;
            if let Some(bind) = flag_value(&args.rest, "--bind")? {
                cfg.bind = Some(bind);
            }
            write_config(&write_path, &cfg)?;
            println!(
                "enabled: [tailscale] enabled = true in {}",
                write_path.display()
            );
            if cfg.bind.is_none() {
                println!("next: set bind to this machine's tailnet IP (`tailscale ip -4`),");
                println!("      e.g. hc-tailscale enable --bind 100.64.0.1");
            }
            if cfg.allowlist_is_empty() {
                println!("next: hc-tailscale allow user <your-tailnet-login>");
            }
            println!("then: hc-tailscale serve");
            Ok(())
        }
        "pair" => Err(
            "pairing is design-only in this prototype (one-time code bootstrap, \
             see docs/hc-tailscale-design.md); use `hc-tailscale allow …` today"
                .into(),
        ),
        "allow" => {
            let (remove, rest) = match args.rest.first().map(String::as_str) {
                Some("--remove") => (true, &args.rest[1..]),
                _ => (false, &args.rest[..]),
            };
            let (kind, value) =
                match rest {
                    [kind, value] => (kind.as_str(), value.clone()),
                    _ => return Err(
                        "usage: hc-tailscale allow [--remove] user|device|tag|capability <value>"
                            .into(),
                    ),
                };
            let mut cfg = config::load(&write_path)?;
            let list = match kind {
                "user" => &mut cfg.allow_users,
                "device" => &mut cfg.allow_devices,
                "tag" => &mut cfg.allow_tags,
                "capability" => &mut cfg.allow_capabilities,
                _ => {
                    return Err(format!(
                        "unknown allow kind {kind:?}: user|device|tag|capability"
                    ))
                }
            };
            if remove {
                let before = list.len();
                list.retain(|v| v != &value);
                if list.len() == before {
                    return Err(format!("{kind} {value} was not on the allowlist"));
                }
            } else if !list.contains(&value) {
                list.push(value.clone());
            }
            write_config(&write_path, &cfg)?;
            println!(
                "{} {kind} {value} in {}",
                if remove { "removed" } else { "allowed" },
                write_path.display()
            );
            Ok(())
        }
        "status" => {
            let cfg = config::load(&read_path)?;
            println!("config: {}", read_path.display());
            println!("enabled: {}", cfg.enabled);
            match cfg.listen_addr(false) {
                Ok(addr) => {
                    println!("listen: {addr}");
                    for warning in cfg.bind_warnings(addr) {
                        println!("{warning}");
                    }
                }
                Err(e) => println!("listen: not configured ({e})"),
            }
            println!(
                "pairing: {} (design only, unimplemented)",
                if cfg.pairing.enabled {
                    "enabled in config — serve will refuse"
                } else {
                    "off"
                }
            );
            println!(
                "allowlist: {} user(s), {} device(s), {} tag(s), {} capability(ies)",
                cfg.allow_users.len(),
                cfg.allow_devices.len(),
                cfg.allow_tags.len(),
                cfg.allow_capabilities.len()
            );
            let whois = cfg.whois_socket();
            println!(
                "whois socket: {} ({})",
                whois.display(),
                if whois.exists() { "present" } else { "missing" }
            );
            for candidate in platform::socket_candidates(
                cfg.socket.as_deref().map(Path::new),
                cfg.session.as_deref(),
            ) {
                println!(
                    "hc socket candidate: {} ({})",
                    candidate.display(),
                    if candidate.exists() {
                        "present"
                    } else {
                        "missing"
                    }
                );
            }
            Ok(())
        }
        "serve" => {
            let mut cfg = config::load(&read_path)?;
            if let Some(bind) = flag_value(&args.rest, "--bind")? {
                cfg.bind = Some(bind);
            }
            if let Some(port) = flag_value(&args.rest, "--port")? {
                cfg.port = port
                    .parse()
                    .map_err(|_| format!("--port {port:?}: not a port"))?;
            }
            if let Some(socket) = flag_value(&args.rest, "--socket")? {
                cfg.socket = Some(socket);
            }
            if let Some(session) = flag_value(&args.rest, "--session")? {
                cfg.session = Some(session);
            }
            if let Some(whois) = flag_value(&args.rest, "--whois-socket")? {
                cfg.whois_socket = Some(whois);
            }
            let allow_any_bind = args.rest.iter().any(|a| a == "--allow-any-bind");
            let addr = cfg.check_serve(allow_any_bind)?;
            for warning in cfg.bind_warnings(addr) {
                eprintln!("hc-tailscale: {warning}");
            }
            let listener =
                TcpListener::bind(addr).map_err(|e| format!("cannot bind {addr}: {e}"))?;
            let whois = Arc::new(LocalApiWhoIs {
                socket: cfg.whois_socket(),
            });
            let bridge = Arc::new(Bridge::new(cfg, whois));
            eprintln!(
                "hc-tailscale: listening on {addr}, proxying to local hc \
                 (candidates: {}); audit log on stderr",
                bridge
                    .socket_candidates
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            bridge.serve(listener).map_err(|e| e.to_string())
        }
        other => Err(format!("unknown command {other:?}\n\n{HELP}")),
    }
}
