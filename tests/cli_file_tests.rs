use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("devinit-cli-file-{name}-{}", std::process::id()));

    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_config(path: &Path) {
    fs::write(path, "services:\n  - name: redis\n    image: redis:7\n").unwrap();
}

fn run_cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_devinit"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("DevInit executable should start")
}

#[test]
fn check_uses_default_compile_yaml() {
    let dir = test_dir("default");
    write_config(&dir.join("compile.yaml"));

    let output = run_cli(&dir, &["check"]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!dir.join("docker-compose.yaml").exists());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn custom_file_with_spaces_supports_check_and_dry_run() {
    let dir = test_dir("custom");
    write_config(&dir.join("custom config.yaml"));

    let check = run_cli(&dir, &["check", "-f", "custom config.yaml"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );

    let preview = run_cli(
        &dir,
        &["compile", "--file", "custom config.yaml", "--dry-run"],
    );

    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );

    assert!(String::from_utf8_lossy(&preview.stdout).contains("docker-compose.yaml"));

    assert!(!dir.join("docker-compose.yaml").exists());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_custom_file_returns_error() {
    let dir = test_dir("missing");

    let output = run_cli(&dir, &["check", "-f", "missing.yaml"]);

    assert!(!output.status.success());

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("missing.yaml"));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn custom_file_compile_preserves_existing_output() {
    let dir = test_dir("overwrite");
    write_config(&dir.join("custom.yaml"));

    let first = run_cli(&dir, &["compile", "-f", "custom.yaml"]);
    assert!(first.status.success());

    let generated = dir.join("docker-compose.yaml");
    let original = fs::read(&generated).unwrap();

    let second = run_cli(&dir, &["compile", "-f", "custom.yaml"]);

    assert!(!second.status.success());
    assert_eq!(fs::read(&generated).unwrap(), original);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_json_returns_valid_document() {
    let dir = test_dir("check-json");
    write_config(&dir.join("compile.yaml"));

    let output = run_cli(&dir, &["check", "--json"]);
    assert!(output.status.success());

    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(value["status"], "success");
    assert_eq!(value["command"], "check");
    assert_eq!(value["valid"], true);
    assert_eq!(value["files_written"], 0);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_json_reports_missing_file() {
    let dir = test_dir("check-json-error");

    let output = run_cli(&dir, &["check", "--file", "missing.yaml", "--json"]);

    assert!(!output.status.success());

    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(value["status"], "error");
    assert_eq!(value["valid"], false);
    assert!(
        value["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("missing.yaml")
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dry_run_json_reports_planned_files() {
    let dir = test_dir("dry-run-json");
    write_config(&dir.join("compile.yaml"));

    let output = run_cli(&dir, &["compile", "--dry-run", "--json"]);

    assert!(output.status.success());

    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(value["status"], "success");
    assert_eq!(value["mode"], "dry-run");
    assert_eq!(value["summary"]["create"], 1);
    assert_eq!(value["files"][0]["action"], "create");

    assert!(!dir.join("docker-compose.yaml").exists());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn list_json_returns_services() {
    let dir = test_dir("list-json");

    let output = run_cli(&dir, &["list", "--json"]);
    assert!(output.status.success());

    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(value["status"], "success");
    assert_eq!(value["command"], "list");
    assert_eq!(value["total"], 12);
    assert_eq!(value["services"].as_array().unwrap().len(), 12);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_accepts_k8s_section_with_json_output() {
    let dir = test_dir("k8s-json-check");

    let config = r#"
services:
  - redis

k8s:
  redis-deployment:
    template: deployment
    name: redis-test
    image: redis:7
    port: 6379
"#;

    fs::write(dir.join("compile.yaml"), config).unwrap();

    let output = run_cli(&dir, &["check", "--json"]);

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(result["status"], "success");
    assert_eq!(result["valid"], true);

    // Docker Compose + Kubernetes Deployment.
    assert_eq!(result["planned_files"], 2);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_rejects_invalid_k8s_section() {
    let dir = test_dir("k8s-invalid");

    let config = r#"
services:
  - redis

k8s:
  invalid-deployment:
    template: deployment
    name: redis-test
    image: redis:7
    port: 70000
"#;

    fs::write(dir.join("compile.yaml"), config).unwrap();

    let output = run_cli(&dir, &["check", "--json"]);

    assert!(
        !output.status.success(),
        "Invalid Kubernetes configuration was accepted"
    );

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(result["status"], "error");
    assert_eq!(result["valid"], false);
    assert!(!result["errors"].as_array().unwrap().is_empty());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_json_reports_created_file() {
    let dir = test_dir("compile-json-create");
    write_config(&dir.join("compile.yaml"));

    let output = run_cli(&dir, &["compile", "--json"]);

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(result["status"], "success");
    assert_eq!(result["command"], "compile");
    assert_eq!(result["mode"], "write");
    assert_eq!(result["valid"], true);

    assert_eq!(result["created"][0], "docker-compose.yaml");
    assert_eq!(result["overwritten"].as_array().unwrap().len(), 0);

    assert_eq!(result["files"][0]["path"], "docker-compose.yaml");
    assert_eq!(result["files"][0]["action"], "create");

    assert_eq!(result["summary"]["create"], 1);
    assert_eq!(result["summary"]["overwrite"], 0);
    assert_eq!(result["summary"]["files_written"], 1);

    assert!(dir.join("docker-compose.yaml").is_file());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_json_reports_overwritten_file() {
    let dir = test_dir("compile-json-force");
    write_config(&dir.join("compile.yaml"));

    let generated = dir.join("docker-compose.yaml");
    fs::write(&generated, "old configuration").unwrap();

    let output = run_cli(&dir, &["compile", "--json", "--force"]);

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(result["status"], "success");
    assert_eq!(result["mode"], "write");

    assert_eq!(result["created"].as_array().unwrap().len(), 0);

    assert_eq!(result["overwritten"][0], "docker-compose.yaml");

    assert_eq!(result["files"][0]["action"], "overwrite");

    assert_eq!(result["summary"]["create"], 0);
    assert_eq!(result["summary"]["overwrite"], 1);
    assert_eq!(result["summary"]["files_written"], 1);

    let contents = fs::read_to_string(&generated).unwrap();

    assert_ne!(contents, "old configuration");
    assert!(contents.contains("redis"));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_json_refuses_overwrite_without_force() {
    let dir = test_dir("compile-json-conflict");
    write_config(&dir.join("compile.yaml"));

    let generated = dir.join("docker-compose.yaml");
    let original = "user-owned configuration";

    fs::write(&generated, original).unwrap();

    let output = run_cli(&dir, &["compile", "--json"]);

    assert!(!output.status.success());

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(result["status"], "error");
    assert_eq!(result["command"], "compile");
    assert_eq!(result["valid"], false);

    assert!(!result["errors"].as_array().unwrap().is_empty());

    assert_eq!(fs::read_to_string(&generated).unwrap(), original);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn list_json_contains_supported_versions() {
    let dir = test_dir("list-json-versions");

    let output = run_cli(&dir, &["list", "--json"]);

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    let services = result["services"]
        .as_array()
        .expect("services must be an array");

    assert!(!services.is_empty());

    for service in services {
        let name = service["name"].as_str().unwrap();

        let default_version = service["default_version"].as_str().unwrap();

        let versions = service["versions"]
            .as_array()
            .expect("versions must be an array");

        assert!(!versions.is_empty(), "{name} has no supported versions");

        assert!(
            versions
                .iter()
                .any(|version| { version.as_str() == Some(default_version) }),
            "{name}: default version {default_version} \
             is not in supported versions"
        );
    }

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn list_json_reports_known_service_versions() {
    let dir = test_dir("list-json-known-versions");

    let output = run_cli(&dir, &["list", "--json"]);

    assert!(output.status.success());

    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    let services = result["services"].as_array().unwrap();

    let find_service = |name: &str| {
        services
            .iter()
            .find(|service| service["name"] == name)
            .unwrap_or_else(|| panic!("Missing service: {name}"))
    };

    let postgres = find_service("postgresql");
    let redis = find_service("redis");

    assert!(
        postgres["versions"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("17"))
    );

    let redis_versions = redis["versions"].as_array().unwrap();

    assert!(redis_versions.contains(&serde_json::json!("6")));
    assert!(redis_versions.contains(&serde_json::json!("7")));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_generates_devinit_env() {
    let dir = test_dir("env-generation");

    fs::write(
        dir.join("compile.yaml"),
        "services:\n  - postgresql\n  - redis\n",
    )
    .unwrap();

    let output = run_cli(&dir, &["compile"]);

    assert!(output.status.success());

    let env = fs::read_to_string(dir.join(".env.devinit")).unwrap();

    assert!(env.contains("POSTGRES_USER=app"));
    assert!(env.contains("POSTGRES_DB=app"));

    let password = env
        .lines()
        .find_map(|line| line.strip_prefix("POSTGRES_PASSWORD="))
        .unwrap();

    assert_eq!(password.len(), 64);
    assert!(password.bytes().all(|ch| ch.is_ascii_hexdigit()));

    assert!(!String::from_utf8_lossy(&output.stdout).contains(password));

    assert!(!String::from_utf8_lossy(&output.stderr).contains(password));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn force_compile_preserves_existing_secrets() {
    let dir = test_dir("env-preservation");

    fs::write(dir.join("compile.yaml"), "services:\n  - postgresql\n").unwrap();

    assert!(run_cli(&dir, &["compile"]).status.success());

    let env_path = dir.join(".env.devinit");

    let original = fs::read(&env_path).unwrap();

    assert!(run_cli(&dir, &["compile", "--force"]).status.success());

    assert!(fs::read(&env_path).unwrap() == original);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dry_run_does_not_write_env_file() {
    let dir = test_dir("env-dry-run");

    fs::write(dir.join("compile.yaml"), "services:\n  - postgresql\n").unwrap();

    let output = run_cli(&dir, &["compile", "--dry-run", "--json"]);

    assert!(output.status.success());

    assert!(String::from_utf8_lossy(&output.stdout).contains(".env.devinit"));

    assert!(!dir.join(".env.devinit").exists());
    assert!(!dir.join("docker-compose.yaml").exists());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_preserves_user_env_file() {
    let dir = test_dir("user-env");

    fs::write(dir.join("compile.yaml"), "services:\n  - postgresql\n").unwrap();

    let original = "CUSTOM_VARIABLE=original\n";

    fs::write(dir.join(".env"), original).unwrap();

    assert!(run_cli(&dir, &["compile"]).status.success());

    assert_eq!(fs::read_to_string(dir.join(".env")).unwrap(), original);

    assert!(dir.join(".env.devinit").exists());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_skips_unnecessary_env_file() {
    let dir = test_dir("env-not-required");

    fs::write(dir.join("compile.yaml"), "services:\n  - redis\n").unwrap();

    assert!(run_cli(&dir, &["compile"]).status.success());

    assert!(!dir.join(".env.devinit").exists());

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_adds_missing_env_variables() {
    let dir = test_dir("env-merge");

    fs::write(dir.join("compile.yaml"), "services:\n  - postgresql\n").unwrap();

    fs::write(
        dir.join(".env.devinit"),
        "POSTGRES_PASSWORD=existing_secret\n",
    )
    .unwrap();

    let output = run_cli(&dir, &["compile", "--force"]);

    assert!(output.status.success());

    let env = fs::read_to_string(dir.join(".env.devinit")).unwrap();

    assert!(env.contains("POSTGRES_PASSWORD=existing_secret"));
    assert!(env.contains("POSTGRES_USER=app"));
    assert!(env.contains("POSTGRES_DB=app"));

    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn generated_env_has_private_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let dir = test_dir("env-permissions");

    fs::write(dir.join("compile.yaml"), "services:\n  - postgresql\n").unwrap();

    assert!(run_cli(&dir, &["compile"]).status.success());

    let mode = fs::metadata(dir.join(".env.devinit"))
        .unwrap()
        .permissions()
        .mode();

    assert_eq!(mode & 0o777, 0o600);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn builtin_services_generate_required_env() {
    let cases: &[(&str, &[&str])] = &[
        ("mysql", &["MYSQL_ROOT_PASSWORD", "MYSQL_DATABASE"]),
        ("mariadb", &["MARIADB_ROOT_PASSWORD", "MARIADB_DATABASE"]),
        ("mongodb", &["MONGO_ROOT_USERNAME", "MONGO_ROOT_PASSWORD"]),
        (
            "rabbitmq",
            &["RABBITMQ_DEFAULT_USER", "RABBITMQ_DEFAULT_PASS"],
        ),
        ("grafana", &["GRAFANA_ADMIN_USER", "GRAFANA_ADMIN_PASSWORD"]),
        ("s3", &["MINIO_ROOT_USER", "MINIO_ROOT_PASSWORD"]),
    ];

    for (service, keys) in cases {
        let dir = test_dir(&format!("builtin-env-{service}"));

        fs::write(
            dir.join("compile.yaml"),
            format!("services:\n  - {service}\n"),
        )
        .unwrap();

        let output = run_cli(&dir, &["compile"]);

        assert!(output.status.success(), "Failed to compile {service}");

        let env = fs::read_to_string(dir.join(".env.devinit")).unwrap();

        for key in *keys {
            let prefix = format!("{key}=");

            let value = env
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("Missing {key} for {service}"));

            assert!(!value.is_empty(), "{key} must not be empty");

            if key.ends_with("PASSWORD") || key.ends_with("PASS") {
                assert_eq!(value.len(), 64);

                assert!(value.bytes().all(|ch| ch.is_ascii_hexdigit()));
            }
        }

        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn kafka_generates_valid_cluster_id() {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let dir = test_dir("kafka-cluster-id");

    fs::write(dir.join("compile.yaml"), "services:\n  - kafka\n").unwrap();

    assert!(run_cli(&dir, &["compile"]).status.success());

    let env = fs::read_to_string(dir.join(".env.devinit")).unwrap();

    let id = env
        .lines()
        .find_map(|line| line.strip_prefix("KAFKA_CLUSTER_ID="))
        .unwrap();

    assert_eq!(id.len(), 22);
    assert!(!id.starts_with('-'));

    let decoded = URL_SAFE_NO_PAD.decode(id).unwrap();

    assert_eq!(decoded.len(), 16);
    assert_eq!(decoded[6] >> 4, 4);
    assert_eq!(decoded[8] & 0xc0, 0x80);

    assert!(run_cli(&dir, &["compile", "--force"]).status.success());

    assert!(fs::read_to_string(dir.join(".env.devinit")).unwrap() == env);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn external_credentials_are_not_generated() {
    let dir = test_dir("external-credentials");

    fs::write(dir.join("compile.yaml"), "services:\n  - ec2\n").unwrap();

    assert!(run_cli(&dir, &["compile"]).status.success());

    let env_path = dir.join(".env.devinit");

    let env = fs::read_to_string(&env_path).unwrap();

    assert!(env.lines().any(|line| { line == "LOCALSTACK_AUTH_TOKEN=" }));

    assert!(!env.contains("@external"));

    // An empty external credential must not prevent
    // infrastructure configuration from being regenerated.
    assert!(run_cli(&dir, &["compile", "--force"]).status.success());

    // Simulate a user-provided token.
    fs::write(&env_path, "LOCALSTACK_AUTH_TOKEN=user_provided_token\n").unwrap();

    assert!(run_cli(&dir, &["compile", "--force"]).status.success());

    assert_eq!(
        fs::read_to_string(&env_path).unwrap(),
        "LOCALSTACK_AUTH_TOKEN=user_provided_token\n"
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_warns_about_unprotected_env() {
    let dir = test_dir("env-git-warning");

    fs::write(dir.join("compile.yaml"), "services:\n  - postgresql\n").unwrap();

    let output = run_cli(&dir, &["compile"]);

    assert!(output.status.success());

    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains(".env.devinit contains sensitive values"));

    // The warning must also appear when the existing
    // environment file is preserved.
    let output = run_cli(&dir, &["compile", "--force"]);

    assert!(output.status.success());

    assert!(
        String::from_utf8_lossy(&output.stderr).contains(".env.devinit contains sensitive values")
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compile_respects_gitignore_but_warns_for_tracked_env() {
    use std::process::Command;

    // Git is optional at runtime.
    if !Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        return;
    }

    let dir = test_dir("env-gitignore");

    assert!(
        Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );

    fs::write(dir.join(".gitignore"), "/.env.devinit\n").unwrap();

    fs::write(dir.join("compile.yaml"), "services:\n  - postgresql\n").unwrap();

    let output = run_cli(&dir, &["compile"]);

    assert!(output.status.success());

    assert!(
        !String::from_utf8_lossy(&output.stderr).contains(".env.devinit contains sensitive values")
    );

    // Simulate a file that was accidentally added to Git.
    assert!(
        Command::new("git")
            .args(["add", "-f", "--", ".env.devinit"])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );

    let output = run_cli(&dir, &["compile", "--force"]);

    assert!(output.status.success());

    assert!(
        String::from_utf8_lossy(&output.stderr).contains(".env.devinit contains sensitive values")
    );

    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn compile_warns_about_insecure_env_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let dir = test_dir("env-insecure-permissions");

    fs::write(dir.join("compile.yaml"), "services:\n  - postgresql\n").unwrap();

    let output = run_cli(&dir, &["compile"]);

    assert!(output.status.success());

    let env_path = dir.join(".env.devinit");

    fs::set_permissions(&env_path, fs::Permissions::from_mode(0o644)).unwrap();

    let output = run_cli(&dir, &["compile", "--force"]);

    assert!(output.status.success());

    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains(".env.devinit has insecure permissions"));

    let mode = fs::metadata(&env_path).unwrap().permissions().mode() & 0o777;

    // DevInit must not silently modify user permissions.
    assert_eq!(mode, 0o644);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn builtin_services_bind_to_loopback_by_default() {
    let cases = [
        ("postgresql", 1),
        ("mysql", 1),
        ("mariadb", 1),
        ("mongodb", 1),
        ("redis", 1),
        ("kafka", 1),
        ("grafana", 1),
        ("prometheus", 1),
        ("rabbitmq", 2),
        ("elasticsearch", 1),
        ("s3", 2),
        ("ec2", 1),
    ];

    for (service, expected_ports) in cases {
        let dir = test_dir(&format!("safe-ports-{service}"));

        fs::write(
            dir.join("compile.yaml"),
            format!("services:\n  - {service}\n"),
        )
        .unwrap();

        let output = run_cli(&dir, &["compile"]);

        assert!(output.status.success(), "Failed to compile {service}");

        let contents = fs::read_to_string(dir.join("docker-compose.yaml")).unwrap();

        let compose: serde_yaml::Value = serde_yaml::from_str(&contents).unwrap();

        let ports = compose["services"][service]["ports"]
            .as_sequence()
            .expect("Service must declare ports");

        assert_eq!(
            ports.len(),
            expected_ports,
            "Unexpected number of ports for {service}"
        );

        for port in ports {
            let binding = port.as_str().expect("Expected short port syntax");

            assert!(
                binding.starts_with("127.0.0.1:"),
                "Unsafe default port for {service}: {binding}"
            );
        }

        fs::remove_dir_all(dir).unwrap();
    }
}
