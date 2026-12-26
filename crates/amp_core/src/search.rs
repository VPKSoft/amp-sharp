//! Finding tracks in the track list.
//!
//! - `words in any order` finds tracks that have all the words somewhere in their information.
//! - `y:>=1990&<2000` finds tracks by year. `y:1990` and `y:=1990` find a single year.
//! - `>2024-12-31` or `>=1.1.2024&<1.2.2024` finds tracks by the creation date of the file.
//!
//! Everything else is searched as text, also an incomplete `y:` that is still being written.

use jiff::civil::Date;

/// The information of a track in a form that is fast to search. Create it once for each track, not
/// for each search.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Searchable {
    text: String,
    year: Option<i32>,
    created: Option<Date>,
}

impl Searchable {
    /// - `fields`: artist, album, title, track number, path, shown name and so on.
    /// - `tags`: the other tags, a `name: value` pair on each line. Only the values are searched.
    /// - `created`: the day when the file was created, in local time.
    pub fn new<'a>(
        fields: impl IntoIterator<Item = Option<&'a str>>,
        year: Option<&'a str>,
        tags: Option<&'a str>,
        created: Option<Date>,
    ) -> Self {
        let tags = tags.unwrap_or_default().lines();
        let values = tags.map(|line| line.split_once(':').map_or(line, |(_, value)| value));
        let mut text = String::new();
        for field in fields.into_iter().flatten().chain(year).chain(values) {
            text.push_str(&field.to_lowercase());
            // The words of a query never have line breaks, so they can't match over two fields.
            text.push('\n');
        }
        Self {
            text,
            year: year.and_then(leading_year),
            created,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Query {
    Year(Vec<(Comparison, i32)>),
    Created(Vec<(Comparison, Date)>),
    /// All of these must be found. Empty finds everything.
    Words(Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Less,
    LessOrEqual,
    Equal,
    GreaterOrEqual,
    Greater,
}

impl Query {
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        let lower = text.to_lowercase();
        if let Some(year) = lower
            .strip_prefix("y:")
            .and_then(|t| conditions(t, true, parse_year))
        {
            return Self::Year(year);
        }
        if let Some(created) = conditions(text, false, parse_date) {
            return Self::Created(created);
        }
        Self::Words(lower.split_whitespace().map(str::to_string).collect())
    }

    pub fn matches(&self, track: &Searchable) -> bool {
        match self {
            Self::Year(conditions) => is_in_range(track.year, conditions),
            Self::Created(conditions) => is_in_range(track.created, conditions),
            Self::Words(words) => words.iter().all(|word| track.text.contains(word)),
        }
    }
}

/// Reads conditions like `>=1990&<2000`, or returns `None` if any of them is invalid.
fn conditions<T>(
    text: &str,
    operator_is_optional: bool,
    parse: impl Fn(&str) -> Option<T>,
) -> Option<Vec<(Comparison, T)>> {
    let condition = |text: &str| {
        let text = text.trim();
        let (comparison, value) = [
            (">=", Comparison::GreaterOrEqual),
            ("<=", Comparison::LessOrEqual),
            (">", Comparison::Greater),
            ("<", Comparison::Less),
            ("=", Comparison::Equal),
        ]
        .into_iter()
        .find_map(|(operator, comparison)| Some((comparison, text.strip_prefix(operator)?)))
        .or(operator_is_optional.then_some((Comparison::Equal, text)))?;
        Some((comparison, parse(value.trim())?))
    };
    text.split('&').map(condition).collect()
}

/// Tracks without a value are never in the range.
fn is_in_range<T: PartialOrd>(value: Option<T>, conditions: &[(Comparison, T)]) -> bool {
    value.is_some_and(|value| {
        conditions
            .iter()
            .all(|(comparison, limit)| match comparison {
                Comparison::Less => value < *limit,
                Comparison::LessOrEqual => value <= *limit,
                Comparison::Equal => value == *limit,
                Comparison::GreaterOrEqual => value >= *limit,
                Comparison::Greater => value > *limit,
            })
    })
}

fn parse_year(text: &str) -> Option<i32> {
    (text.len() == 4).then(|| leading_year(text)).flatten()
}

/// The year in the start of a tag, which can also be a whole date like `1999-05-01`.
fn leading_year(text: &str) -> Option<i32> {
    let text = text.trim();
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    (digits == 4).then(|| text[..4].parse().ok()).flatten()
}

/// Reads `2024-12-31` or `31.12.2024`.
fn parse_date(text: &str) -> Option<Date> {
    let numbers = |separator| {
        let parts: Option<Vec<i16>> = text
            .split(separator)
            .map(|part| part.parse().ok())
            .collect();
        parts.and_then(|parts| <[i16; 3]>::try_from(parts).ok())
    };
    let [year, month, day] =
        numbers('-').or_else(|| numbers('.').map(|[day, month, year]| [year, month, day]))?;
    // Two-digit years are most likely still being written.
    if year < 1000 {
        return None;
    }
    Date::new(year, month.try_into().ok()?, day.try_into().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn track(year: &str) -> Searchable {
        Searchable::new(
            [
                Some("Mötley Crüe"),
                None,
                Some("Kickstart My Heart"),
                Some("C:\\Music\\a.mp3"),
            ],
            Some(year),
            Some("Composer: Nikki Sixx\nComment: see http://example.com/x\nloose line"),
            Some(date(2024, 5, 17)),
        )
    }

    fn found(query: &str) -> bool {
        Query::parse(query).matches(&track("1989"))
    }

    #[test]
    fn words_are_found_in_any_order_and_field() {
        for query in [
            "",
            "  ",
            "kickstart",
            "HEART crüe",
            "MÖTLEY",
            "my heart",
            "1989",
            "music\\a",
            "sixx nikki",
            "loose",
        ] {
            assert!(found(query), "{query}");
        }
        for query in ["heart missing", "crue", "crüekickstart"] {
            assert!(!found(query), "{query}");
        }
    }

    #[test]
    fn tag_names_are_not_searched_but_whole_values_are() {
        assert!(!found("composer"));
        // The old version searched only the part before the second colon.
        assert!(found("example.com"));
    }

    /// The old version compared the years the wrong way round: `y:>2000` found tracks before 2000.
    #[test]
    fn years() {
        for query in [
            "y:>1988",
            "y:>=1989",
            "y:<1990",
            "Y:<=1989",
            "y:=1989",
            "y:1989",
            "y: >= 1980 & < 1990",
        ] {
            assert!(found(query), "{query}");
        }
        for query in [
            "y:>1989",
            "y:<1989",
            "y:>=1990",
            "y:<=1988",
            "y:=1988",
            "y:>=1980&<1989",
        ] {
            assert!(!found(query), "{query}");
        }
    }

    #[test]
    fn years_are_read_from_dates_and_missing_years_are_not_found() {
        let query = Query::parse("y:=1999");
        assert!(query.matches(&track("1999-05-01")));
        for year in ["", "unknown", "99", "19995"] {
            assert!(!query.matches(&track(year)), "{year}");
            assert!(!Query::parse("y:<2050").matches(&track(year)), "{year}");
        }
    }

    #[test]
    fn creation_dates() {
        for query in [
            ">2024-05-16",
            ">=2024-05-17",
            "<18.5.2024",
            "=17.05.2024",
            ">=1.5.2024 & <1.6.2024",
        ] {
            assert!(found(query), "{query}");
        }
        for query in [">2024-05-17", "<17.5.2024", ">=2024-01-01&<2024-05-01"] {
            assert!(!found(query), "{query}");
        }
        assert!(!Query::parse("<2050-01-01").matches(&Searchable::default()));
    }

    #[test]
    fn incomplete_conditions_are_searched_as_text() {
        for query in [
            "y:",
            "y:>",
            "y:>19",
            "y:abcd",
            ">",
            "<3",
            ">2024-13-01",
            ">1.1.24",
            "2024-05-17",
            ">=2024-01-01&",
        ] {
            assert!(matches!(Query::parse(query), Query::Words(_)), "{query}");
        }
    }
}
