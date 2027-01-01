//! Setup run again over a config that already has a cloud tier.

mod common;
use common::{Ollama, TempDir, fake_ollama, tag};
use slm_router::{config::Config, setup};

const OLD: &str = "[log]\npath = \"l\"\n\
    [[tier]]\nname = \"local\"\nbase_url = \"http://127.0.0.1:9/v1\"\nmodel = \"old\"\nlocal = true\n\
    [[tier]]\nname = \"big\"\nbase_url = \"https://x.test/v1\"\nmodel = \"big-model\"\n\
    api_key_env = \"BIG_KEY\"\nlocal = false\nhard = true\nfailover_on_429 = true\n";

async fn again(answers: &str) -> (String, Config, String) {
    let models = vec![tag("llama3.2:1b", 1_321_098_329, &["completion", "tools"])];
    let (ollama, _) = fake_ollama(Ollama {
        models,
        ..Default::default()
    })
    .await;
    let dir = TempDir::new();
    let path = dir.0.join("slm-router.toml");
    std::fs::write(&path, OLD).unwrap();
    let o = setup::Opts {
        ollama,
        path: path.clone(),
        force: true,
        hide_key: false,
        login: None,
        bind: None,
    };
    let mut out = Vec::new();
    setup::run(&mut answers.as_bytes(), &mut out, &o)
        .await
        .unwrap();
    let cfg = Config::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let bak = std::fs::read_to_string(dir.0.join("slm-router.toml.bak")).unwrap();
    (String::from_utf8(out).unwrap(), cfg, bak)
}

#[tokio::test]
async fn enter_keeps_the_cloud_tier_and_only_skip_drops_it() {
    // Pick the model, Enter at the cloud menu, save prompts.
    let (out, cfg, bak) = again("1\n\ny\n").await;
    let l = cfg.ladder();
    assert_eq!(l.len(), 2, "{out}");
    assert_eq!(l[0].model, "llama3.2:1b");
    assert!(l[0].max_context_tokens.is_some(), "long prompts move up");
    let t = &l[1];
    assert_eq!((t.name.as_str(), t.model.as_str()), ("big", "big-model"));
    assert!(t.hard && t.failover_on_429, "every setting is kept");
    assert_eq!(t.api_key_env.as_deref(), Some("BIG_KEY"));
    assert!(cfg.log.prompts_path.is_some());
    assert!(
        out.contains("Enter to keep big-model")
            && !out.contains("Everything stays on this machine.")
    );
    assert_eq!(bak, OLD);

    let (_, cfg, bak) = again("1\n1\n").await;
    assert_eq!(cfg.ladder().len(), 1);
    assert_eq!(bak, OLD);
}
