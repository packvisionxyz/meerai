use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use meerai_common::settings::AppSettings;
use meerai_session::SessionId;
use meerai_store::Store;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("meerai-config-cli-{}", SessionId::new()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_meerai"))
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("MEERAI_DB_PATH", self.0.join("config.db"))
            .env("MEERAI_HUB_DB_PATH", self.0.join("hub.db"))
            .env("MEERAI_DISABLE_KEYCHAIN", "1")
            .env("MEERAI_VAULT_PASSPHRASE", "fixture-agent")
            .env("MEERAI_HUB_VAULT_PASSPHRASE", "fixture-hub")
            .env("CONFIG_TEST_API_KEY", "expanded-key-not-for-export")
            .args(args)
            .output()
            .unwrap()
    }

    fn import(&self, yaml: &str) -> Output {
        fs::write(self.0.join("import.yml"), yaml).unwrap();
        self.run(&["config", "import", "import.yml"])
    }

    fn export(&self) -> String {
        let out = self.run(&["config", "export"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stderr.is_empty());
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn config_round_trips_only_user_settings() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join(".meerai")).unwrap();
    fs::write(
        fixture.0.join(".meerai/settings.yml"),
        "context: {max_steps_per_turn: 1}\n",
    )
    .unwrap();
    let store = Store::open(fixture.0.join("config.db")).unwrap();
    store.config().set("ui_tabs", "unrelated-config").unwrap();
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO vault_secrets VALUES ('vault-only-provider', 'api', zeroblob(12), zeroblob(32), 0)",
            [],
        )?;
        Ok(())
    }).unwrap();

    let input = "\
active_provider: example
providers:
  example:
    apiKey: '${CONFIG_TEST_API_KEY}'
    options:
      api_key: '{env:CONFIG_TEST_API_KEY}'
    model: user-model
";
    let out = fixture.import(input);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let exported = fixture.export();
    for excluded in [
        "context:",
        "unrelated-config",
        "vault-only-provider",
        "expanded-key-not-for-export",
    ] {
        assert!(!exported.contains(excluded));
    }
    let expected: AppSettings = serde_yaml::from_str(input).unwrap();
    assert_eq!(
        serde_yaml::from_str::<AppSettings>(&exported).unwrap(),
        expected
    );

    let dest = Fixture::new();
    assert!(dest.import("active_model: old-model").status.success());
    assert!(dest.import(&exported).status.success());
    assert_eq!(dest.export(), exported);
}

#[test]
fn config_rejects_invalid_imports_without_changing_settings_or_echoing_keys() {
    let fixture = Fixture::new();
    assert!(fixture.import("active_model: keep-me").status.success());
    let previous = fixture.export();
    for (yaml, message) in [
        (
            "providers: {example: {api_key: literal-secret}}",
            "bare environment references",
        ),
        (
            "providers: {example: {options: {apiKey: '${KEY|literal-secret}'}}}",
            "bare environment references",
        ),
        (
            "providers: {example: {options: {api_key: literal-secret}}}",
            "bare environment references",
        ),
        ("providers: [literal-secret", "invalid config YAML"),
        ("providers: literal-secret", "invalid user settings"),
        ("", "expected a user settings mapping"),
    ] {
        let out = fixture.import(yaml);
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success());
        assert!(stderr.contains(message), "{stderr}");
        assert!(!stderr.contains("literal-secret"));
        assert!(out.stdout.is_empty());
    }
    assert_eq!(fixture.export(), previous);
}

#[test]
fn config_help_and_invalid_arguments_do_not_need_a_database() {
    let fixture = Fixture::new();
    for args in [
        &["config", "--help"][..],
        &["config", "export", "--help"],
        &["config", "import", "--help"],
        &["config", "import-wireguard", "--help"],
        &["config", "--hub", "remove-wireguard", "--help"],
    ] {
        let out = fixture.run(args);
        assert!(out.status.success());
        let help = String::from_utf8(out.stdout).unwrap();
        assert!(help.contains("config [--hub] export"));
        assert!(help.contains("config [--hub] import <PATH>"));
        assert!(help.contains("config [--hub] import-wireguard <PATH> [--replace]"));
        assert!(help.contains("config [--hub] remove-wireguard --yes"));
    }
    for args in [
        &["config"][..],
        &["config", "import"],
        &["config", "import", "one.yml", "two.yml"],
        &["config", "export", "file.yml"],
        &["config", "import", "settings.yml", "--replace"],
        &["config", "import-wireguard"],
        &["config", "import-wireguard", "--replace"],
        &["config", "import-wireguard", "one.conf", "two.conf"],
        &["config", "import-wireguard", "wg.conf", "--yes"],
        &["config", "remove-wireguard"],
        &["config", "--hub", "remove-wireguard", "--replace"],
        &["config", "remove-wireguard", "--yes", "extra"],
    ] {
        assert!(!fixture.run(args).status.success());
    }
    assert!(!fixture.0.join("config.db").exists());
    assert!(!fixture.0.join("hub.db").exists());
}

#[test]
fn wireguard_rejects_malformed_import_without_echoing_private_data() {
    let fixture = Fixture::new();
    fs::write(
        fixture.0.join("bad.conf"),
        "[Interface]\nPrivateKey = not-a-key-secret\n[Peer]\nPresharedKey = also-secret\n",
    )
    .unwrap();
    let out = fixture.run(&["config", "import-wireguard", "bad.conf"]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(!stderr.contains("secret"));
    assert!(!fixture.export().contains("secret"));
}

#[test]
fn wireguard_import_and_removal_require_explicit_profile_and_replacement() {
    let fixture = Fixture::new();
    let private = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
    let psk = "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=";
    let contents = format!(
        "[Interface]\nPrivateKey = {private}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\
         [Peer]\nPublicKey = AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=\n\
         PresharedKey = {psk}\nEndpoint = 192.0.2.1:51820\nAllowedIPs = 0.0.0.0/0\n"
    );
    let file = fixture.0.join("client.conf");
    fs::write(&file, &contents).unwrap();
    let import = ["config", "import-wireguard", "client.conf"];
    let hub_import = ["config", "--hub", "import-wireguard", "client.conf"];
    let out = fixture.run(&hub_import);
    let diagnostic = String::from_utf8(out.stderr).unwrap();
    assert!(!diagnostic.contains(private) && !diagnostic.contains(psk));
    assert!(out.status.success(), "{diagnostic}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        "pOCSkrZRwni5dyxWn1+puxPZBrRqtoyd+dwrRAn4ogk="
    );
    assert!(diagnostic.contains("mode: wireguard"));
    assert!(
        diagnostic
            .replace('\\', "/")
            .contains("meerai/hub/config.yml")
    );
    assert!(!fixture.0.join("config.db").exists());
    assert!(!fixture.0.join("config/meerai/hub/config.yml").exists());
    assert!(fixture.run(&import).status.success());
    assert!(!fixture.run(&hub_import).status.success());
    assert!(
        fixture
            .run(&[
                "config",
                "import-wireguard",
                "client.conf",
                "--hub",
                "--replace"
            ])
            .status
            .success()
    );
    let exported = fixture.export();
    assert!(!exported.contains(private) && !exported.contains(psk));
    assert!(
        fixture
            .run(&["config", "--hub", "remove-wireguard", "--yes"])
            .status
            .success()
    );
    assert!(fixture.run(&hub_import).status.success());
    assert!(!fixture.run(&import).status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), contents);
}
