use std::{
    env,
    ffi::{OsStr, OsString},
    fmt, fs,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process,
};

use jsonrepair_rs::{jsonrepair_reader_to_writer, JsonRepairStreamError};

const HELP: &str = "\
Repair malformed JSON-like text into valid JSON.

Usage:
  jsonrepair [OPTIONS] [--] [INPUT_FILE]

Arguments:
  INPUT_FILE          Read input from this file. Reads stdin when omitted or '-'.

Options:
  -o, --output PATH   Write repaired JSON to PATH instead of stdout.
  -h, --help          Print help.
  -V, --version       Print version.

Exit Codes:
  0                   Repaired successfully or printed help/version.
  1                   Repair, input, or output error.
  2                   Command-line usage error.
";

fn main() {
    match run() {
        Ok(()) => {}
        Err(CliError::Usage(message)) => {
            let mut stderr = io::stderr().lock();
            let _ = writeln!(stderr, "jsonrepair: {message}");
            let _ = writeln!(stderr, "Try 'jsonrepair --help' for usage.");
            process::exit(2);
        }
        Err(err) => {
            let _ = writeln!(io::stderr().lock(), "jsonrepair: {err}");
            process::exit(1);
        }
    }
}

fn run() -> Result<(), CliError> {
    let args = Args::parse(env::args_os().skip(1))?;

    if args.help || args.version {
        let mut out = io::stdout().lock();
        let result = if args.help {
            out.write_all(HELP.as_bytes())
        } else {
            writeln!(out, "jsonrepair {}", env!("CARGO_PKG_VERSION"))
        };
        return result
            .and_then(|()| out.flush())
            .map_err(|source| CliError::Io {
                action: "failed to write to stdout".into(),
                source,
            });
    }

    if let Some(path) = args
        .input
        .as_deref()
        .filter(|path| path.as_os_str() != OsStr::new("-"))
    {
        let mut input = File::open(path).map_err(|source| CliError::Io {
            action: format!("failed to read {}", path.display()),
            source,
        })?;
        repair_to_output(&mut input, args.output.as_deref())?;
    } else {
        let stdin = io::stdin();
        let mut input = stdin.lock();
        repair_to_output(&mut input, args.output.as_deref())?;
    }

    Ok(())
}

fn repair_to_output(input: &mut dyn Read, output_path: Option<&Path>) -> Result<(), CliError> {
    if let Some(path) = output_path {
        let mut repaired = Vec::new();
        jsonrepair_reader_to_writer(input, &mut repaired)?;

        fs::write(path, repaired).map_err(|source| CliError::Io {
            action: format!("failed to write {}", path.display()),
            source,
        })?;
    } else {
        let stdout = io::stdout();
        let mut output = stdout.lock();
        jsonrepair_reader_to_writer(input, &mut output)?;
        output.flush().map_err(JsonRepairStreamError::Write)?;
    }

    Ok(())
}

#[derive(Debug, Default)]
struct Args {
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    help: bool,
    version: bool,
}

impl Args {
    fn parse(raw_args: impl IntoIterator<Item = OsString>) -> Result<Self, CliError> {
        let mut args = Self::default();
        let mut raw_args = raw_args.into_iter();
        let mut positional_only = false;

        while let Some(arg) = raw_args.next() {
            if !positional_only && arg == OsStr::new("--") {
                positional_only = true;
                continue;
            }
            if positional_only {
                if args.input.replace(PathBuf::from(arg)).is_some() {
                    return Err(CliError::Usage(
                        "expected at most one input file".to_string(),
                    ));
                }
                continue;
            }
            if arg == OsStr::new("-h") || arg == OsStr::new("--help") {
                args.help = true;
            } else if arg == OsStr::new("-V") || arg == OsStr::new("--version") {
                args.version = true;
            } else if arg == OsStr::new("-o") || arg == OsStr::new("--output") {
                let output = raw_args.next().ok_or_else(|| {
                    CliError::Usage("--output requires a path argument".to_string())
                })?;
                args.output = Some(PathBuf::from(output));
            } else if let Some(output) = parse_output_equals(&arg) {
                args.output = Some(PathBuf::from(output));
            } else if looks_like_unknown_option(&arg) {
                return Err(CliError::Usage(format!(
                    "unknown option {}",
                    display_arg(&arg)
                )));
            } else if args.input.replace(PathBuf::from(&arg)).is_some() {
                return Err(CliError::Usage(
                    "expected at most one input file".to_string(),
                ));
            }
        }

        Ok(args)
    }
}

#[cfg(unix)]
fn parse_output_equals(arg: &OsStr) -> Option<OsString> {
    use std::os::unix::ffi::OsStrExt;

    arg.as_bytes()
        .strip_prefix(b"--output=")
        .map(|path| OsStr::from_bytes(path).to_os_string())
}

#[cfg(windows)]
fn parse_output_equals(arg: &OsStr) -> Option<OsString> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let mut units = arg.encode_wide();
    for expected in "--output=".encode_utf16() {
        if units.next() != Some(expected) {
            return None;
        }
    }
    Some(OsString::from_wide(&units.collect::<Vec<_>>()))
}

#[cfg(not(any(unix, windows)))]
fn parse_output_equals(arg: &OsStr) -> Option<OsString> {
    let arg = arg.to_str()?;
    arg.strip_prefix("--output=").map(OsString::from)
}

fn looks_like_unknown_option(arg: &OsStr) -> bool {
    arg != OsStr::new("-") && arg.to_string_lossy().starts_with('-')
}

fn display_arg(arg: &OsStr) -> String {
    arg.to_string_lossy().into_owned()
}

#[derive(Debug)]
enum CliError {
    Usage(String),
    Io { action: String, source: io::Error },
    Repair(JsonRepairStreamError),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => f.write_str(message),
            Self::Io { action, source } => write!(f, "{action}: {source}"),
            Self::Repair(err) => err.fmt(f),
        }
    }
}

impl From<JsonRepairStreamError> for CliError {
    fn from(err: JsonRepairStreamError) -> Self {
        Self::Repair(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_equals_preserves_unicode_empty_and_equals_paths() {
        for path in ["", "目录/🦀=report.json", "-report.json"] {
            let argument = OsString::from(format!("--output={path}"));
            assert_eq!(parse_output_equals(&argument), Some(OsString::from(path)));
        }
        for argument in ["--output", "--outputs=x", "x--output=y"] {
            assert_eq!(parse_output_equals(OsStr::new(argument)), None);
        }
    }

    #[cfg(windows)]
    #[test]
    fn output_equals_preserves_unpaired_utf16_surrogates() {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};

        for suffix in [vec![0xD800, 0x0061], vec![0xDC00, 0x003D, 0xDFFF]] {
            let mut argument: Vec<_> = "--output=".encode_utf16().collect();
            argument.extend_from_slice(&suffix);
            let parsed = parse_output_equals(&OsString::from_wide(&argument)).unwrap();
            assert_eq!(parsed.encode_wide().collect::<Vec<_>>(), suffix);
        }
    }

    #[cfg(unix)]
    #[test]
    fn output_equals_preserves_non_utf8_bytes() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};

        for suffix in [vec![0xFF, b'='], vec![0xFE], "\u{FFFD}".as_bytes().to_vec()] {
            let mut argument = b"--output=".to_vec();
            argument.extend_from_slice(&suffix);
            let parsed = parse_output_equals(&OsString::from_vec(argument)).unwrap();
            assert_eq!(parsed.as_bytes(), suffix);
        }
    }
}
