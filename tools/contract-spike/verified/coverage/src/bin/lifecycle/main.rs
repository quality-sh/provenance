use std::fmt::Write;
use std::fs;
use std::path::Path;

use anyhow::Result;
use binding_coverage_experiment::lifecycle::cases;

#[cfg(test)]
mod tests;

fn main() -> Result<()> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let goals = fs::read_to_string(here.join("relations/Lifecycle.conjectures"))?;
    let mut tests = String::from("use binding_coverage_experiment::lifecycle::{check, Action};\n");
    for (index, case) in cases(&goals)?.iter().enumerate() {
        let name = case
            .goals
            .join("_")
            .chars()
            .fold(format!("case_{index}_"), |mut name, c| {
                if c.is_ascii_uppercase() {
                    name.push('_');
                }
                name.push(c.to_ascii_lowercase());
                name
            });
        println!(
            "{}: {:?} {:?}",
            case.goals.join(", "),
            case.action,
            case.parents
        );
        writeln!(
            tests,
            "
#[test]
fn {name}() {{
    check(&{:?}, Action::{:?}).unwrap();
}}",
            case.parents, case.action
        )?;
    }
    let dir = here.join("build/lifecycle");
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join("Cargo.toml"),
        r#"[package]
name = "generated-lifecycle"
edition = "2021"
publish = false

[workspace]

[dependencies]
binding-coverage-experiment = { path = "../../coverage" }

[[test]]
name = "lifecycle"
path = "tests.rs"
"#,
    )?;
    fs::write(dir.join("tests.rs"), tests)?;
    Ok(())
}
