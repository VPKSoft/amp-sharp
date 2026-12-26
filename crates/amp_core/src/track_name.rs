//! The names of the tracks in the track list, made from their tags with a template.
//!
//! The syntax is that of [Message Templates](https://messagetemplates.org): `{artist}` is replaced
//! with the artist, `{track:00}` is the track number with at least two digits, and `{{` and `}}`
//! are braces. Anything that isn't valid is shown as text. Alignment (`{artist,20}`) isn't
//! supported, because the names don't have a fixed width.
//!
//! What surrounds a missing value is left out with it, so the template needs no conditions.
//! `{artist} - {album} - ({track:00}) {title}` gives "Artist - Album - (03) Title", and without the
//! album and the track number "Artist - Title":
//!
//! - Brackets are left out if all values in them are missing.
//! - Only one of the separators around a missing value is kept.
//! - Text with letters or digits at the start and the end is always kept.

use std::path::Path;

pub const DEFAULT_TEMPLATE: &str = "{artist} - {album} - ({track:00}) {title}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    Artist,
    Album,
    Title,
    Track,
    Year,
    /// The file name without its extension.
    File,
    /// The name of the folder of the file.
    Folder,
}

impl Property {
    /// The names that can be used in a template. Upper and lower case are the same.
    pub const NAMES: [(&'static str, Self); 7] = [
        ("artist", Self::Artist),
        ("album", Self::Album),
        ("title", Self::Title),
        ("track", Self::Track),
        ("year", Self::Year),
        ("file", Self::File),
        ("folder", Self::Folder),
    ];

    fn find(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, p)| *p)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NameParts<'a> {
    pub artist: Option<&'a str>,
    pub album: Option<&'a str>,
    pub track_number: Option<&'a str>,
    pub title: Option<&'a str>,
    pub year: Option<&'a str>,
    /// The name given by the user. It is used instead of the template.
    pub custom_name: Option<&'a str>,
    /// The path of the file.
    pub path: &'a str,
}

impl NameParts<'_> {
    fn value(&self, property: Property) -> Option<String> {
        let path = Path::new(self.path);
        let value = match property {
            Property::Artist => self.artist?,
            Property::Album => self.album?,
            Property::Title => self.title?,
            Property::Track => self.track_number?,
            Property::Year => self.year?,
            Property::File => path.file_stem()?.to_str()?,
            Property::Folder => path.parent()?.file_name()?.to_str()?,
        };
        let value = value.trim();
        let value = match property {
            // "3/12" is the third of twelve tracks.
            Property::Track => value.split('/').next().unwrap_or_default().trim_end(),
            // Some files have the whole date.
            Property::Year => value.split('-').next().unwrap_or_default(),
            _ => value,
        };
        // Programs write 0 when they don't know the number.
        let unknown = matches!(property, Property::Track | Property::Year)
            && value.bytes().all(|b| b == b'0');
        (!value.is_empty() && !unknown).then(|| value.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Value {
        property: Property,
        /// Numbers get zeros in front to have at least this many digits.
        digits: usize,
    },
    /// Brackets with values in them.
    Brackets(char, Vec<Part>, char),
}

/// A template that has been read, so it is fast to use for a large number of tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    source: String,
    parts: Vec<Part>,
    unknown: Vec<String>,
}

impl Default for Template {
    fn default() -> Self {
        Self::parse(DEFAULT_TEMPLATE)
    }
}

impl Template {
    pub fn parse(template: &str) -> Self {
        let mut unknown = Vec::new();
        // The parts of the open brackets, the innermost last. The first one is the whole template.
        let mut open: Vec<(char, Vec<Part>)> = vec![(' ', Vec::new())];
        let mut rest = template;
        while let Some(c) = rest.chars().next() {
            if rest.starts_with("{{") || rest.starts_with("}}") {
                push_text(innermost(&mut open), &rest[..1]);
                rest = &rest[2..];
                continue;
            }
            if let Some((name, format, length)) = read_placeholder(rest) {
                if let Some(property) = Property::find(name) {
                    let digits = format.len();
                    innermost(&mut open).push(Part::Value { property, digits });
                } else {
                    unknown.push(name.to_string());
                    push_text(innermost(&mut open), &rest[..length]);
                }
                rest = &rest[length..];
                continue;
            }
            rest = &rest[c.len_utf8()..];
            if matches!(c, '(' | '[' | '<') {
                open.push((c, Vec::new()));
                continue;
            }
            let pair = match c {
                ')' => Some('('),
                ']' => Some('['),
                '>' => Some('<'),
                _ => None,
            };
            let closes = open.len() > 1 && open.last().map(|(bracket, _)| *bracket) == pair;
            match open.pop_if(|_| closes) {
                Some((bracket, inside)) if inside.iter().any(|p| !matches!(p, Part::Text(_))) => {
                    innermost(&mut open).push(Part::Brackets(bracket, inside, c));
                }
                Some((bracket, inside)) => {
                    push_as_text(innermost(&mut open), bracket, inside);
                    push_text(innermost(&mut open), &c.to_string());
                }
                None => push_text(innermost(&mut open), &c.to_string()),
            }
        }
        // Brackets that were never closed are only text.
        while let Some((bracket, inside)) = open.pop_if(|(bracket, _)| *bracket != ' ') {
            push_as_text(innermost(&mut open), bracket, inside);
        }
        let parts = std::mem::take(innermost(&mut open));
        Self {
            source: template.to_string(),
            parts,
            unknown,
        }
    }

    /// The template as the user wrote it.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The names in braces that aren't properties, to warn the user about writing errors.
    pub fn unknown_names(&self) -> &[String] {
        &self.unknown
    }

    /// Fills in the values, or returns `None` if all of them are missing.
    pub fn fill(&self, parts: &NameParts) -> Option<String> {
        fill(&self.parts, parts).map(|name| name.trim().to_string())
    }
}

fn innermost(open: &mut [(char, Vec<Part>)]) -> &mut Vec<Part> {
    &mut open
        .last_mut()
        .expect("the whole template is never closed")
        .1
}

/// Adds an opening bracket that is only text, and what was after it.
fn push_as_text(parts: &mut Vec<Part>, bracket: char, inside: Vec<Part>) {
    push_text(parts, &bracket.to_string());
    for part in inside {
        match part {
            Part::Text(text) => push_text(parts, &text),
            part => parts.push(part),
        }
    }
}

/// Adds text so that there never are two texts after each other.
fn push_text(parts: &mut Vec<Part>, text: &str) {
    match parts.last_mut() {
        Some(Part::Text(last)) => last.push_str(text),
        _ => parts.push(Part::Text(text.to_string())),
    }
}

/// Reads `{name}` or `{name:00}` from the start of the text. Returns the name, the format and the
/// length of all of it.
fn read_placeholder(text: &str) -> Option<(&str, &str, usize)> {
    let inside = text.strip_prefix('{')?;
    let inside = &inside[..inside.find('}')?];
    let (name, format) = inside.split_once(':').unwrap_or((inside, ""));
    let valid = !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && format.len() <= 9
        && format.bytes().all(|b| b == b'0')
        && !inside.ends_with(':');
    valid.then_some((name, format, inside.len() + 2))
}

fn fill(parts: &[Part], values: &NameParts) -> Option<String> {
    let has_words = |text: &str| text.chars().any(char::is_alphanumeric);
    let mut result = String::new();
    // Something has been written after the text at the start.
    let mut found = false;
    let mut is_first = true;
    let mut last_is_missing = false;
    let mut text = "";
    // The separators after the last value that was found.
    let mut separators: Vec<&str> = Vec::new();
    for part in parts {
        let value = match part {
            Part::Text(t) => {
                text = t;
                continue;
            }
            Part::Value { property, digits } => {
                values
                    .value(*property)
                    .map(|value| match value.parse::<u64>() {
                        Ok(number) if *digits > 0 => format!("{number:0digits$}"),
                        _ => value,
                    })
            }
            Part::Brackets(open, inside, close) => {
                fill(inside, values).map(|value| format!("{open}{value}{close}"))
            }
        };
        // Signs written together with a value, like the # in " - #{track}", belong to it.
        let (separator, sign) = match text.rfind(char::is_whitespace) {
            Some(index) => {
                let end = index + text[index..].chars().next().map_or(0, char::len_utf8);
                text.split_at(end)
            }
            None if is_first && !has_words(text) => ("", text),
            None => (text, ""),
        };
        if is_first {
            if value.is_some() || has_words(separator) {
                result.push_str(separator);
            }
        } else {
            separators.push(separator);
        }
        last_is_missing = value.is_none();
        if let Some(value) = value {
            if found {
                let visible = separators.iter().find(|s| !s.trim().is_empty());
                result.push_str(visible.or(separators.first()).unwrap_or(&""));
            }
            separators.clear();
            result.push_str(sign);
            result.push_str(&value);
            found = true;
        }
        is_first = false;
        text = "";
    }
    if !last_is_missing || has_words(text) {
        result.push_str(text);
    }
    found.then_some(result)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameSettings {
    pub template: Template,
    /// Shorter names are replaced with the file name.
    pub minimum_length: usize,
    /// Names without letters are replaced with the file name.
    pub require_letters: bool,
}

impl Default for NameSettings {
    fn default() -> Self {
        Self {
            template: Template::default(),
            minimum_length: 5,
            require_letters: true,
        }
    }
}

/// The name to show for a track.
pub fn track_name(parts: &NameParts, settings: &NameSettings) -> String {
    // The user's own name is used as it is, however short.
    if let Some(name) = parts
        .custom_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        return name.to_string();
    }
    let usable = |name: &String| {
        name.chars().count() >= settings.minimum_length.max(1)
            && (!settings.require_letters || name.chars().any(char::is_alphabetic))
            && !is_placeholder(name)
    };
    settings
        .template
        .fill(parts)
        .filter(usable)
        .unwrap_or_else(|| {
            let file = Path::new(parts.path).file_stem().unwrap_or_default();
            file.to_string_lossy().into_owned()
        })
}

/// Names like "(01) Track 01", which programs write when they don't know the title.
fn is_placeholder(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let is_number = |word: &str| word.bytes().all(|b| b.is_ascii_digit());
    words.clone().any(|word| word == "track")
        && words.all(|word| word == "track" || is_number(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: NameParts = NameParts {
        artist: Some("Artist"),
        album: Some("Album"),
        track_number: Some("3"),
        title: Some("Title"),
        year: Some("1999"),
        custom_name: None,
        path: "folder/file name.mp3",
    };

    fn fill(template: &str, parts: NameParts) -> String {
        Template::parse(template)
            .fill(&parts)
            .unwrap_or("nothing".into())
    }

    fn name(parts: NameParts) -> String {
        track_name(&parts, &NameSettings::default())
    }

    /// Every combination of missing values with the default template.
    #[test]
    fn missing_values_leave_no_marks() {
        let (artist, album, track_number, title) = (None, None, None, None);
        for (parts, expected) in [
            (FULL, "Artist - Album - (03) Title"),
            (NameParts { title, ..FULL }, "Artist - Album - (03)"),
            (
                NameParts {
                    track_number,
                    ..FULL
                },
                "Artist - Album - Title",
            ),
            (
                NameParts {
                    track_number,
                    title,
                    ..FULL
                },
                "Artist - Album",
            ),
            (NameParts { album, ..FULL }, "Artist - (03) Title"),
            (
                NameParts {
                    album,
                    title,
                    ..FULL
                },
                "Artist - (03)",
            ),
            (
                NameParts {
                    album,
                    track_number,
                    ..FULL
                },
                "Artist - Title",
            ),
            (
                NameParts {
                    album,
                    track_number,
                    title,
                    ..FULL
                },
                "Artist",
            ),
            (NameParts { artist, ..FULL }, "Album - (03) Title"),
            (
                NameParts {
                    artist,
                    title,
                    ..FULL
                },
                "Album - (03)",
            ),
            (
                NameParts {
                    artist,
                    track_number,
                    ..FULL
                },
                "Album - Title",
            ),
            (
                NameParts {
                    artist,
                    track_number,
                    title,
                    ..FULL
                },
                "Album",
            ),
            (
                NameParts {
                    artist,
                    album,
                    ..FULL
                },
                "(03) Title",
            ),
            (
                NameParts {
                    artist,
                    album,
                    title,
                    ..FULL
                },
                "(03)",
            ),
            (
                NameParts {
                    artist,
                    album,
                    track_number,
                    ..FULL
                },
                "Title",
            ),
            (
                NameParts {
                    artist,
                    album,
                    track_number,
                    title,
                    ..FULL
                },
                "nothing",
            ),
        ] {
            assert_eq!(fill(DEFAULT_TEMPLATE, parts), expected);
        }
    }

    #[test]
    fn other_templates_with_missing_values() {
        let no = NameParts {
            path: "",
            ..Default::default()
        };
        let title = NameParts {
            title: FULL.title,
            ..no
        };
        let artist = NameParts {
            artist: FULL.artist,
            ..no
        };
        for (template, parts, expected) in [
            ("{track}. {title}", FULL, "3. Title"),
            ("{track}. {title}", title, "Title"),
            ("{title} by {artist}", FULL, "Title by Artist"),
            ("{title} by {artist}", title, "Title"),
            ("{title} by {artist}", artist, "Artist"),
            ("{artist} - #{track} {title}", FULL, "Artist - #3 Title"),
            (
                "{artist} - #{track} {title}",
                NameParts {
                    track_number: None,
                    ..FULL
                },
                "Artist - Title",
            ),
            ("#{track} {title}", title, "Title"),
            ("Song: {artist} - {title}", title, "Song: Title"),
            ("Song: {artist} - {title}", no, "nothing"),
            ("{title} ({album}, {year})", FULL, "Title (Album, 1999)"),
            (
                "{title} ({album}, {year})",
                NameParts {
                    album: None,
                    ..FULL
                },
                "Title (1999)",
            ),
            ("{title} ({album}, {year})", title, "Title"),
            ("{title} [{album} <{year}>]", FULL, "Title [Album <1999>]"),
            (
                "{title} [{album} <{year}>]",
                NameParts { year: None, ..FULL },
                "Title [Album]",
            ),
            ("{title} (live)", title, "Title (live)"),
            ("{artist}/{title}!", artist, "Artist"),
            ("{artist}{title}", FULL, "ArtistTitle"),
        ] {
            assert_eq!(fill(template, parts), expected, "{template}");
        }
    }

    #[test]
    fn the_syntax_of_message_templates() {
        for (template, expected) in [
            ("{Title} {ARTIST}", "Title Artist"),
            ("{{title}} {title}", "{title} Title"),
            ("{{{title}}}", "{Title}"),
            ("{title:00} {track:0000}", "Title 0003"),
            ("{file} in {folder}", "file name in folder"),
            // These aren't valid, so they are text.
            ("{titel} {title}", "{titel} Title"),
            ("{title", "nothing"),
            ("{title} {artist", "Title {artist"),
            ("{title} } {}", "Title } {}"),
            (
                "{title} {track:x} {track:} {a b}",
                "Title {track:x} {track:} {a b}",
            ),
            ("{title} :) (", "Title :) ("),
            ("Ä{title}ö", "ÄTitleö"),
        ] {
            assert_eq!(fill(template, FULL), expected, "{template}");
        }
        let template = Template::parse("{titel} {title} {foo:00}");
        assert_eq!(template.unknown_names(), ["titel", "foo"]);
        assert!(Template::default().unknown_names().is_empty());
    }

    #[test]
    fn track_numbers_and_years() {
        for (number, expected) in [
            ("3", "03"),
            ("03", "03"),
            ("12", "12"),
            ("123", "123"),
            ("3/12", "03"),
            ("A1", "A1"),
            ("0", "nothing"),
            ("00/00", "nothing"),
            (" ", "nothing"),
        ] {
            assert_eq!(
                fill(
                    "{track:00}",
                    NameParts {
                        track_number: Some(number),
                        ..FULL
                    }
                ),
                expected
            );
        }
        for (year, expected) in [("1999-05-01", "1999"), ("0", "nothing"), ("199?", "199?")] {
            assert_eq!(
                fill(
                    "{year}",
                    NameParts {
                        year: Some(year),
                        ..FULL
                    }
                ),
                expected
            );
        }
    }

    /// The old version read the filled in text again, so tags could be used as formulas.
    #[test]
    fn braces_and_brackets_in_tags_are_kept() {
        let parts = NameParts {
            artist: Some("{title}"),
            title: Some("(x} {{artist}}"),
            ..FULL
        };
        assert_eq!(name(parts), "{title} - Album - (03) (x} {{artist}}");
    }

    /// The old version showed the file name instead of a short name given by the user.
    #[test]
    fn a_name_given_by_the_user_is_used_as_it_is() {
        for custom in ["My name", "ABC", "1999", "{title}"] {
            assert_eq!(
                name(NameParts {
                    custom_name: Some(custom),
                    ..FULL
                }),
                custom
            );
        }
        let empty = NameParts {
            custom_name: Some(" "),
            ..FULL
        };
        assert_eq!(name(empty), "Artist - Album - (03) Title");
    }

    #[test]
    fn unusable_names_fall_back_to_the_file_name() {
        let only = |title, track_number| NameParts {
            title,
            track_number,
            path: "C.D. file name.mp3",
            ..Default::default()
        };
        for parts in [
            only(None, None),
            only(Some("ABBA"), None),
            only(Some("123456"), None),
            only(Some("Track 01"), Some("1")),
            only(Some("TRACK"), Some("1")),
            only(Some("Track 01"), None),
        ] {
            assert_eq!(name(parts), "C.D. file name", "{parts:?}");
        }
        assert_eq!(
            name(only(Some("Track 01 live"), Some("1"))),
            "(01) Track 01 live"
        );
        assert_eq!(name(only(Some("Yö on"), None)), "Yö on");
        let settings = NameSettings {
            require_letters: false,
            ..Default::default()
        };
        assert_eq!(track_name(&only(Some("123456"), None), &settings), "123456");
    }
}
