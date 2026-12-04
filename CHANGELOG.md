# Changelog

All notable changes to DevInit CLI are documented here.

This project follows [Semantic Versioning](https://semver.org/) for published releases.


## [Unreleased]

##[1.0.0]
### Added
- Automatic `.env.devinit` generation for service recipes requiring environment variables.
- Cryptographically secure 256-bit password generation.
- Kafka-compatible cluster ID generation.
- External credential placeholders for services requiring user-provided tokens.
- Transactional file generation with staging, backups, and rollback on recoverable write failures.
- Git ignore checks for generated environment files.
- Unix file permission warnings for existing environment files.

### Changed
- All 12 built-in service recipes now publish host ports on `127.0.0.1` by default.
- Replaced the unavailable MinIO container image with Silo for S3-compatible local object storage.
- Existing environment values are preserved during repeated compilation, including compilation with `--force`.
- Generated environment files use private permissions on Unix systems.
- Improved CLI command descriptions and help output.
- Marked remote configuration retrieval through `get` as experimental.

### Security
- Prevented generated file contents from appearing in Debug output.
- Reserved `.env.devinit` exclusively for environment generation.
- Added rollback coverage for failed multi-file generation.
- Updated vulnerable Rust dependencies, including rustls, rustls-webpki, and url.
- Updated rustix, tokio, and pin-project-lite to resolve dependency audit warnings.

### Removed
- Unimplemented `login`, `license`, and `test` commands.
- Unused `--port` option from the `add` command.
- Unavailable legacy MinIO recipe version.

### Testing
- 209 Rust unit tests.
- 29 CLI integration tests.
- 28 project integration tests.
- 15 Python JSON Schema contract tests.
- 281 automated tests passing in total on Linux.
- Default Docker image availability verified for all 12 service recipes.
- Runtime smoke tests completed for 11 service recipes.
- Linux portable package, SHA-256 verification, environment generation, and secret preservation verified.
- Cargo Audit completed without reported vulnerabilities or warnings.

### Known limitations
- LocalStack requires a valid external authentication token. Authenticated runtime operation has not been verified.
- Remote configuration retrieval remains experimental.
- File rollback is not crash-safe and does not guarantee recovery after process termination or power loss.
- Concurrent modifications of generated output files are not supported.
- Generated infrastructure is intended primarily for local development and requires platform-specific validation before production use.
- Windows file access permissions depend on the operating system and inherited filesystem ACLs.
- CLI tool downloads remain Linux-only.

## [1.0.0-rc.3] - 2026-11-08

### Added
- GitHub Actions CI for pushes to `development` and pull requests targeting `development` or `master`.
- JSON output for actual file generation using `devinit compile --json`.
- Supported version lists for all packaged services in `devinit list --json`.

### Improved
- Structured reporting of created and overwritten files after successful compilation.
- Preservation of existing `compile --dry-run --json` behavior.
- Automated Rust formatting, Clippy, unit, integration, and Python schema contract checks.

### Testing
- 244 Rust tests and 15 Python schema contract tests passing locally.

### Known limitations
- The successful-write JSON report does not provide a complete list of partially written files when compilation fails.
- Multi-file generation is not transactional. A failed write may leave previously generated files on disk.
- Kubernetes validation covers supported structures, not the complete Kubernetes API specification.

## [1.0.0-rc.2] - 2026-11-08

### Added
- Linux and Windows release-candidate packaging and installation verification.

### Improved
- Release distribution and installation documentation.

## [1.0.0-rc.1] - 2026-11-08

### Added
- Declarative `compile.yaml` workflows for Docker Compose, Kubernetes manifests, GitHub Actions, and GitLab CI/CD.
- Dockerfile discovery enabled by `services: - docker: true`, with generated Compose build contexts.
- Offline built-in registry with 12 service definitions: PostgreSQL, MySQL, MariaDB, MongoDB, Redis, RabbitMQ, Kafka, Elasticsearch, Prometheus, Grafana, S3-compatible MinIO, and LocalStack (EC2 development emulation).
- Global reusable presets and project-level overrides for Compose, Kubernetes, and CI/CD.
- `devinit check`, `devinit compile --dry-run`, and explicit `--force` overwrites.
- `devinit list`, `devinit add`, and supported cached/remote `devinit get` workflows.
- Approved-source downloads of supported Docker images and Linux CLI tools (`kubectl`, `helm`), including checksum verification for downloaded CLI binaries.
- Linux x64 portable package and Windows x64 portable/installer packaging workflows.

### Improved
- Validation of dependencies, host-port conflicts, Kubernetes structures, CI/CD job dependencies, and unsafe output paths.
- Protection of existing generated files by default.
- Explicit failures for unimplemented `test`, `license`, and `login` CLI commands.
- Rejection of unknown top-level `compile.yaml` fields.
- Documentation for installation, configuration, and AI-assisted YAML generation.

### Testing
- 201 unit tests and 28 integration tests passing in the local development branch.
- Portable Linux installation tested with bundled service definitions and a symlink entry point.

### Known limitations
- The CLI does not deploy infrastructure, start containers during compilation, or fully validate external platform schemas.
- Multi-file output generation is not transactional.
- Authentication and some remote configuration workflows are incomplete.
- CLI binary downloads are currently Linux-only; support varies by architecture.
- The successful-write JSON report does not provide a complete list of partially written files when compilation fails.