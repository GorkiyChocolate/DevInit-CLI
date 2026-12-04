use crate::file_config::file_validator::ensure_name_is_new;
use crate::models::docker_compose_struct::RecipeCompose;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

/// Appends a recipe's environment values to an environment file.
pub fn env_file_config(recipe: &RecipeCompose, path: &Path) -> std::io::Result<()> {
    // Skip recipes without environment values.
    let Some(env_values) = recipe.env.as_ref() else {
        return Ok(());
    };

    // Avoid creating empty configuration sections.
    if env_values.is_empty() {
        return Ok(());
    }

    ensure_name_is_new(path, &recipe.name)?;

    let mut file = OpenOptions::new().create(true).append(true).open(path)?;

    // Separate this section from existing environment entries.
    if path.metadata()?.len() > 0 {
        file.write_all(b"\n")?;
    }

    writeln!(file, "# devinit config: {}", recipe.name)?;
    // Write each environment entry under the recipe marker.
    for value in env_values {
        writeln!(file, "{}", value)?;
    }

    Ok(())
}

use crate::errors::GenerationError;
use crate::generation_plan::GeneratedFile;
use crate::models::compile_struct::CompileSpec;
use std::collections::BTreeMap;
use std::fs;
use std::io;

pub const DEVINIT_ENV_FILE: &str = ".env.devinit";

/// Validates an environment variable name.
fn valid_env_key(key: &str) -> bool {
    let mut bytes = key.bytes();

    bytes
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == b'_')
        && bytes.all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
}

/// Generates a cryptographically secure 256-bit secret.
fn generate_secret() -> io::Result<String> {
    let mut bytes = [0u8; 32];

    getrandom::fill(&mut bytes)
        .map_err(|_| io::Error::other("Failed to generate secure secret"))?;

    const HEX: &[u8] = b"0123456789abcdef";

    let mut secret = String::with_capacity(64);

    for byte in bytes {
        secret.push(HEX[(byte >> 4) as usize] as char);
        secret.push(HEX[(byte & 0x0f) as usize] as char);
    }

    Ok(secret)
}

/// Generates a Kafka-compatible URL-safe UUID.
fn generate_kafka_uuid() -> io::Result<String> {
    loop {
        let mut bytes = [0u8; 16];

        getrandom::fill(&mut bytes)
            .map_err(|_| io::Error::other("Failed to generate Kafka cluster ID"))?;

        // Set UUID version 4.
        bytes[6] = (bytes[6] & 0x0f) | 0x40;

        // Set RFC UUID variant.
        bytes[8] = (bytes[8] & 0x3f) | 0x80;

        let id = URL_SAFE_NO_PAD.encode(bytes);

        // Avoid ambiguity when passed to Kafka CLI tools.
        if !id.starts_with('-') {
            return Ok(id);
        }
    }
}

/// Resolves an environment metadata default.
fn resolve_env_default(default: &str) -> io::Result<String> {
    match default {
        "" => generate_secret(),
        "@kafka_uuid" => generate_kafka_uuid(),
        "@external" => Ok(String::new()),
        value => Ok(value.to_string()),
    }
}

/// Collects environment metadata from resolved service recipes.
fn collect_env(spec: &CompileSpec) -> io::Result<BTreeMap<String, String>> {
    let mut variables = BTreeMap::new();

    for service in &spec.services {
        let recipe = service.to_recipe();

        let Some(entries) = &recipe.env else {
            continue;
        };

        for entry in entries {
            let (key, value) = entry.split_once('=').ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid environment metadata: expected KEY=VALUE",
                )
            })?;

            if !valid_env_key(key) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid environment variable name",
                ));
            }

            // Metadata defaults must be simple literal values.
            // Empty defaults request secure secret generation.
            if !value
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"_.-:/@+".contains(&ch))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("Unsupported ENV default for {key}"),
                ));
            }

            if let Some(previous) = variables.get(key) {
                if previous != value {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("Conflicting ENV defaults for {key}"),
                    ));
                }
            } else {
                variables.insert(key.to_string(), value.to_string());
            }
        }
    }

    Ok(variables)
}

/// Reads an existing DevInit environment file safely.
fn read_existing_env(output_dir: &Path) -> io::Result<Option<String>> {
    let path = output_dir.join(DEVINIT_ENV_FILE);

    match fs::symlink_metadata(&path) {
        Ok(metadata) => {
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    ".env.devinit must be a regular file",
                ));
            }

            fs::read_to_string(path).map(Some)
        }

        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),

        Err(error) => Err(error),
    }
}

/// Parses existing values without modifying process environment.
fn parse_existing_env(contents: &str) -> io::Result<BTreeMap<String, String>> {
    let mut variables = BTreeMap::new();

    for entry in dotenvy::from_read_iter(contents.as_bytes()) {
        let (key, value) = entry.map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "Invalid syntax in .env.devinit")
        })?;

        if !valid_env_key(&key) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid variable name in .env.devinit",
            ));
        }

        if variables.contains_key(&key) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Duplicate ENV variable: {key}"),
            ));
        }

        variables.insert(key, value);
    }

    Ok(variables)
}

/// Plans .env.devinit generation without writing to disk.
pub fn plan_devinit_env(
    spec: &CompileSpec,
    output_dir: Option<&Path>,
) -> Result<Option<GeneratedFile>, GenerationError> {
    let required = collect_env(spec)?;

    if required.is_empty() {
        return Ok(None);
    }

    let existing = match output_dir {
        Some(directory) => read_existing_env(directory)?,
        None => None,
    };

    let mut contents = existing.clone().unwrap_or_else(|| {
        String::from(
            "# Generated by DevInit\n\
             # Contains sensitive values. Do not commit.\n",
        )
    });

    let existing_variables = parse_existing_env(&contents)?;

    let mut additions = Vec::new();

    for (key, default) in required {
        if let Some(current) = existing_variables.get(&key) {
            if (default.is_empty() || default == "@kafka_uuid") && current.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("Required secret {key} is empty in .env.devinit"),
                )
                .into());
            }

            continue;
        }

        if default == "@external" {
            additions.push(format!("# Required: provide {key} from your account.\n"));
        }

        let value = resolve_env_default(&default)?;

        additions.push(format!("{key}={value}\n"));
    }

    // Preserve an existing environment file if nothing changed.
    if additions.is_empty() {
        return Ok(None);
    }

    if !contents.ends_with('\n') {
        contents.push('\n');
    }

    for entry in additions {
        contents.push_str(&entry);
    }

    Ok(Some(GeneratedFile::new(DEVINIT_ENV_FILE, contents)?))
}

/// Checks whether the generated environment file is ignored by Git.
///
/// Returns false when Git is unavailable, the output directory
/// is outside a repository, or the file is already tracked.
pub fn is_devinit_env_ignored(output_dir: &Path) -> bool {
    std::process::Command::new("git")
        .args(["check-ignore", "--quiet", "--", DEVINIT_ENV_FILE])
        .current_dir(output_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
