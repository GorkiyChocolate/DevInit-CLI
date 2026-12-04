# DevInit CLI

**Define once. Validate safely. Generate infrastructure configurations with confidence.**

DevInit is a Rust command-line tool for declarative infrastructure configuration generation. Describe the infrastructure you need in a `compile.yaml` file, validate it, and generate configuration files for **Docker Compose, Kubernetes, GitHub Actions, and GitLab CI/CD**.

DevInit follows a simple philosophy: **minimum configuration, maximum automation**. It favors sensible defaults, optional advanced settings, offline-first service recipes, safe file handling, and actionable errors.

> **Version:** `1.0.0`
> **Platforms:** Linux x86-64 (GNU/glibc), Windows x86-64
> **License:** Apache-2.0 — see [LICENSE](LICENSE)

## What DevInit does

- **Declarative generation:** Generate supported Docker Compose, Kubernetes, GitHub Actions, and GitLab CI/CD files from one `compile.yaml`.
- **Dockerfile discovery:** Opt in to detecting Dockerfiles in your project and adding their build contexts to the generated Compose configuration.
- **Offline-first registry:** Use 12 packaged service recipes and supported versions without relying on a web backend.
- **Reusable presets:** Define global service, Kubernetes, and CI/CD presets and apply controlled project-level overrides.
- **Safe generation:** Validate with `check`, preview with `compile --dry-run`, and avoid overwriting files unless `--force` is explicitly supplied.
- **Resource downloads:** Download approved Docker images and, on supported Linux platforms, verified `kubectl` and Helm binaries.
- **Automatic environment configuration:** Generate
  `.env.devinit` with secure credentials when required
  by service recipes.

- **Transactional generation:** Stage output files
  before installation and roll back recoverable
  filesystem failures.

- **Secure defaults:** Bind built-in service ports
  to localhost and preserve existing credentials
  during recompilation.

DevInit **generates configuration files**. `compile` does not build images, start containers, deploy workloads, install dependencies, or provision cloud resources. Its validation is not a replacement for Docker Compose, Kubernetes API, or CI provider validation.

## Quick start

Create `compile.yaml` in your project directory:

```yaml
services:
  - name: backend
    image: nginx:alpine
    ports: ["8080:80"]
  - name: postgresql
    version: "17"
  - name: redis
    version: "7"
```

Run these commands from that directory:

```bash
devinit check
devinit compile --dry-run
devinit compile
docker compose --env-file .env.devinit up -d
```

The example generates `docker-compose.yaml`. The first compile creates the file; subsequent compiles refuse to overwrite it by default. Use `devinit compile --dry-run --force` to preview a replacement and `devinit compile --force` only when you intend to overwrite existing generated files.


DevInit generates `docker-compose.yaml` and, when
required by selected service recipes, `.env.devinit`.

Passwords are generated automatically using secure
random values. Existing environment values are
preserved during subsequent compilation, including
compilation with `--force`.

Add the generated environment file to `.gitignore`:

```gitignore
.env.devinit
.devinit-*.tmp
.devinit-*.bak
```

Never commit generated credentials.

If no environment variables are required, DevInit
does not create `.env.devinit`. In that case, start
Docker Compose normally:

```bash
docker compose up -d
```

External credentials, such as `LOCALSTACK_AUTH_TOKEN`,
must be supplied by the user.

### Discover existing Dockerfiles

Given `backend/Dockerfile` and `frontend/Dockerfile` in your project, use:

```yaml
services:
  - docker: true
  - name: redis
    version: "7"
```

DevInit discovers the Dockerfiles and creates Compose build services with appropriate contexts, alongside Redis. The discovery directive is **`- docker: true` inside `services`**. A top-level `docker_discovery: true` is not valid.

### Kubernetes and CI/CD

Use `k8s` for Kubernetes templates or raw resources and `cicd` for supported pipeline definitions:

```yaml
k8s:
  backend:
    template: deployment
    name: backend
    image: nginx:alpine
    replicas: 2
    port: 80
  backend-service:
    template: service
    name: backend
    target: backend
    port: 80
    targetPort: 80
cicd:
  provider: github
  triggers:
    - type: push
      branches: [main]
  jobs:
    - name: build
      steps:
        - name: Checkout
          action: checkout
        - name: Build
          action: run
          command: cargo build
```

This creates Kubernetes files under `k8s/` and a GitHub Actions workflow at `.github/workflows/devinit.yml`. The CI job above is illustrative for a Rust project; choose commands appropriate for your own codebase. See [Configuration Reference](docs/CONFIG_REFERENCE.md) for supported syntax.


### Kubernetes configuration formats

DevInit supports two Kubernetes configuration mechanisms:

- `kubernetes`: the original structured Deployment configuration,
  which generates a Kubernetes Deployment and, when applicable,
  a Service.
- `k8s`: the newer manifest configuration mechanism supporting
  predefined templates and custom Kubernetes resources.

For new projects, prefer `k8s` because it provides more flexible
manifest generation.

Both mechanisms remain supported for compatibility. They may
be used in the same project, provided their generated output
paths do not conflict.

DevInit validates supported configuration structures and output
paths, but does not replace validation against a Kubernetes
cluster or the complete Kubernetes API schema.

The `kubernetes` field has not been removed or formally deprecated
in this release.


## Installation

DevInit provides prebuilt packages for Linux and Windows.
Rust and Cargo are not required to run the packaged CLI.

> **Release status:** `1.0.0-rc.2` is the latest published
> release candidate. Linux and Windows packages are available
> through GitHub Releases. The `1.0.0-rc.3` release is in development.

### Linux x86-64

The Linux installer is designed to download the official
release, verify its SHA-256 checksum, and install DevInit
into a directory already available through PATH.

The intended installation command for stable releases is:

```bash
curl -fsSL https://raw.githubusercontent.com/GorkiyChocolate/DevInit-CLI/development/scripts/install.sh -o install.sh
bash install.sh
```

Review the installation script before executing it.
Until a stable release is published, use an explicitly
selected version:

```bash
DEVINIT_VERSION=v1.0.0 bash install.sh
```

The installer prefers `~/.local/bin` when it is already
in PATH. Otherwise, it can use `/usr/local/bin` with sudo.
It does not require users to manually edit shell profiles.

Linux support currently targets x86-64 systems using glibc.
Alpine Linux and other architectures are not covered by
this release package.

### Windows x86-64

Download `DevInit-Setup-<version>.exe` from
[GitHub Releases](https://github.com/GorkiyChocolate/DevInit-CLI/releases)
when available.

The installer targets the current user's application
directory and is designed to register DevInit in the
user's PATH without administrator privileges.

After installation, open a new PowerShell terminal:

```powershell
devinit --version
devinit list
```

Automatic PATH registration and uninstall behavior are
implemented but still awaiting Windows integration testing.

A portable ZIP package is also planned.

### Build from source

Requires Git and a Rust toolchain supporting edition 2024.

```bash
git clone https://github.com/GorkiyChocolate/DevInit-CLI.git
cd DevInit-CLI
git switch development
cargo build --release --locked
./target/release/devinit --version
```

On Windows, the executable is
`target\release\devinit.exe`.

### Verify installation

```bash
devinit --version
devinit list
```

The 12 built-in service definitions are embedded in
the compiled executable. They work without an external
service registry or a running DevInit backend.

## Built-in service registry

`devinit list` shows the packaged recipes and their default versions. There are currently **12**:

| Recipe | Description |
| --- | --- |
| `postgresql` | PostgreSQL relational database |
| `mysql` | MySQL relational database |
| `mariadb` | MariaDB relational database |
| `mongodb` | MongoDB document database |
| `redis` | Redis in-memory store |
| `rabbitmq` | RabbitMQ message broker |
| `kafka` | Apache Kafka |
| `elasticsearch` | Elasticsearch search and analytics |
| `prometheus` | Prometheus monitoring |
| `grafana` | Grafana visualization |
| `s3` | Local S3-compatible storage (Silo) |
| `ec2` | Local AWS emulation (LocalStack-based recipe) |

All built-in service recipes publish host ports
on `127.0.0.1` by default.

Users may explicitly override port bindings in
`compile.yaml` when external network access is required.

Available versions depend on the bundled registry. For example, PostgreSQL 16 is currently the default while `version: "17"` is also supported.

```bash
devinit list
devinit add redis
devinit add postgresql --version 17
```

`add` writes recipe data to a local DevInit cache. It does **not** automatically insert a service into `compile.yaml` or start a container. Use `devinit add --help` for current options.

## Verified downloads

```bash
devinit download redis
devinit download kubectl
devinit download helm
```

Approved Docker image download names are `redis`, `postgresql`, `kafka`, `prometheus`, and `grafana`. Docker image downloads require a working Docker Engine and use approved repositories. The CLI rejects arbitrary image references or unapproved download names.

`kubectl` and Helm downloads are supported on **Linux x86-64 and ARM64**, not through the Windows binary. DevInit resolves a supported release, verifies SHA-256, and saves the tool to `~/.local/share/devinit/tools/`. It does not automatically add downloaded tools to `PATH`. Binary downloads require network access; Linux supports resumable transfers.

## Commands

| Command | Purpose |
| --- | --- |
| `devinit check` | Validate configuration without writing files. |
| `devinit compile` | Generate declared infrastructure files. |
| `devinit compile --dry-run` | Preview planned file operations. |
| `devinit compile --force` | Explicitly allow overwriting output files. |
| `devinit list` | List built-in service recipes. |
| `devinit add <service>` | Cache a service recipe locally. |
| `devinit get <config>` | Retrieve and cache shared configurations (experimental). |
| `devinit download <name>` | Download an approved Docker image or supported CLI tool. |

### Custom configuration files

DevInit uses `compile.yaml` by default. To select another
configuration file, use `-f` or `--file`:

```bash
devinit check -f configs/staging.yaml
devinit compile -f configs/staging.yaml --dry-run
devinit compile --file configs/production.yaml
```

Relative paths are resolved from the working directory.
Paths to configuration files may contain spaces.

### Structured JSON output

Machine-readable JSON output is available for supported
validation, preview, listing, and generation operations:

```bash
devinit list --json
devinit check --json
devinit check -f configs/staging.yaml --json
devinit compile --dry-run --json
devinit compile --json
```


`devinit compile --json` generates files and returns a structured
JSON report containing created and overwritten files.

JSON output is intended for CI pipelines, scripts, editors,
and external automation tools.

Validation and compilation failures return a non-zero exit status.
For supported JSON command failures, structured error information
is written to stdout; diagnostic messages may also appear on stderr.

Regular `compile` continues to use human-readable output.
Use `devinit <command> --help` to inspect supported options.


Use `--force` to explicitly allow overwriting existing output files.

`devinit compile --dry-run --json` previews planned actions
without writing files.

`devinit list --json` includes the `versions` array for each
packaged service, alongside its default version.

JSON compilation results describe successful writes. Generation
of multiple files is not transactional, and a failed compilation
may leave previously written files on disk.


## Configuration, presets, and output files

Project configuration is `compile.yaml`. Supported top-level keys are `services`, `kubernetes`, `k8s`, and `cicd`. The `kubernetes` field is supported for compatibility; `k8s` is recommended for new projects. Unknown top-level fields are rejected. Presets are optional and stored separately in a global `devinit.yaml`:

- Linux: `~/.config/devinit/devinit.yaml` or `$XDG_CONFIG_HOME/devinit/devinit.yaml`.
- Windows: `%APPDATA%\DevInit\devinit.yaml`.

Preset definitions can include `docker_compose`, `k8s`, `cicd`, and `default_url`; project declarations may select known presets using `use` with supported `overrides`.

The default backend URL is resolved in this order: `DEVINIT_API_URL`, global `default_url`, then `http://localhost:5167`. The local built-in registry and configuration generators do not require a running DevInit backend.

| Input | Typical output |
| --- | --- |
| `services` / Dockerfile discovery | `docker-compose.yaml` |
| `k8s` manifests and templates | `k8s/<name>.yaml` |
| GitHub CI/CD | `.github/workflows/devinit.yml` |
| GitLab CI/CD | `.gitlab-ci.yml` |
| Service recipe `files` | Additional declared paths |
| Service environment metadata | `.env.devinit` (when required) |

## Safety and limitations

- No automatic overwrite without `--force`; `--dry-run` writes no generated files, including with `--force`.
- Validates dependencies, supported port rules, CI job graphs, selected Kubernetes structures, and generated file paths.
- Raw Kubernetes documents and CI pipelines must still be validated against their target environments.
- DevInit stages planned output files before installing
them and attempts to restore the original filesystem
state if a recoverable write operation fails.
This mechanism does not guarantee recovery after
unexpected process termination, power loss, or
concurrent filesystem modifications.
- Local cache, packaged recipe versions, remote integration, and supported platforms have defined limits.
- DevInit does not generate application code or automatically perform deployments.

## Documentation

- [User Guide](docs/USER_GUIDE.md) — workflows, installation, examples, and troubleshooting.
- [Configuration Reference](docs/CONFIG_REFERENCE.md) — input fields, templates, and output paths.
- [AI Instructions](docs/AI_INSTRUCTIONS.md) — conservative rules for generating `compile.yaml` with an AI assistant.
- [AI Configuration Specification](docs/DEVINIT_AI_CONFIGURATION_SPEC.md) and [Project Documentation](docs/PROJECT_DOCUMENTATION.md) — additional project materials; verify their version-specific claims against current code.
- [JSON Schema](schemas/compile.schema.json) —
  Draft 2020-12 schema for compile configuration.
  It supports editor completion and structural validation.
  DevInit's own validator remains authoritative for
  registry-dependent and semantic checks.


## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-targets --all-features --locked
cargo build --release --locked
python tests/schema_validation.py
```

The v1.0.0 development build passed 266 Rust tests
and 15 Python JSON Schema contract tests on Linux
(281 automated tests in total).

Formatting, Clippy, dependency security audit,
release compilation, and Linux portable package
verification completed successfully.

For bugs and proposals, see [GitHub Issues](https://github.com/GorkiyChocolate/DevInit-CLI/issues). The DevInit CLI is part of an Astana IT University diploma project focused on declarative infrastructure configuration management, versioning, distribution, and CLI-oriented workflows.

## License

DevInit is licensed under the Apache License, Version 2.0.

See [LICENSE](LICENSE) for the full license text.
