use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use clap::Parser;
use keyhold::{Game, Instrumentation, NullInstrumentation, RemoteInstrumentation};

#[derive(Parser)]
#[command(
    name = "keyhold",
    about = "Keyhold deterministic demo game for Chronos"
)]
struct Args {
    /// Chronos adapter server address
    #[arg(long, default_value = "127.0.0.1:47821")]
    connect: String,
    /// Run completely offline without attempting to connect to Chronos
    #[arg(long)]
    offline: bool,
    /// Deterministic PRNG seed
    #[arg(long, default_value_t = 7)]
    seed: u64,
    /// Execute commands from a script file (or '-' for stdin) and exit
    #[arg(long)]
    script: Option<PathBuf>,
}

fn main() {
    let args = Args::parse();
    let mut game = Game::new(args.seed);

    let mut remote: Option<RemoteInstrumentation> = if args.offline {
        None
    } else {
        match RemoteInstrumentation::connect(&args.connect, args.seed) {
            Ok(r) => {
                eprintln!(
                    "[keyhold] connected to Chronos at {} (recording: {})",
                    args.connect,
                    r.recording_id().unwrap_or("none")
                );
                Some(r)
            }
            Err(e) => {
                eprintln!(
                    "[keyhold] could not connect to Chronos at {} ({e}); running offline.",
                    args.connect
                );
                None
            }
        }
    };
    let mut null_instr = NullInstrumentation::new();

    if let Some(script_path) = args.script {
        let content = if script_path.as_os_str() == "-" {
            let mut buf = String::new();
            io::Read::read_to_string(&mut io::stdin(), &mut buf).expect("read stdin");
            buf
        } else {
            std::fs::read_to_string(&script_path).expect("read script file")
        };
        for line in content.lines() {
            let cmd = line.trim();
            if cmd.is_empty() || cmd.starts_with('#') {
                continue;
            }
            let instr: &mut dyn Instrumentation = match remote.as_mut() {
                Some(r) => r,
                None => &mut null_instr,
            };
            let out = game.step(cmd, instr);
            println!("> {cmd}\n{}", out.message);
        }
        if let Some(r) = remote {
            let _ = r.close();
        }
        return;
    }

    println!("Keyhold (seed {}). Type 'quit' to exit.", args.seed);
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("> ");
        let _ = stdout.flush();
        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let cmd = line.trim();
                if cmd.eq_ignore_ascii_case("quit") || cmd.eq_ignore_ascii_case("exit") {
                    break;
                }
                let instr: &mut dyn Instrumentation = match remote.as_mut() {
                    Some(r) => r,
                    None => &mut null_instr,
                };
                let out = game.step(cmd, instr);
                println!("{}", out.message);
            }
            Err(_) => break,
        }
    }
    if let Some(r) = remote {
        let _ = r.close();
    }
}
