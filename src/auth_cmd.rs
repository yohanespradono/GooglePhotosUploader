use crate::auth_server::LoopbackServer;
use crate::authstore;
use crate::cli::{AuthArgs, AuthCommand};
use crate::oauth::OAuth;
use anyhow::Result;

pub fn run(args: AuthArgs) -> Result<i32> {
    let paths = authstore::resolve_paths(&args.auth);
    if args.verbose > 0 {
        eprintln!(
            "[verbose] config={} token={}",
            paths.config.display(),
            paths.token.display()
        );
    }

    match args.command {
        AuthCommand::Login { force } => {
            let oauth = authstore::resolve_credentials(&args.auth, &paths)?;
            let server = LoopbackServer::bind()?;
            let redirect_uri = server.redirect_uri();
            let pkce = OAuth::new_pkce();
            let state = OAuth::new_state();
            let url = oauth.build_auth_url(&redirect_uri, &pkce, &state, force);

            println!("Membuka browser untuk login Google Photos...");
            println!("Jika tidak terbuka otomatis, buka URL ini:\n\n{url}\n");
            if webbrowser::open(&url).is_err() {
                eprintln!("(peringatan: gagal membuka browser otomatis)");
            }

            let code = server.wait_for_code(&state)?;
            let token = oauth.exchange_code(&code, &redirect_uri, &pkce.verifier)?;
            authstore::save_token(&paths.token, &token)?;
            println!(
                "Login berhasil. Token disimpan di {}",
                paths.token.display()
            );
            Ok(0)
        }
        AuthCommand::Status => match authstore::load_token(&paths.token)? {
            Some(token) => {
                let now = chrono::Utc::now().timestamp();
                println!("Token   : {}", paths.token.display());
                println!("Scope   : {}", token.scope);
                println!(
                    "Akses   : kedaluwarsa dalam {} detik",
                    token.expires_at - now
                );
                println!(
                    "Refresh : {}",
                    if token.refresh_token.is_some() {
                        "ada"
                    } else {
                        "tidak ada"
                    }
                );
                Ok(0)
            }
            None => {
                println!("Belum login. Jalankan `gpmfix auth login`.");
                Ok(1)
            }
        },
        AuthCommand::Logout => {
            if paths.token.is_file() {
                std::fs::remove_file(&paths.token)?;
                println!("Token dihapus: {}", paths.token.display());
            } else {
                println!("Tidak ada token untuk dihapus.");
            }
            Ok(0)
        }
    }
}
