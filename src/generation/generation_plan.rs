use crate::errors::GenerationError;

use std::collections::BTreeMap;
use std::fs;
use std::fs::OpenOptions;
use std::io;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_WRITE_ID: AtomicU64 = AtomicU64::new(0);

/// A file produced by an infrastructure generator.
///
/// The path is relative to the output directory.
/// No filesystem write occurs during construction.
#[derive(Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    pub relative_path: PathBuf,
    pub contents: String,
}

impl std::fmt::Debug for GeneratedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratedFile")
            .field("relative_path", &self.relative_path)
            .field("content_size", &self.contents.len())
            .field("contents", &"[REDACTED]")
            .finish()
    }
}

impl GeneratedFile {
    pub fn new(
        relative_path: impl Into<PathBuf>,
        contents: impl Into<String>,
    ) -> Result<Self, GenerationError> {
        let relative_path = relative_path.into();

        validate_relative_path(&relative_path)?;

        Ok(Self {
            relative_path,
            contents: contents.into(),
        })
    }
}

/// A file successfully written by the generation plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenFile {
    pub path: PathBuf,
    pub overwritten: bool,
}

/// A staged file participating in a generation transaction.
struct StagedFile {
    destination: PathBuf,
    temporary: PathBuf,
    backup: Option<PathBuf>,
    overwritten: bool,
    installed: bool,
}

/// A collection of generated files ready for preflight checks.
///
/// Files are stored in deterministic path order.
#[derive(Debug, Default)]
pub struct GenerationPlan {
    files: BTreeMap<PathBuf, GeneratedFile>,
}

impl GenerationPlan {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a file to the plan without touching the filesystem.
    ///
    /// Adding the same path twice is an error, even when the
    /// generated contents are identical.
    pub fn add(&mut self, file: GeneratedFile) -> Result<(), GenerationError> {
        let path = file.relative_path.clone();

        validate_relative_path(&path)?;

        if self.files.contains_key(&path) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("Duplicate generated output path: {}", path.display()),
            )
            .into());
        }

        self.files.insert(path, file);

        Ok(())
    }

    /// Returns generated files in deterministic path order.
    pub fn files(&self) -> impl Iterator<Item = &GeneratedFile> {
        self.files.values()
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Checks destination conflicts before writing.
    ///
    /// Existing files are rejected unless force=true.
    /// This method does not create or modify files.
    pub fn preflight(&self, output_dir: &Path, force: bool) -> Result<(), GenerationError> {
        for file in self.files.values() {
            for ancestor in file.relative_path.ancestors().skip(1) {
                if self.files.contains_key(ancestor) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!(
                            "Conflicting generated file and directory: {}",
                            ancestor.display()
                        ),
                    )
                    .into());
                }
            }

            validate_parent_directories(output_dir, &file.relative_path)?;

            let destination = output_dir.join(&file.relative_path);

            // Never silently overwrite directory entries.
            match fs::symlink_metadata(&destination) {
                Ok(metadata) => {
                    if metadata.is_dir() {
                        return Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            format!("Output path is a directory: {}", destination.display()),
                        )
                        .into());
                    }

                    if metadata.file_type().is_symlink() {
                        return Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            format!("Output path is a symbolic link: {}", destination.display()),
                        )
                        .into());
                    }

                    if !metadata.is_file() {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!(
                                "Output path is not a regular file: {}",
                                destination.display()
                            ),
                        )
                        .into());
                    }

                    if !force {
                        return Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            format!(
                                "Refusing to overwrite {} (use --force)",
                                destination.display()
                            ),
                        )
                        .into());
                    }
                }

                Err(error) if error.kind() == io::ErrorKind::NotFound => {}

                Err(error) => return Err(error.into()),
            }
        }

        Ok(())
    }

    /// Writes all planned files after global preflight.
    ///
    /// Files are written through temporary files.
    /// Existing destinations are protected unless force is enabled.
    ///
    /// Note: this is not a multi-file transaction.
    /// Writes all planned files and returns their paths.
    ///
    /// Preserves the existing public API.
    pub fn write(&self, output_dir: &Path, force: bool) -> Result<Vec<PathBuf>, GenerationError> {
        self.write_with_report(output_dir, force)
            .map(|files| files.into_iter().map(|file| file.path).collect())
    }

    /// Writes planned files and reports successful operations.
    ///
    /// Each destination is checked before writing.
    /// This is not a multi-file transaction.
    /// Writes all planned files with rollback on failure.
    pub fn write_with_report(
        &self,
        output_dir: &Path,
        force: bool,
    ) -> Result<Vec<WrittenFile>, GenerationError> {
        self.write_transaction(output_dir, force, |_| Ok(()))
    }

    /// Stages every file before committing filesystem changes.
    fn write_transaction(
        &self,
        output_dir: &Path,
        force: bool,
        mut before_install: impl FnMut(usize) -> io::Result<()>,
    ) -> Result<Vec<WrittenFile>, GenerationError> {
        self.preflight(output_dir, force)?;

        let mut staged = Vec::with_capacity(self.len());
        let mut created_directories = Vec::new();

        let result = (|| -> Result<(), GenerationError> {
            // Phase 1: prepare files and backups.
            for file in self.files.values() {
                let destination = output_dir.join(&file.relative_path);

                validate_parent_directories(output_dir, &file.relative_path)?;

                if let Some(parent) = destination.parent() {
                    ensure_directory(parent, &mut created_directories)?;
                }

                let overwritten = check_destination(&destination, force)?;

                let (temporary, mut handle) = create_staging_file(&destination)?;

                staged.push(StagedFile {
                    destination: destination.clone(),
                    temporary,
                    backup: None,
                    overwritten,
                    installed: false,
                });

                handle.write_all(file.contents.as_bytes())?;
                handle.sync_all()?;

                drop(handle);

                if overwritten {
                    let backup = create_backup(&destination)?;

                    staged.last_mut().unwrap().backup = Some(backup);
                }
            }

            // Phase 2: install all staged files.
            for (index, file) in staged.iter_mut().enumerate() {
                before_install(index)?;

                let relative_path = file
                    .destination
                    .strip_prefix(output_dir)
                    .map_err(|_| io::Error::other("Invalid staged destination"))?;

                validate_parent_directories(output_dir, relative_path)?;

                let exists = check_destination(&file.destination, force)?;

                if exists != file.overwritten {
                    return Err(io::Error::other(format!(
                        "Output changed during generation: {}",
                        file.destination.display()
                    ))
                    .into());
                }

                if file.overwritten {
                    fs::rename(&file.temporary, &file.destination)?;
                } else {
                    // Never replace a newly appeared destination.
                    fs::hard_link(&file.temporary, &file.destination)?;
                }

                file.installed = true;
            }

            Ok(())
        })();

        // Phase 3: rollback if any operation failed.
        if let Err(error) = result {
            let failures = rollback_transaction(&mut staged, &created_directories);

            if failures.is_empty() {
                return Err(error);
            }

            return Err(io::Error::other(format!(
                "{error}; rollback incomplete: {}",
                failures.join("; ")
            ))
            .into());
        }

        // Phase 4: remove temporary files and backups.
        let mut cleanup_failures = Vec::new();

        for file in &staged {
            remove_temporary(&file.temporary, &mut cleanup_failures);

            if let Some(backup) = &file.backup {
                remove_temporary(backup, &mut cleanup_failures);
            }
        }

        for failure in cleanup_failures {
            eprintln!(
                "Warning: generation completed, \
                but cleanup failed: {failure}"
            );
        }

        Ok(staged
            .into_iter()
            .map(|file| WrittenFile {
                path: file.destination,
                overwritten: file.overwritten,
            })
            .collect())
    }
}

/// Prevents absolute paths, parent traversal and empty paths.
///
/// This validates the lexical path only. Filesystem symlink
/// resolution is handled separately.
fn validate_relative_path(path: &Path) -> Result<(), GenerationError> {
    if path.as_os_str().is_empty() || path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Generated file path must be relative and non-empty",
        )
        .into());
    }

    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Invalid generated file path: {}", path.display()),
            )
            .into());
        }
    }

    Ok(())
}

/// Rejects symbolic links and non-directory entries in generated
/// output paths.
///
/// Only the path components below output_dir are checked.
fn validate_parent_directories(
    output_dir: &Path,
    relative_path: &Path,
) -> Result<(), GenerationError> {
    let mut current = output_dir.to_path_buf();

    let Some(parent) = relative_path.parent() else {
        return Ok(());
    };

    for component in parent.components() {
        current.push(component);

        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("Output parent is a symbolic link: {}", current.display()),
                    )
                    .into());
                }

                if !metadata.is_dir() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("Output parent is not a directory: {}", current.display()),
                    )
                    .into());
                }
            }

            Err(error) if error.kind() == io::ErrorKind::NotFound => {}

            Err(error) => return Err(error.into()),
        }
    }

    Ok(())
}

fn check_destination(destination: &Path, force: bool) -> Result<bool, GenerationError> {
    match fs::symlink_metadata(destination) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "Refusing to write through symbolic link: {}",
                        destination.display()
                    ),
                )
                .into());
            }

            if !metadata.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "Output destination is not a regular file: {}",
                        destination.display()
                    ),
                )
                .into());
            }

            if !force {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "Refusing to overwrite {} (use --force)",
                        destination.display()
                    ),
                )
                .into());
            }

            Ok(true)
        }

        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),

        Err(error) => Err(error.into()),
    }
}

/// Creates a unique temporary file next to its destination.
fn create_staging_file(destination: &Path) -> io::Result<(PathBuf, fs::File)> {
    loop {
        let candidate = transaction_path(destination, "tmp");

        let mut options = OpenOptions::new();

        options.write(true).create_new(true);

        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;

            if destination.file_name().and_then(|name| name.to_str()) == Some(".env.devinit") {
                options.mode(0o600);
            }
        }

        match options.open(&candidate) {
            Ok(file) => return Ok((candidate, file)),

            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                continue;
            }

            Err(error) => return Err(error),
        }
    }
}

/// Generates a unique transaction filename.
fn transaction_path(destination: &Path, extension: &str) -> PathBuf {
    let id = NEXT_WRITE_ID.fetch_add(1, Ordering::Relaxed);

    destination.with_file_name(format!(".devinit-{}-{id}.{extension}", std::process::id(),))
}

/// Preserves the original file until the transaction completes.
fn create_backup(destination: &Path) -> io::Result<PathBuf> {
    loop {
        let backup = transaction_path(destination, "bak");

        match fs::hard_link(destination, &backup) {
            Ok(()) => return Ok(backup),

            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                continue;
            }

            Err(error) => return Err(error),
        }
    }
}

/// Creates missing directories and records them for rollback.
fn ensure_directory(path: &Path, created: &mut Vec<PathBuf>) -> io::Result<()> {
    if path.as_os_str().is_empty() {
        return Ok(());
    }

    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("Invalid output directory: {}", path.display()),
                ));
            }

            return Ok(());
        }

        Err(error) if error.kind() == io::ErrorKind::NotFound => {}

        Err(error) => return Err(error),
    }

    if let Some(parent) = path.parent() {
        ensure_directory(parent, created)?;
    }

    fs::create_dir(path)?;

    created.push(path.to_path_buf());

    Ok(())
}

/// Removes a transaction artifact and records cleanup failures.
fn remove_temporary(path: &Path, failures: &mut Vec<String>) {
    match fs::remove_file(path) {
        Ok(()) => {}

        Err(error) if error.kind() == io::ErrorKind::NotFound => {}

        Err(error) => {
            failures.push(format!("Cannot remove {}: {error}", path.display()));
        }
    }
}

/// Restores overwritten files and removes newly installed files.
fn rollback_transaction(staged: &mut [StagedFile], created_directories: &[PathBuf]) -> Vec<String> {
    let mut failures = Vec::new();

    // Undo installation in reverse order.
    for file in staged.iter_mut().rev() {
        if !file.installed {
            continue;
        }

        if let Some(backup) = &file.backup {
            match fs::rename(backup, &file.destination) {
                Ok(()) => {
                    file.backup = None;
                    file.installed = false;
                }

                Err(error) => {
                    failures.push(format!(
                        "Cannot restore {}: {error}. \
                         Backup preserved at {}",
                        file.destination.display(),
                        backup.display()
                    ));
                }
            }
        } else {
            match fs::remove_file(&file.destination) {
                Ok(()) => {
                    file.installed = false;
                }

                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    file.installed = false;
                }

                Err(error) => {
                    failures.push(format!(
                        "Cannot remove generated file {}: \
                         {error}",
                        file.destination.display()
                    ));
                }
            }
        }
    }

    // Remove staging files and backups that are no longer needed.
    for file in staged.iter() {
        remove_temporary(&file.temporary, &mut failures);

        // Preserve the backup when restoration failed.
        if !file.installed
            && let Some(backup) = &file.backup
        {
            remove_temporary(backup, &mut failures);
        }
    }

    // Remove only directories created by this transaction.
    for directory in created_directories.iter().rev() {
        match fs::remove_dir(directory) {
            Ok(()) => {}

            Err(error) if error.kind() == io::ErrorKind::NotFound => {}

            Err(error) => {
                failures.push(format!(
                    "Cannot remove directory {}: {error}",
                    directory.display()
                ));
            }
        }
    }

    failures
}

#[cfg(test)]
#[path = "../tests/generation_plan_tests.rs"]
mod tests;
