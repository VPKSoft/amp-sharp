//! The command line options.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// Back up the library and the settings to this file at startup.
    pub backup: Option<PathBuf>,
    /// Restore the library and the settings from this file at startup.
    pub restore: Option<PathBuf>,
}

const HELP: &str = "
Usage: amp [options]

  -b, --backup <file>   Back up the library and the settings to a zip file at startup
  -r, --restore <file>  Replace the library and the settings with a backup at startup
  -h, --help            Show this help
  -V, --version         Show the version
";

static OPTIONS: OnceLock<Options> = OnceLock::new();

/// The options the application was started with.
pub fn options() -> &'static Options {
    OPTIONS.get_or_init(Options::default)
}

/// Reads the command line. Returns the exit code if the application must not start.
pub fn run() -> Option<i32> {
    let folder = std::env::current_dir().unwrap_or_default();
    match parse(std::env::args_os().skip(1), &folder) {
        Ok(Parsed::Start(options)) => {
            let _ = OPTIONS.set(options);
            None
        }
        Ok(Parsed::Print(text)) => {
            attach_console();
            println!("{text}");
            Some(0)
        }
        Err(error) => {
            attach_console();
            eprintln!("{error}\n{HELP}");
            Some(2)
        }
    }
}

/// The options of another start of the application. It has checked them already.
pub fn options_of_another_start(arguments: Vec<String>, folder: &Path) -> Options {
    match parse(arguments.into_iter().skip(1).map(OsString::from), folder) {
        Ok(Parsed::Start(options)) => options,
        _ => Options::default(),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Start(Options),
    Print(String),
}

/// Relative paths are in the given folder.
fn parse(arguments: impl IntoIterator<Item = OsString>, folder: &Path) -> Result<Parsed, String> {
    let mut options = Options::default();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let name = argument.to_string_lossy();
        let target = match name.as_ref() {
            "-b" | "--backup" => &mut options.backup,
            "-r" | "--restore" => &mut options.restore,
            "-h" | "--help" => return Ok(Parsed::Print(HELP.trim_start().to_string())),
            "-V" | "--version" => {
                return Ok(Parsed::Print(format!("amp# {}", env!("CARGO_PKG_VERSION"))));
            }
            // macOS adds its own argument when the application is started from the Finder.
            name if name.starts_with("-psn_") => continue,
            _ => return Err(format!("Unknown option: {name}")),
        };
        let file = arguments.next().filter(|file| !file.is_empty());
        let file = file.ok_or_else(|| format!("{name} needs a file name"))?;
        let file = folder.join(file);
        *target = Some(std::path::absolute(&file).unwrap_or(file));
    }
    Ok(Parsed::Start(options))
}

/// A Windows application without a console window prints nothing unless it uses the console it was
/// started from.
fn attach_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        // SAFETY: This has no requirements. It fails harmlessly if there is no console.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_text(arguments: &[&str]) -> Result<Parsed, String> {
        let folder = std::env::current_dir().unwrap();
        parse(arguments.iter().map(OsString::from), &folder)
    }

    #[test]
    fn options_are_read() {
        assert_eq!(parse_text(&[]), Ok(Parsed::Start(Options::default())));
        let Ok(Parsed::Start(options)) = parse_text(&["-b", "new.zip", "--restore", "old.zip"])
        else {
            panic!("the options must be valid");
        };
        // The working folder can change later.
        let folder = std::env::current_dir().unwrap();
        assert_eq!(options.backup, Some(folder.join("new.zip")));
        assert_eq!(options.restore, Some(folder.join("old.zip")));
        assert!(matches!(
            parse_text(&["--backup", "a.zip", "--help"]),
            Ok(Parsed::Print(_))
        ));
    }

    #[test]
    fn another_start_has_its_own_folder() {
        let folder = std::env::temp_dir();
        let start = |arguments: &[&str]| {
            let arguments = arguments.iter().map(ToString::to_string).collect();
            options_of_another_start(arguments, &folder)
        };
        let options = start(&["amp", "--backup", "new.zip"]);
        assert_eq!(options.backup, Some(folder.join("new.zip")));
        assert_eq!(start(&["amp"]), Options::default());
    }

    #[test]
    fn wrong_options_are_refused() {
        assert!(parse_text(&["--restore"]).is_err());
        assert!(parse_text(&["--pid", "1"]).is_err());
        assert!(parse_text(&["file.mp3"]).is_err());
    }
}
