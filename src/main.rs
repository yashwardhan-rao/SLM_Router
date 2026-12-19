use clap::Parser;
use slm_router::{
    ask, background, calibrate,
    cli::{Cli, Command},
    config::{Config, locate},
    label, logging, login, serve, setup, stats,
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
            serve::run(cfg, warmup).await
        }
        Command::Ask {
            text,
            model,
            session,
            url,
            config,
        } => {
            let text = ask::read_question(text)?;
            // From the config, the key is found the way `serve` finds it: environment, then `.env`.
            let (url, key) = match url {
                Some(u) => (u, std::env::var("ROUTER_API_KEY").ok()),
                None => {
                    let path = locate::find(config.as_deref())?;
                    let cfg = offline_config(Some(&path.to_string_lossy()))?;
                    let key = slm_router::dotenv::lookup(&path)?("ROUTER_API_KEY");
                    let url = match ask::reachable(&cfg.server.bind) {
                        true => ask::url_from_bind(&cfg.server.bind),
                        false => {
                            eprintln!("slm-router: {}", ask::NO_ROUTER);
                            serve::in_process(&path).await?
                        }
                    };
                    (url, key)
                }
            };
            let key = key.filter(|k| !k.is_empty());
            let mut out = std::io::stdout();
            ask::ask(
                &url,
                key.as_deref(),
                &text,
                &model,
                session.as_deref(),
                &mut out,
            )
            .await
        }
        Command::Stats {
            config,
            since,
            watch,
        } => stats::print(|| read_log(config.as_deref(), since.as_deref()), watch),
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
            let labels = match labels {
                Some(l) => l.into(),
                None => label::labels_file(&locate::find(config.as_deref())?),
            };
            let text = std::fs::read_to_string(&labels)
                .map_err(|e| format!("cannot read {}: {e}", labels.display()))?;
            let target = match (min_local_recall, max_false_local) {
                (Some(r), _) => calibrate::Target::MinLocalRecall(r),
                (_, Some(f)) => calibrate::Target::MaxFalseLocal(f),
                _ => calibrate::Target::F1,
            };
            let out = calibrate::threshold(&calibrate::parse(&text)?, &cfg.routing, target)?;
            println!("{}", calibrate::render(&out));
            Ok(())
        }
        Command::Label { label, id, config } => {
            let prompts = offline_config(config.as_deref())?.log.prompts_path.ok_or(
                "prompts are not saved: set prompts_path under [log] in the config, restart the \
                 router, then label the answers you get",
            )?;
            let labels = label::labels_file(&locate::find(config.as_deref())?);
            let at = std::path::Path::new(&prompts);
            println!("{}", label::label(at, &labels, id.as_deref(), &label)?);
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
        Command::Start { config, at_login } => {
            let path = locate::find(config.as_deref())?;
            background::start(&path).await?;
            if at_login {
                let f = login::enable(&path)?;
                println!("It starts at login too ({}).", f.display());
            }
            Ok(())
        }
        Command::Stop { config, at_login } => {
            if at_login {
                match login::disable()? {
                    Some(f) => println!("It no longer starts at login (removed {}).", f.display()),
                    None => println!("It was not set to start at login."),
                }
            }
            match background::stop(&locate::find(config.as_deref())?).await? {
                Some(pid) => println!("Stopped the router (process {pid})."),
                None => println!("The router is not running."),
            }
            Ok(())
        }
        Command::Status { config } => {
            println!("{}", background::status(&locate::find(config.as_deref())?)?);
            if let Some(f) = login::this_file().filter(|f| f.exists()) {
                println!("It starts at login ({}).", f.display());
            }
            Ok(())
        }
        Command::Setup { path, force } => {
            let o = setup::Opts::new(path, force)?;
            match setup::run(&mut std::io::stdin().lock(), &mut std::io::stdout(), &o).await? {
                true => setup::start(&o.path).await,
                false => Ok(()),
            }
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
            let s = stats::summarize(log, logging::now_ms(), since);
            Ok(Some(s.priced(&cfg.ladder(), logging::now_ms())))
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
