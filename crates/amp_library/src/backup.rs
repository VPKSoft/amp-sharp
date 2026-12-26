//! Backing up and restoring the library and the settings.
//!
//! A new library is prepared completely while the current one is still open, so a problem in it
//! changes nothing. Only [`Replacement::finish`] needs the current library to be closed.

use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};

use tempfile::TempDir;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use crate::{
    blocking, file_error,
    import::{import, ImportReport},
    old_settings::ImportedSettings,
    Error, Library, Result,
};

pub const DATABASE: &str = "library.sqlite";
pub const CONFIG: &str = "config.json";

/// The files of the application.
#[derive(Debug, Clone)]
pub struct Files {
    pub database: PathBuf,
    pub config: PathBuf,
}

/// Writes the library and the settings into a zip file. An existing file is replaced only after
/// the new one is complete.
pub async fn back_up(library: &Library, files: &Files, target: &Path) -> Result<()> {
    let folder = parent(target);
    let temporary = tempfile::tempdir_in(folder).map_err(file_error(folder))?;
    let database = temporary.path().join(DATABASE);
    library.copy_to(&database).await?;

    let (config, target) = (files.config.clone(), target.to_path_buf());
    blocking(move || {
        let archive = temporary.path().join("backup.zip");
        write_archive(&archive, &[(DATABASE, &database), (CONFIG, &config)])?;
        fs::rename(&archive, &target).map_err(file_error(&target))
    })
    .await
}

fn write_archive(path: &Path, files: &[(&str, &Path)]) -> Result<()> {
    let mut archive = ZipWriter::new(File::create(path).map_err(file_error(path))?);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(true);
    for (name, file) in files {
        // The settings file doesn't exist before the settings are saved for the first time.
        if !file.is_file() {
            continue;
        }
        let mut source = File::open(file).map_err(file_error(file))?;
        archive
            .start_file(*name, options)
            .map_err(io::Error::from)
            .and_then(|()| io::copy(&mut source, &mut archive))
            .map_err(file_error(path))?;
    }
    let mut file = archive
        .finish()
        .map_err(|e| Error::File(path.to_path_buf(), e.into()))?;
    file.flush()
        .and_then(|()| file.sync_all())
        .map_err(file_error(path))
}

/// A checked library that is ready to replace the current one.
pub struct Replacement {
    /// The new files are in this folder until they are moved into their places.
    temporary: TempDir,
    has_config: bool,
}

/// Reads and checks a backup.
pub async fn prepare_restore(backup: &Path, files: &Files) -> Result<Replacement> {
    let temporary = temporary_folder(files)?;
    let (source, target) = (backup.to_path_buf(), temporary.path().to_path_buf());
    blocking(move || {
        let backup = File::open(&source).map_err(file_error(&source))?;
        extract(backup, &[DATABASE, CONFIG], &target)
    })
    .await?;

    let database = temporary.path().join(DATABASE);
    if !database.is_file() {
        return Err(Error::InvalidBackup(format!(
            "it doesn't have the file {DATABASE}"
        )));
    }
    // This also updates backups of older versions, and refuses those of newer ones.
    let library = Library::open(&database).await?;
    let problem = library.find_problem().await;
    library.close().await;
    if let Some(problem) = problem? {
        return Err(Error::InvalidBackup(problem));
    }
    let config = temporary.path().join(CONFIG);
    let has_config = config.is_file();
    if has_config {
        let json = fs::read(&config).map_err(file_error(&config))?;
        serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&json)
            .map_err(|e| Error::InvalidBackup(format!("{CONFIG}: {e}")))?;
    }
    Ok(Replacement {
        temporary,
        has_config,
    })
}

/// Imports the data of the .NET version into a new library. The settings are `None` if there are
/// none or they can't be read.
pub async fn prepare_import(
    source: &Path,
    files: &Files,
) -> Result<(Replacement, ImportReport, Option<ImportedSettings>)> {
    let temporary = temporary_folder(files)?;
    let library = Library::open(&temporary.path().join(DATABASE)).await?;
    let imported = import(&library, source).await;
    library.close().await;
    let (report, settings) = imported?;
    let replacement = Replacement {
        temporary,
        has_config: false,
    };
    Ok((replacement, report, settings))
}

/// In the same folder as the library, so that the files can be moved into their places.
fn temporary_folder(files: &Files) -> Result<TempDir> {
    let folder = parent(&files.database);
    fs::create_dir_all(folder).map_err(file_error(folder))?;
    tempfile::tempdir_in(folder).map_err(file_error(folder))
}

impl Replacement {
    /// Moves the new files into their places. The current library must be closed. If this fails,
    /// the current files stay.
    ///
    /// The replaced files are kept next to the new ones with `before-restore` in their names.
    pub fn finish(self, files: &Files) -> Result<()> {
        // An unfinished transaction in the journal belongs to the old database only.
        let journal = with_suffix(&files.database, "-journal");
        let kept_journal = with_suffix(&kept_name(&files.database), "-journal");
        let mut replacements = vec![
            (
                files.database.clone(),
                kept_name(&files.database),
                Some(self.temporary.path().join(DATABASE)),
            ),
            (journal, kept_journal, None),
        ];
        if self.has_config {
            let folder = parent(&files.config);
            fs::create_dir_all(folder).map_err(file_error(folder))?;
            replacements.push((
                files.config.clone(),
                kept_name(&files.config),
                Some(self.temporary.path().join(CONFIG)),
            ));
        }
        replace(&replacements)
    }
}

/// Replaces the library and the settings with those in the backup. The library must be closed.
pub async fn restore(backup: &Path, files: &Files) -> Result<()> {
    prepare_restore(backup, files).await?.finish(files)
}

/// Moves the current files aside and the new ones into their places. If something fails, puts the
/// current files back.
fn replace(files: &[(PathBuf, PathBuf, Option<PathBuf>)]) -> Result<()> {
    let mut moved = Vec::new();
    let mut placed = Vec::new();
    let mut run = || {
        for (current, kept, _) in files {
            if kept.exists() {
                fs::remove_file(kept).map_err(file_error(kept))?;
            }
            if current.exists() {
                fs::rename(current, kept).map_err(file_error(current))?;
                moved.push((current, kept));
            }
        }
        for (current, _, new) in files {
            if let Some(new) = new {
                // The folders can be on different disks, so the file may have to be copied.
                fs::rename(new, current)
                    .or_else(|_| fs::copy(new, current).map(|_| ()))
                    .map_err(file_error(current))?;
                placed.push(current);
            }
        }
        Ok(())
    };
    let result = run();
    if result.is_err() {
        for current in placed {
            let _ = fs::remove_file(current);
        }
        for (current, kept) in moved {
            let _ = fs::rename(kept, current);
        }
    }
    result
}

/// Extracts only the files with the given names into the folder, if they are in the archive.
pub(crate) fn extract(archive: impl Read + Seek, names: &[&str], folder: &Path) -> Result<()> {
    let invalid = |error: zip::result::ZipError| Error::InvalidBackup(error.to_string());
    let mut archive = ZipArchive::new(archive).map_err(invalid)?;
    for name in names {
        let mut source = match archive.by_name(name) {
            Ok(file) => file,
            Err(zip::result::ZipError::FileNotFound) => continue,
            Err(error) => return Err(invalid(error)),
        };
        let path = folder.join(name);
        let mut target = File::create(&path).map_err(file_error(&path))?;
        // Reading also checks the checksum.
        io::copy(&mut source, &mut target)
            .map_err(|e| Error::InvalidBackup(format!("{name}: {e}")))?;
    }
    Ok(())
}

impl Library {
    /// Checks the database for damage.
    async fn find_problem(&self) -> Result<Option<String>> {
        let result: String = sqlx::query_scalar("PRAGMA integrity_check(1)")
            .fetch_one(self.pool())
            .await?;
        if result != "ok" {
            return Ok(Some(result));
        }
        let broken = sqlx::query("PRAGMA foreign_key_check")
            .fetch_optional(self.pool())
            .await?;
        Ok(broken.map(|_| "the database has references to missing rows".to_string()))
    }
}

/// `library.sqlite` -> `library.before-restore.sqlite`
fn kept_name(path: &Path) -> PathBuf {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    path.with_extension(format!("before-restore.{extension}"))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

fn parent(path: &Path) -> &Path {
    match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}
