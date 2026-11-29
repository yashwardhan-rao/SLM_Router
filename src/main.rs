use clap::Parser;
use slm_router::{
    app, calibrate,
    cli::{Cli, Command},
    config::{Config, locate},
    logging, setup, stats,
    warmup::warm_up,
};
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    // Double-clicked, or run bare before any config exists: start the wizard, not a usage error.
    let env_config = std::env::var("ROUTER_CONFIG").ok();
    if std::env::args_os().len() == 1 && locate::find(env_config.as_deref()).is_err() {
        return setup::bare().await;
    }
    match run(Cli::parse()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("slm-router: {e}");
            ExitCode::from(2)
        }
    }
}

async fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::Serve {
            config,
            bind,
            warmup,
        } => {
            let cfg = Config::load(&locate::find(config.as_deref())?, bind)?;
            for w in cfg.warnings() {
                eprintln!("slm-router: warning: {w}");
            }
            if warmup {
                warm_up(&cfg).await;
            }
            let listener = tokio::net::TcpListener::bind(&cfg.server.bind)
                .await
                .map_err(|e| {
                    let b = &cfg.server.bind;
                    format!(
                        "cannot bind {b}: {e}. If another program has that port, pass --bind \
                             with a free one, or run `slm-router setup` again to pick one"
                    )
                })?;
            eprintln!("slm-router: listening on http://{}", cfg.server.bind);
            axum::serve(listener, app::router(cfg))
                .with_graceful_shutdown(shutdown())
                .await
                .map_err(|e| e.to_string())
        }
        Command::Stats { config, since } => {
            match read_log(config.as_deref(), since.as_deref())? {
                Some(s) => println!("{}", stats::text(&s)),
                None => println!("no requests logged yet"),
            }
            Ok(())
        }
        Command::Report {
            config,
            since,
            json,
        } => {
            let s = read_log(config.as_deref(), since.as_deref())?
                .unwrap_or_else(|| stats::summarize(&b""[..], 0, None));
            match json {
                true => println!("{}", serde_json::to_string_pretty(&s).expect("plain data")),
                false => print!("{}", stats::markdown(&s, since.as_deref())),
            }
            Ok(())
        }
        Command::Calibrate {
            config,
            labels,
            min_local_recall,
            max_false_local,
        } => {
            let cfg = offline_config(config.as_deref())?;
            let text = std::fs::read_to_string(&labels)
                .map_err(|e| format!("cannot read {labels}: {e}"))?;
            let target = match (min_local_recall, max_false_local) {
                (Some(r), _) => calibrate::Target::MinLocalRecall(r),
                (_, Some(f)) => calibrate::Target::MaxFalseLocal(f),
                _ => calibrate::Target::F1,
            };
            let out = calibrate::threshold(&calibrate::parse(&text)?, &cfg.routing, target)?;
            println!("{}", calibrate::render(&out));
            Ok(())
        }
        Command::Route { config, prompts } => {
            let text = std::fs::read_to_string(&prompts)
                .map_err(|e| format!("cannot read {prompts}: {e}"))?;
            println!(
                "{}",
                slm_router::route::run(offline_config(config.as_deref())?, &text)?
            );
            Ok(())
        }
        Command::Setup { path, force } => {
            let o = setup::Opts::new(path, force)?;
            setup::run(&mut std::io::stdin().lock(), &mut std::io::stdout(), &o).await
        }
        Command::Init { path, force } => {
            slm_router::init::write(std::path::Path::new(&path), force)?;
            println!(
                "wrote {path}: set your models and api_key_env, then run `slm-router serve --config {path}`"
            );
            Ok(())
        }
    }
}

/// The log summarised over the `--since` window; None when nothing has been logged yet.
fn read_log(config: Option<&str>, since: Option<&str>) -> Result<Option<stats::Summary>, String> {
    let since = since.map(stats::parse_duration).transpose()?;
    let cfg = offline_config(config)?;
    match std::fs::File::open(&cfg.log.path) {
        Ok(f) => {
            let log = std::io::BufReader::new(f);
            Ok(Some(stats::summarize(log, logging::now_ms(), since)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", cfg.log.path)),
    }
}

/// Config for the offline commands: serve-only checks (bind, ROUTER_API_KEY) do not apply.
fn offline_config(given: Option<&str>) -> Result<Config, String> {
    let path = locate::find(given)?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Config::from_toml(&text)
}

/// Ctrl+C, or SIGTERM from systemd / `docker stop`: stop accepting, let open requests finish and log.
async fn shutdown() {
    let ctrl_c = async {
        // A handler that cannot be installed must not read as a signal.
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = term => {}
    }
    eprintln!("slm-router: shutting down; waiting for open requests");
}
