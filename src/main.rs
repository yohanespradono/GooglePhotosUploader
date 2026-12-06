use clap::Parser;
use gpmfix::cli::{Cli, Command};

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(Command::Fix(args)) => gpmfix::fix::run(args),
        Some(Command::Upload(args)) => gpmfix::upload_cmd::run(args),
        Some(Command::Auth(args)) => gpmfix::auth_cmd::run(args),
        None => gpmfix::fix::run(cli.fix),
    };
    match result {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(2);
        }
    }
}
