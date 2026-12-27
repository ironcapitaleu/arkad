//! Prints the two scores of a release, and each figure that is wrong or missing.
//!
//! ```sh
//! cargo run -p data_quality --example benchmark -- <answer key>.csv <release>/companies
//! ```
//!
//! The repository is public, so keep the key and this output outside it.

use std::error::Error;
use std::path::PathBuf;
use std::{env, fs};

use data_quality::benchmark::{Answer, AnswerKey, BenchmarkReport, Outcome};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args_os().skip(1).map(PathBuf::from);
    let (Some(key), Some(companies)) = (arguments.next(), arguments.next()) else {
        return Err("Name the answer key and the folder of the company files".into());
    };
    let key = AnswerKey::from_csv(&fs::read_to_string(key)?)?;
    let mut report = BenchmarkReport::new(&key);
    let mut ciks: Vec<u64> = key.entries().iter().map(|entry| entry.cik).collect();
    ciks.dedup();
    for cik in ciks {
        let file = fs::read(companies.join(format!("{cik:010}.json")))?;
        report.add_company(cik, &serde_json::from_slice(&file)?);
    }

    println!("{}", report.scores());
    for figure in report.figures() {
        let outcome = match figure.outcome() {
            Outcome::Wrong => "wrong",
            Outcome::Missing => "missing",
            Outcome::Correct | Outcome::LeftOut => continue,
        };
        let filed = match figure.entry.answer {
            Answer::Filed(amount) => Some(amount),
            Answer::Open | Answer::NoSuchLine | Answer::NoSingleValue => None,
        };
        let show = |value: Option<f64>| value.map_or_else(|| "none".to_owned(), |v| v.to_string());
        let entry = &figure.entry;
        println!(
            "{outcome}: {} {} {}, key {}, ours {} ({})",
            entry.ticker,
            entry.figure,
            entry.period,
            show(filed),
            show(figure.our_value),
            entry.accession,
        );
    }
    Ok(())
}
