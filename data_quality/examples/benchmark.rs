//! # Benchmark
//!
//! Prints the two scores of a release. It then lists each wrong, missing, or open figure, and each figure
//! that we show although the key has none. With a third argument, it also writes every figure with its source to that
//! CSV file. With a fourth argument, it also writes an HTML page that shows the run to a person.
//! The fifth argument is the name of the benchmark for the title of that page.
//!
//! ```sh
//! cargo run -p data_quality --example benchmark -- <answer key>.csv <release>/companies [<figures>.csv [<page>.html [<name>]]]
//! ```
//!
//! The repository is public, so keep the key and this output outside it.

use std::error::Error;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::{env, fs};

use data_quality::benchmark::{Answer, AnswerKey, BenchmarkReport, Outcome};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args_os().skip(1).map(PathBuf::from);
    let (Some(key), Some(companies)) = (arguments.next(), arguments.next()) else {
        return Err("Name the answer key and the folder of the company files".into());
    };
    let text = fs::read_to_string(&key).map_err(|error| format!("{}: {error}", key.display()))?;
    let key = AnswerKey::from_csv(&text)?;
    let mut report = BenchmarkReport::new(&key);
    let mut ciks: Vec<u64> = key.entries().iter().map(|entry| entry.cik).collect();
    ciks.sort_unstable();
    ciks.dedup();
    let mut files_read = 0;
    for cik in ciks {
        let path = companies.join(format!("{cik:010}.json"));
        match fs::read(&path) {
            Ok(file) => {
                let body = serde_json::from_slice(&file)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                report.add_company(cik, &body);
                files_read += 1;
            }
            // The figures of a company without a file stay missing.
            Err(error) if error.kind() == ErrorKind::NotFound => {
                eprintln!("no company file: {}", path.display());
            }
            Err(error) => return Err(format!("{}: {error}", path.display()).into()),
        }
    }
    if files_read == 0 {
        return Err(format!("no company file of the key in {}", companies.display()).into());
    }

    if let Some(path) = arguments.next() {
        fs::File::create(&path)
            .and_then(|file| report.write_csv(file))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    if let Some(path) = arguments.next() {
        let name = arguments.next().map_or_else(
            || "of a local run".to_owned(),
            |name| name.display().to_string(),
        );
        fs::File::create(&path)
            .and_then(|file| report.write_html(&name, file))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }

    println!("{}", report.scores());
    for figure in report.figures() {
        let outcome = match figure.outcome() {
            Outcome::Wrong => "wrong",
            Outcome::Missing if matches!(figure.entry.answer, Answer::Open) => "open",
            Outcome::Missing => "missing",
            Outcome::LeftOut if figure.our_value.is_some() => "not in key",
            Outcome::Correct | Outcome::LeftOut => continue,
        };
        let show = |value: Option<f64>| value.map_or_else(|| "none".to_owned(), |v| v.to_string());
        let entry = &figure.entry;
        println!(
            "{outcome}: {} {} {} {}, key {}, ours {} ({})",
            entry.ticker,
            entry.figure,
            entry.period_kind,
            entry.period,
            show(entry.answer.filed_value()),
            show(figure.our_value),
            entry.accession,
        );
    }
    Ok(())
}
