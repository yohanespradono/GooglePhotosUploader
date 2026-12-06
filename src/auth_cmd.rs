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

            println!("Opening the browser for Google Photos login...");
            println!("If it does not open automatically, open this URL:\n\n{url}\n");
            if webbrowser::open(&url).is_err() {
                eprintln!("(warning: failed to open the browser automatically)");
            }

            let code = server.wait_for_code(&state)?;
            let token = oauth.exchange_code(&code, &redirect_uri, &pkce.verifier)?;
            authstore::save_token(&paths.token, &token)?;
            println!("Login successful. Token saved to {}", paths.token.display());
            Ok(0)
        }
        AuthCommand::Status => match authstore::load_token(&paths.token)? {
            Some(token) => {
                let now = chrono::Utc::now().timestamp();
                println!("Token   : {}", paths.token.display());
                println!("Scope   : {}", token.scope);
                println!("Access  : expires in {} seconds", token.expires_at - now);
                println!(
                    "Refresh : {}",
                    if token.refresh_token.is_some() {
                        "present"
                    } else {
                        "missing"
                    }
                );
                Ok(0)
            }
            None => {
                println!("Not logged in. Run `gpmfix auth login`.");
                Ok(1)
            }
        },
        AuthCommand::Logout => {
            if paths.token.is_file() {
                std::fs::remove_file(&paths.token)?;
                println!("Token deleted: {}", paths.token.display());
            } else {
                println!("No token to delete.");
            }
            Ok(0)
        }
    }
}
