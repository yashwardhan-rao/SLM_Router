//! `slm-router` with no subcommand: the setup wizard, or usage when a config is named.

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
