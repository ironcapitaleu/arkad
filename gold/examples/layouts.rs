//! # Layouts
//!
//! Prints `layouts.json`. After a change to a layout or a label, write the fixture again:
//!
//! ```bash
//! cargo run -p gold --example layouts > gold/fixtures/layouts.json
//! ```

use gold::layouts::layouts_row;
use serde_json::Value;

fn main() -> Result<(), serde_json::Error> {
    let body: Value = serde_json::from_str(&layouts_row().body)?;
    println!("{}", serde_json::to_string_pretty(&body)?);
    Ok(())
}
