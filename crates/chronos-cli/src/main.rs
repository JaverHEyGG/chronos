use std::io::Read;
use std::path::PathBuf;

use anyhow::Result;
use chronos_core::{DEFAULT_ADAPTER_ADDR, Engine, EngineConfig};
use chronos_replay::PatchSetOption;
use chronos_timeline::EventFilter;
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "chronos",
    version,
    about = "Chronos single-player game behavior inspector CLI"
)]
struct Cli {
    /// Path to SQLite database
    #[arg(long, global = true, default_value = "chronos.db")]
    db: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the Chronos TCP adapter server
    Serve {
        #[arg(long, default_value = DEFAULT_ADAPTER_ADDR)]
        addr: String,
    },
    /// List recordings in the database
    List,
    /// Show events for a recording
    Events {
        recording_id: String,
        #[arg(long)]
        filter: Option<String>,
    },
    /// Run and record a scripted Keyhold demo session
    RecordDemo {
        #[arg(long, default_value_t = 7)]
        seed: u64,
        #[arg(long)]
        script: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    /// Deterministic re-execution replay of a recording
    Replay {
        recording_id: String,
        #[arg(long, value_enum, default_value_t = PatchSetArg::Current)]
        patches: PatchSetArg,
    },
    /// Manage behavior patches
    Patch {
        #[command(subcommand)]
        action: PatchCommands,
    },
    /// Inspect and run WebAssembly plugins
    Plugins {
        #[command(subcommand)]
        action: PluginCommands,
    },
}

#[derive(Subcommand)]
enum PluginCommands {
    List,
    Run {
        plugin_id: String,
        recording_id: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum PatchSetArg {
    Original,
    Current,
}

#[derive(Subcommand)]
enum PatchCommands {
    Import {
        file: PathBuf,
    },
    Export {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    List,
    Enable {
        id: String,
    },
    Disable {
        id: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .init();

    let cli = Cli::parse();
    let adapter_addr = match &cli.command {
        Commands::Serve { addr } => addr.clone(),
        _ => String::new(),
    };

    let mut plugin_paths = Vec::new();
    let local_dist = PathBuf::from("plugins/dist");
    if local_dist.is_dir() {
        plugin_paths.push(local_dist);
    }

    let engine = Engine::start(EngineConfig {
        db_path: Some(cli.db.clone()),
        adapter_addr,
        plugin_paths,
    })
    .await?;

    match cli.command {
        Commands::Serve { .. } => {
            let st = engine.status().await;
            if !st.adapter_bound {
                anyhow::bail!(
                    "failed to bind adapter server on {}: {}",
                    st.adapter_addr,
                    st.adapter_error.unwrap_or_default()
                );
            }
            println!(
                "Chronos server listening on {} (db: {}). Press Ctrl+C to stop.",
                st.adapter_addr, st.db_path
            );
            tokio::signal::ctrl_c().await?;
            engine.shutdown().await;
        }
        Commands::List => {
            let recs = engine.list_recordings()?;
            if recs.is_empty() {
                println!("No recordings found.");
            } else {
                println!(
                    "{:<38} {:<10} {:<8} {:<24} NAME",
                    "ID", "STATUS", "EVENTS", "GAME"
                );
                for r in recs {
                    println!(
                        "{:<38} {:<10} {:<8} {:<24} {}",
                        r.id,
                        r.status.as_str(),
                        r.event_count,
                        r.game_name,
                        r.name
                    );
                }
            }
        }
        Commands::Events {
            recording_id,
            filter,
        } => {
            let page = engine.query_events(
                &recording_id,
                &EventFilter {
                    text: filter,
                    ..Default::default()
                },
            )?;
            println!(
                "{:<5} {:<10} {:<14} {:<22} RESULT",
                "SEQ", "TIME(ms)", "KIND", "EVENT"
            );
            for ev in page.events {
                let res = ev
                    .result
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into());
                println!(
                    "{:<5} {:<10.2} {:<14} {:<22} {}",
                    ev.seq,
                    ev.ts_us as f64 / 1000.0,
                    ev.kind.as_str(),
                    ev.name,
                    res
                );
            }
        }
        Commands::RecordDemo { seed, script, name } => {
            let content = if script.as_os_str() == "-" {
                let mut buf = String::new();
                std::io::stdin().read_to_string(&mut buf)?;
                buf
            } else {
                std::fs::read_to_string(&script)?
            };
            let info = engine.demo_start(seed, true, name).await?;
            let rec_id = info.recording_id.expect("recording started");
            for line in content.lines() {
                let cmd = line.trim();
                if cmd.is_empty() || cmd.starts_with('#') {
                    continue;
                }
                let res = engine.demo_step(cmd).await?;
                println!("> {cmd}\n{}", res.message);
            }
            let rec = engine.demo_end().await?.expect("recording finished");
            println!("Recording saved: {rec_id} ({} events)", rec.event_count);
        }
        Commands::Replay {
            recording_id,
            patches,
        } => {
            let opt = match patches {
                PatchSetArg::Original => PatchSetOption::Original,
                PatchSetArg::Current => PatchSetOption::Current,
            };
            let (new_id, divergence) = engine
                .replay_reexecute_immediate(&recording_id, opt)
                .await?;
            println!("Replay recording created: {new_id}");
            match divergence {
                None => println!("Divergence: none (exact deterministic match)"),
                Some(div) => {
                    println!("Divergence at seq {}:", div.first_seq);
                    println!("  expected: {:?}", div.expected);
                    println!("  actual:   {:?}", div.actual);
                }
            }
        }
        Commands::Patch { action } => match action {
            PatchCommands::Import { file } => {
                let raw = std::fs::read_to_string(file)?;
                let imported = engine.import_patches(&raw)?;
                for p in imported {
                    println!("Imported patch {} ({}) enabled={}", p.id, p.name, p.enabled);
                }
            }
            PatchCommands::Export { out } => {
                let json = engine.export_patches()?;
                match out {
                    Some(path) => {
                        std::fs::write(&path, json)?;
                        println!("Exported patches to {}", path.display());
                    }
                    None => println!("{json}"),
                }
            }
            PatchCommands::List => {
                let patches = engine.list_patches()?;
                if patches.is_empty() {
                    println!("No patches stored.");
                } else {
                    for p in patches {
                        println!(
                            "{} [{}] {} -> {}.{} (priority {})",
                            p.id,
                            if p.enabled { "enabled" } else { "disabled" },
                            p.name,
                            p.target.game,
                            p.target.hook,
                            p.priority
                        );
                    }
                }
            }
            PatchCommands::Enable { id } => {
                let p = engine.set_patch_enabled(&id, true)?;
                println!("Enabled patch {} ({})", p.id, p.name);
            }
            PatchCommands::Disable { id } => {
                let p = engine.set_patch_enabled(&id, false)?;
                println!("Disabled patch {} ({})", p.id, p.name);
            }
        },
        Commands::Plugins { action } => match action {
            PluginCommands::List => {
                let plugins = engine.list_plugins().await;
                if plugins.is_empty() {
                    println!("No plugins discovered.");
                } else {
                    for p in plugins {
                        let status = if p.valid {
                            "valid".to_string()
                        } else {
                            format!("invalid: {}", p.error.unwrap_or_default())
                        };
                        println!(
                            "{} v{} [{}] ({})",
                            p.id,
                            p.version,
                            status,
                            p.source_dir.display()
                        );
                    }
                }
            }
            PluginCommands::Run {
                plugin_id,
                recording_id,
            } => {
                let report = engine.run_plugin(&plugin_id, &recording_id).await?;
                if !report.ok {
                    anyhow::bail!(
                        "plugin '{}' failed: {}",
                        plugin_id,
                        report.error.unwrap_or_default()
                    );
                }
                println!(
                    "Plugin '{}' produced {} annotations:",
                    plugin_id,
                    report.annotations.len()
                );
                for a in report.annotations {
                    println!("  seq={} [{}] {}", a.seq, a.severity.as_str(), a.message);
                }
            }
        },
    }

    Ok(())
}
