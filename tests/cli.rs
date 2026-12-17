use clap::Parser;
use slm_router::cli::{Cli, Command};

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once("slm-router").chain(args.iter().copied()))
}

#[test]
fn serve_takes_config_bind_and_warmup() {
    let cli = parse(&[
        "serve",
        "--config",
        "a.toml",
        "--bind",
        "127.0.0.1:9",
        "--warmup",
    ])
    .unwrap();
    let Command::Serve {
        config,
        bind,
        warmup,
    } = cli.command
    else {
        panic!("expected serve")
    };
    assert_eq!(
        (config.as_deref(), bind.as_deref(), warmup),
        (Some("a.toml"), Some("127.0.0.1:9"), true)
    );
}

#[test]
fn serve_leaves_the_config_to_lookup_and_runs_without_warmup() {
    let Command::Serve {
        config,
        bind,
        warmup,
    } = parse(&["serve"]).unwrap().command
    else {
        panic!()
    };
    // None: `config::locate` then tries ./slm-router.toml, then the user config dir.
    assert_eq!((config, bind, warmup), (None, None, false));
}

#[test]
fn setup_takes_an_optional_path_and_force() {
    let Command::Setup { path, force } = parse(&["setup"]).unwrap().command else {
        panic!("expected setup")
    };
    assert_eq!((path, force), (None, false));
    let cli = parse(&["setup", "--path", "x.toml", "--force"]).unwrap();
    let Command::Setup { path, force } = cli.command else {
        panic!("expected setup")
    };
    assert_eq!((path.as_deref(), force), (Some("x.toml"), true));
}

#[test]
fn stats_takes_config_and_since() {
    let cli = parse(&["stats", "--since", "24h"]).unwrap();
    let Command::Stats { since, .. } = cli.command else {
        panic!("expected stats")
    };
    assert_eq!(since.as_deref(), Some("24h"));
}

#[test]
fn stats_watch_is_off_by_default_two_seconds_bare_or_the_given_value() {
    let watch = |args: &[&str]| match parse(args).unwrap().command {
        Command::Stats { watch, .. } => watch,
        _ => panic!("expected stats"),
    };
    assert_eq!(watch(&["stats"]), None);
    assert_eq!(watch(&["stats", "--watch"]), Some(2));
    assert_eq!(watch(&["stats", "--watch", "5", "--since", "1h"]), Some(5));
}

#[test]
fn calibrate_takes_config_and_labels() {
    let cli = parse(&["calibrate", "--labels", "f.jsonl", "--config", "c.toml"]).unwrap();
    let Command::Calibrate {
        config,
        labels,
        min_local_recall,
        max_false_local,
    } = cli.command
    else {
        panic!("expected calibrate")
    };
    assert_eq!(
        (config.as_deref(), labels.as_deref()),
        (Some("c.toml"), Some("f.jsonl"))
    );
    assert_eq!((min_local_recall, max_false_local), (None, None));
    // Without --labels it reads the file `slm-router label` writes.
    let Command::Calibrate { labels, .. } = parse(&["calibrate"]).unwrap().command else {
        panic!("expected calibrate")
    };
    assert_eq!(labels, None);
    assert!(parse(&["label", "maybe"]).is_err());
    let cli = parse(&["calibrate", "--labels", "f", "--min-local-recall", "0.95"]).unwrap();
    let Command::Calibrate {
        min_local_recall, ..
    } = cli.command
    else {
        panic!("expected calibrate")
    };
    assert_eq!(min_local_recall, Some(0.95));
    let both = ["--min-local-recall", "0.9", "--max-false-local", "0.1"];
    assert!(parse(&[&["calibrate", "--labels", "f"][..], &both].concat()).is_err());
    assert!(parse(&["calibrate", "--labels", "f", "--max-false-local", "2"]).is_err());
}

#[test]
fn init_defaults_to_local_config_without_force() {
    let Command::Init { path, force } = parse(&["init"]).unwrap().command else {
        panic!("expected init")
    };
    assert_eq!((path.as_str(), force), ("slm-router.toml", false));
    let Command::Init { path, force } = parse(&["init", "--path", "x.toml", "--force"])
        .unwrap()
        .command
    else {
        panic!("expected init")
    };
    assert_eq!((path.as_str(), force), ("x.toml", true));
}

#[test]
fn report_takes_config_since_and_json() {
    let Command::Report { since, json, .. } = parse(&["report"]).unwrap().command else {
        panic!("expected report")
    };
    assert_eq!((since, json), (None, false));
    let cli = parse(&["report", "--since", "24h", "--json"]).unwrap();
    let Command::Report { since, json, .. } = cli.command else {
        panic!("expected report")
    };
    assert_eq!((since.as_deref(), json), (Some("24h"), true));
}

#[test]
fn unknown_or_missing_subcommands_fail() {
    assert!(parse(&["explode"]).is_err());
    assert!(parse(&[]).is_err());
}

#[test]
fn route_works_but_is_hidden_from_help() {
    let cli = parse(&["route", "--prompts", "p.jsonl"]).unwrap();
    assert!(matches!(cli.command, Command::Route { .. }));
    use clap::CommandFactory;
    let help = Cli::command().render_help().to_string();
    // A listed command is an indented line starting with its name ("router" in the about text is not).
    let listed = |name: &str| {
        help.lines()
            .any(|l| l.trim_start().starts_with(&format!("{name} ")))
    };
    assert!(listed("calibrate") && !listed("route"), "{help}");
}

/// The binary run with no arguments in an empty folder with no user config, and stdin closed.
fn bare(router_config: Option<&str>) -> std::process::Output {
    let n = format!(
        "slmr-bare-{}-{}",
        std::process::id(),
        router_config.is_some()
    );
    let dir = std::env::temp_dir().join(n);
    std::fs::create_dir_all(&dir).unwrap();
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_slm-router"));
    cmd.current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .env("APPDATA", &dir)
        .env("XDG_CONFIG_HOME", &dir)
        .env("HOME", &dir)
        // Nothing listens on port 1, so the wizard never reaches a real Ollama.
        .env("OLLAMA_HOST", "127.0.0.1:1")
        .env_remove("ROUTER_CONFIG");
    if let Some(c) = router_config {
        cmd.env("ROUTER_CONFIG", c);
    }
    let out = cmd.output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn a_bare_run_starts_setup_only_when_no_config_can_be_found() {
    let o = bare(None);
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(stdout.contains("Ollama is not answering"), "{stdout}");
    assert!(stdout.contains("Press Enter to close"), "{stdout}");
    assert_eq!(o.status.code(), Some(2));
    // ROUTER_CONFIG names a config, so this is a plain run without a subcommand: usage, no wizard.
    let o = bare(Some("elsewhere.toml"));
    let (stdout, stderr) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    assert!(
        !stdout.contains("Ollama") && stderr.contains("Usage"),
        "{stdout}\n{stderr}"
    );
}
