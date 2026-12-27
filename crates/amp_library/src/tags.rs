//! Reading and writing the tags of music files.
//!
//! A file is never changed in place: the tags are written to a copy, the copy is checked, and only
//! then it replaces the original.

use std::{
    fs::{self, File, FileTimes},
    io::Read,
    panic::{catch_unwind, AssertUnwindSafe},
    path::Path,
};

use lofty::{
    config::{ParseOptions, ParsingMode, WriteOptions},
    file::{AudioFile, FileType, TaggedFile, TaggedFileExt},
    picture::PictureType,
    probe::Probe,
    tag::{ItemKey, ItemValue, Tag, TagItem, TagType},
};
use serde::{Deserialize, Serialize};

use crate::{blocking, file_error, Error, Result};

/// The tags the user can change. A missing tag is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileTags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub original_artist: String,
    pub conductor: String,
    pub genre: String,
    pub year: String,
    pub track_number: String,
    pub track_total: String,
    pub comment: String,
    pub copyright: String,
    pub lyrics: String,
}

impl FileTags {
    /// Each tag with the keys it can have in the files. The first one is used for new tags.
    fn fields(&mut self) -> [(&mut String, &'static [ItemKey]); 13] {
        [
            (&mut self.title, &[ItemKey::TrackTitle]),
            (&mut self.artist, &[ItemKey::TrackArtist]),
            (&mut self.album, &[ItemKey::AlbumTitle]),
            (&mut self.album_artist, &[ItemKey::AlbumArtist]),
            (&mut self.original_artist, &[ItemKey::OriginalArtist]),
            (&mut self.conductor, &[ItemKey::Conductor]),
            (&mut self.genre, &[ItemKey::Genre]),
            (&mut self.year, &[ItemKey::RecordingDate, ItemKey::Year]),
            (&mut self.track_number, &[ItemKey::TrackNumber]),
            (&mut self.track_total, &[ItemKey::TrackTotal]),
            (&mut self.comment, &[ItemKey::Comment]),
            (&mut self.copyright, &[ItemKey::CopyrightMessage]),
            (&mut self.lyrics, &[ItemKey::UnsyncLyrics, ItemKey::Lyrics]),
        ]
    }
}

/// The technical information of a file.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AudioInfo {
    /// For example `MP3`.
    pub format: String,
    /// In seconds.
    pub duration: f64,
    /// In kilobits per second.
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
}

/// What is saved to the library from the tags of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LibraryTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track_number: Option<String>,
    pub year: Option<String>,
    pub lyrics: Option<String>,
    /// The other tags for searching, a `name: value` pair on each line.
    pub others: Option<String>,
}

impl LibraryTags {
    pub fn new(tags: &FileTags, others: String) -> Self {
        let text = |value: &str| Some(value.trim().to_string()).filter(|v| !v.is_empty());
        Self {
            title: text(&tags.title),
            artist: text(&tags.artist),
            album: text(&tags.album),
            track_number: text(&tags.track_number),
            // The file can have the whole date.
            year: text(&tags.year.chars().take(4).collect::<String>()),
            lyrics: text(&tags.lyrics),
            others: text(&others),
        }
    }
}

/// Reads the tags and the technical information of a file.
pub async fn read_tags(path: &Path) -> Result<(FileTags, AudioInfo)> {
    let path = path.to_path_buf();
    blocking(move || {
        let file = open_relaxed(&path, false)?;
        Ok((get_tags(&file), get_info(&file)))
    })
    .await
}

pub(crate) fn read_file_tags(path: &Path) -> Result<FileTags> {
    Ok(get_tags(&open_relaxed(path, false)?))
}

/// The cover image in the file.
pub async fn read_picture(path: &Path) -> Result<Option<Vec<u8>>> {
    let path = path.to_path_buf();
    blocking(move || {
        let file = open_relaxed(&path, true)?;
        let pictures = || file.tags().iter().flat_map(Tag::pictures);
        let front = pictures().find(|picture| picture.pic_type() == PictureType::CoverFront);
        let picture = front.or_else(|| pictures().next());
        Ok(picture.map(|picture| picture.data().to_vec()))
    })
    .await
}

pub(crate) fn read_for_library(path: &Path) -> Result<LibraryTags> {
    let file = open_relaxed(path, false)?;
    let mut lines = Vec::new();
    for item in file.tags().iter().flat_map(Tag::items) {
        // These have their own columns.
        let own = [
            ItemKey::TrackTitle,
            ItemKey::TrackArtist,
            ItemKey::AlbumTitle,
            ItemKey::TrackNumber,
            ItemKey::UnsyncLyrics,
            ItemKey::Lyrics,
        ];
        if own.contains(&item.key()) {
            continue;
        }
        if let ItemValue::Text(text) | ItemValue::Locator(text) = item.value() {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let line = format!("{:?}: {text}", item.key());
            if !text.is_empty() && !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    Ok(LibraryTags::new(&get_tags(&file), lines.join("\n")))
}

/// Changes the tags that differ from those in the file. The other tags and the pictures stay.
pub async fn write_tags(path: &Path, tags: &FileTags) -> Result<()> {
    let (path, tags) = (path.to_path_buf(), tags.clone());
    blocking(move || write(&path, tags)).await
}

fn write(path: &Path, mut new: FileTags) -> Result<()> {
    // Replacing a link would leave the real file unchanged.
    let path = &fs::canonicalize(path).map_err(file_error(path))?;
    let problem = |error: String| Error::Tags(path.to_path_buf(), error);
    let metadata = path.metadata().map_err(file_error(path))?;
    if metadata.permissions().readonly() {
        return Err(Error::ReadOnly(path.to_path_buf()));
    }
    let mut file = open(path, true)?;
    repair_languages(&mut file);
    let info = get_info(&file);
    let mut old = get_tags(&file);
    let before = other_items(&file);

    let primary = file.primary_tag_type();
    if file.tag(primary).is_none() {
        // The tags of another type, such as ID3v1, are kept too.
        file.insert_tag(Tag::new(primary));
    }
    let types: Vec<TagType> = file.tags().iter().map(Tag::tag_type).collect();
    for ((new, keys), (old, _)) in new.fields().into_iter().zip(old.fields()) {
        *new = new.trim().to_string();
        if new == old {
            continue;
        }
        for tag_type in &types {
            if let Some(tag) = file.tag_mut(*tag_type) {
                set_text(tag, keys, new);
            }
        }
    }

    let folder = path.parent().unwrap_or(Path::new("."));
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    let copy = tempfile::Builder::new()
        .prefix(".amp-")
        .suffix(&format!(".{extension}"))
        .tempfile_in(folder)
        .map_err(file_error(folder))?
        .into_temp_path();
    fs::copy(path, &copy).map_err(file_error(path))?;
    // Some programs can't read the newer version, so it isn't changed.
    let mut options = WriteOptions::default();
    let options = options.use_id3v23(has_id3v23(path));
    let saved = catch_unwind(AssertUnwindSafe(|| file.save_to_path(&copy, options)));
    saved
        .map_err(|_| problem("the tags can't be written".into()))?
        .map_err(|error| problem(reason(&error)))?;

    let written = open(&copy, true)?;
    let after = get_info(&written);
    let same_audio = info.format == after.format
        && info.sample_rate == after.sample_rate
        && info.channels == after.channels
        && (info.duration - after.duration).abs() < 0.1;
    if !same_audio || before != other_items(&written) {
        return Err(problem("the changed copy has errors".into()));
    }
    let mut result = get_tags(&written);
    let expected = new.fields().into_iter().zip(old.fields());
    for (((expected, keys), (old, _)), (actual, _)) in expected.zip(result.fields()) {
        // The file may have had text in place of a number. It can't be written.
        let invalid = expected == old && keys[0].is_numeric() && expected.parse::<u64>().is_err();
        if !invalid && !same_text(expected, actual) {
            return Err(problem(format!("the file can't have the tag “{expected}”")));
        }
    }

    // The search uses the time when the file was created, so it must stay.
    let target = File::options()
        .write(true)
        .open(&copy)
        .map_err(file_error(path))?;
    if let Some(times) = creation_time(&metadata) {
        target.set_times(times).map_err(file_error(path))?;
    }
    target.sync_all().map_err(file_error(path))?;
    drop(target);
    // This removes the mark of a temporary file on Windows.
    let copy = copy
        .keep()
        .map_err(|error| Error::File(path.to_path_buf(), error.error))?;
    // Unlike `persist`, this can replace a file that is playing on Windows.
    fs::rename(&copy, path).map_err(|error| {
        let _ = fs::remove_file(&copy);
        Error::File(path.to_path_buf(), error)
    })
}

#[cfg(windows)]
fn creation_time(metadata: &fs::Metadata) -> Option<FileTimes> {
    use std::os::windows::fs::FileTimesExt;
    let created = metadata.created().ok()?;
    Some(FileTimes::new().set_created(created))
}

#[cfg(target_os = "macos")]
fn creation_time(metadata: &fs::Metadata) -> Option<FileTimes> {
    use std::os::macos::fs::FileTimesExt;
    let created = metadata.created().ok()?;
    Some(FileTimes::new().set_created(created))
}

/// It can't be set on Linux.
#[cfg(not(any(windows, target_os = "macos")))]
fn creation_time(_: &fs::Metadata) -> Option<FileTimes> {
    None
}

/// The error with everything that caused it.
fn reason(error: &dyn std::error::Error) -> String {
    let causes = std::iter::successors(Some(error), |error| error.source());
    let causes: Vec<_> = causes.map(ToString::to_string).collect();
    causes.join(": ")
}

/// Comments with a wrong language code can be read but not written.
fn repair_languages(file: &mut TaggedFile) {
    let types: Vec<TagType> = file.tags().iter().map(Tag::tag_type).collect();
    for tag in types {
        let Some(tag) = file.tag_mut(tag) else {
            continue;
        };
        for key in [ItemKey::Comment, ItemKey::UnsyncLyrics] {
            let wrong = |item: &TagItem| !item.lang().iter().all(u8::is_ascii_alphabetic);
            let items: Vec<_> = tag.take_filter(key, wrong).collect();
            for mut item in items {
                item.set_lang(UNKNOWN_LANGUAGE);
                tag.push(item);
            }
        }
    }
}

/// Reads as much as possible from a file with errors in its tags.
fn open_relaxed(path: &Path, pictures: bool) -> Result<TaggedFile> {
    open(path, pictures)
        .or_else(|error| open_with(path, pictures, ParsingMode::Relaxed).map_err(|_| error))
}

fn open(path: &Path, pictures: bool) -> Result<TaggedFile> {
    open_with(path, pictures, ParsingMode::BestAttempt)
}

/// Opens the file by its content, because the extension can be wrong.
fn open_with(path: &Path, pictures: bool, mode: ParsingMode) -> Result<TaggedFile> {
    let problem = |error: String| Error::Tags(path.to_path_buf(), error);
    let read = || -> Result<TaggedFile> {
        let mut options = ParseOptions::new();
        let options = options.read_cover_art(pictures).parsing_mode(mode);
        let probe = Probe::open(path).map_err(|error| problem(reason(&error)))?;
        let probe = probe.options(options);
        let probe = probe.guess_file_type().map_err(file_error(path))?;
        probe.read().map_err(|error| problem(reason(&error)))
    };
    // A damaged file must not stop reading the others.
    catch_unwind(AssertUnwindSafe(read)).unwrap_or_else(|_| Err(problem("damaged file".into())))
}

fn has_id3v23(path: &Path) -> bool {
    let mut header = [0; 4];
    let read = File::open(path).and_then(|mut file| file.read_exact(&mut header));
    read.is_ok() && &header == b"ID3\x03"
}

fn get_tags(file: &TaggedFile) -> FileTags {
    let mut result = FileTags::default();
    for (field, keys) in result.fields() {
        // The main tags first, because for example ID3v1 has only 30 characters.
        let main = file.primary_tag().into_iter();
        let mut tags = main.chain(file.tags());
        *field = tags.find_map(|tag| get_text(tag, keys)).unwrap_or_default();
    }
    result
}

fn get_text(tag: &Tag, keys: &[ItemKey]) -> Option<String> {
    keys.iter().find_map(|key| {
        let values: Vec<_> = tag
            .get_strings(*key)
            .map(|value| value.trim_matches(['\0', ' ', '\r', '\n', '\t']))
            .filter(|value| !value.is_empty())
            .collect();
        (!values.is_empty()).then(|| values.join(SEPARATOR))
    })
}

const UNKNOWN_LANGUAGE: [u8; 3] = *b"XXX";

/// Shown between the values of a tag that has many, such as several artists.
const SEPARATOR: &str = "; ";

fn set_text(tag: &mut Tag, keys: &[ItemKey], text: &str) {
    let used = keys.iter().filter(|key| tag.get(**key).is_some());
    let mut used: Vec<ItemKey> = used.copied().collect();
    if used.is_empty() {
        used.extend(keys.first());
    }
    for key in used {
        let many = tag.get_strings(key).count() > 1;
        tag.remove_key(key);
        if text.is_empty() {
            continue;
        }
        if many {
            for value in text.split(SEPARATOR) {
                tag.push(TagItem::new(key, ItemValue::Text(value.to_string())));
            }
        } else {
            tag.insert_text(key, text.to_string());
        }
    }
}

/// `01` and `1` are the same track number, and the line ends can change.
fn same_text(a: &str, b: &str) -> bool {
    match (a.parse::<u32>(), b.parse::<u32>()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.split_whitespace().eq(b.split_whitespace()),
    }
}

/// Everything that writing must not change: the other tags and the pictures.
fn other_items(file: &TaggedFile) -> Vec<String> {
    let mut fields = FileTags::default();
    let own: Vec<ItemKey> = fields
        .fields()
        .iter()
        .flat_map(|(_, keys)| *keys)
        .copied()
        .collect();
    let mut result = Vec::new();
    for tag in file.tags() {
        // Numbers that aren't numbers can't be written, and nothing is lost with them.
        let valid = |item: &&TagItem| {
            let text = item.value().text().unwrap_or("0");
            !item.key().is_numeric() || text.trim().parse::<u64>().is_ok()
        };
        let items = tag.items().filter(|item| !own.contains(&item.key()));
        let items = items.filter(valid);
        result.extend(items.map(|item| format!("{:?} {item:?}", tag.tag_type())));
        result.extend(tag.pictures().iter().map(|picture| {
            format!(
                "{:?} {:?} {}",
                tag.tag_type(),
                picture.pic_type(),
                picture.data().len()
            )
        }));
    }
    result.sort();
    result
}

fn get_info(file: &TaggedFile) -> AudioInfo {
    let properties = file.properties();
    let format = match file.file_type() {
        FileType::Mpeg => "MP3".to_string(),
        FileType::Mp4 => "M4A".to_string(),
        FileType::Vorbis => "Ogg Vorbis".to_string(),
        other => format!("{other:?}").to_uppercase(),
    };
    AudioInfo {
        format,
        duration: properties.duration().as_secs_f64(),
        bitrate: properties.audio_bitrate().filter(|value| *value > 0),
        sample_rate: properties.sample_rate().filter(|value| *value > 0),
        channels: properties.channels().filter(|value| *value > 0),
    }
}
