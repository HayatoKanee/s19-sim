//! Render a verified 19.1C simulation into a single offline review document.
mod art;
#[cfg(test)]
mod demo_tests;
mod report;

use s19sim::replay::Error;
use serde_json::Value;
use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Write};
use std::path::PathBuf;

const USAGE: &str = "\
s19view TRACE.jsonl|- --out NEW.html [--round 4-1] [--seat 1..8]
        [--lang en|zh] [--ddragon ROOT] [--portraits DIR] [--no-art]
Reads a verified client-v4 or season-19.1C trace, including compact recordings.
The optional ROOT contains img/tft-item, img/tft-trait and img/tft-augment.
--portraits accepts numbered or original PNG/JPEG/WebP files.
English is the default. No files are fetched. An existing output is never replaced.";

#[derive(Default)]
struct Options {
    input: String,
    out: PathBuf,
    round: Option<String>,
    seat: Option<usize>,
    lang: String,
    ddragon: Option<PathBuf>,
    portraits: Option<PathBuf>,
    no_art: bool,
}
impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, Error> {
        let mut options = Self {
            input: args.next().ok_or(USAGE)?,
            lang: "en".into(),
            ..Default::default()
        };
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| format!("missing value for {arg}"))
            };
            match arg.as_str() {
                "--round" => options.round = Some(value()?),
                "--seat" => {
                    options.seat = Some(match value()?.parse::<usize>()? {
                        n @ 1..=8 => n - 1,
                        _ => return Err("seat must be 1..8".into()),
                    })
                }
                "--out" => options.out = value()?.into(),
                "--lang" => options.lang = value()?,
                "--ddragon" => options.ddragon = Some(value()?.into()),
                "--portraits" => options.portraits = Some(value()?.into()),
                "--no-art" => options.no_art = true,
                _ => return Err(format!("unknown option {arg}\n{USAGE}").into()),
            }
        }
        if !matches!(options.lang.as_str(), "zh" | "en") {
            return Err("lang must be zh or en".into());
        }
        if options.no_art && (options.ddragon.is_some() || options.portraits.is_some()) {
            return Err("--no-art cannot be combined with image directories".into());
        }
        if options.out.as_os_str().is_empty() {
            return Err(USAGE.into());
        }
        Ok(options)
    }
}

fn document(data: &Value) -> String {
    // Even application/json scripts can end at an HTML closing tag.
    let safe = data.to_string().replace('<', "\\u003c");
    include_str!("web/viewer.html")
        .replace("<!--studio-->", include_str!("web/studio.html"))
        .replace(
            "/*__STYLE__*/",
            concat!(
                include_str!("web/viewer.css"),
                "\n",
                include_str!("web/studio.css")
            ),
        )
        .replace(
            "/*__VIEW__*/",
            &include_str!("web/viewer.js").replace(
                "/*__STUDIO__*/",
                concat!(
                    include_str!("web/events.js"),
                    "\n",
                    include_str!("web/arena.js"),
                    "\n",
                    include_str!("web/studio.js")
                ),
            ),
        )
        .replacen("__REPORT_DATA__", &safe, 1)
}

fn run(options: Options) -> Result<(), Error> {
    let mut data = if options.input == "-" {
        report::read(io::stdin().lock(), &options)?
    } else {
        report::read(BufReader::new(File::open(&options.input)?), &options)?
    };
    art::populate(&mut data, &options)?;
    let html = document(&data);
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&options.out)?;
    file.write_all(html.as_bytes())?;
    eprintln!(
        "Verified {} rounds · {} KiB · {}",
        data["rounds"].as_array().unwrap().len(),
        html.len() / 1024,
        options.out.display()
    );
    Ok(())
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    if matches!(args.peek().map(String::as_str), Some("-h" | "--help")) {
        println!("{USAGE}");
        return;
    }
    if let Err(e) = Options::parse(args).and_then(run) {
        eprintln!("s19view: {e}");
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_inline_markup_from_report() {
        let html = document(&serde_json::json!({"value":"</script><b>oops"}));
        assert!(!html.contains("<b>oops"));
        assert!(html.contains("\\u003c/script>"));
    }
    #[test]
    fn limits() {
        for invalid in [
            "x --out x --seat 0",
            "x --out x --seat 9",
            "x --out x --lang de",
            "x --out x --ddragon x --no-art",
            "x --round 1-1",
        ] {
            assert!(Options::parse(invalid.split_whitespace().map(str::to_owned)).is_err());
        }
    }
}
