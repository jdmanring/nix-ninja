use anyhow::Result;
use clap::Parser;
use deps_infer::c_include_parser;
use deps_infer::clang_infer;
use deps_infer::include_compare::compare_include_sets;
use std::path::PathBuf;

/// Run the regex include scanner and the libclang include scanner over one
/// source file and print what each found and the difference.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    /// Source file to scan
    source: PathBuf,

    /// Include dirs, defines and other compiler flags, passed through to
    /// both scanners as one compiler command line
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    flags: Vec<String>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let mut words = vec!["cc".to_string()];
    words.extend(args.flags.iter().cloned());
    words.push(args.source.display().to_string());
    let cmdline = shell_words::join(words);

    let regex = c_include_parser::retrieve_c_includes(&cmdline, vec![args.source.clone()], None)?;
    let clang = clang_infer::retrieve_c_includes(&cmdline, vec![args.source.clone()])?;
    let source = std::fs::canonicalize(&args.source).unwrap_or(args.source.clone());
    let regex: Vec<_> = regex
        .into_iter()
        .filter(|path| std::fs::canonicalize(path).ok().as_ref() != Some(&source))
        .collect();
    let clang: Vec<_> = clang
        .into_iter()
        .filter(|path| std::fs::canonicalize(path).ok().as_ref() != Some(&source))
        .collect();
    let diff = compare_include_sets(regex, clang);
    let regex_count = diff.common.len() + diff.regex_only.len();
    let clang_count = diff.common.len() + diff.clang_only.len();

    println!("=== {} ===", args.source.display());
    println!(
        "regex: {}  clang: {}  common: {}",
        regex_count,
        clang_count,
        diff.common.len()
    );
    println!("only regex ({}):", diff.regex_only.len());
    for p in &diff.regex_only {
        println!("  - {}", p.display());
    }
    println!("only clang ({}):", diff.clang_only.len());
    for p in &diff.clang_only {
        println!("  + {}", p.display());
    }
    Ok(())
}
