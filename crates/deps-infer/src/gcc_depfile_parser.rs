use crate::last_name::LastName;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Error types for dependency extraction
#[derive(Debug)]
pub enum DepsError {
    ParseError(String),
    ExecutionError(std::io::Error),
    UnsupportedCompiler(String),
    ProcessFailed(i32, String),
}

impl From<std::io::Error> for DepsError {
    fn from(error: std::io::Error) -> Self {
        DepsError::ExecutionError(error)
    }
}

impl std::fmt::Display for DepsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DepsError::ParseError(msg) => write!(f, "Failed to parse command: {msg}"),
            DepsError::ExecutionError(err) => write!(f, "Execution error: {err}"),
            DepsError::UnsupportedCompiler(compiler) => {
                write!(f, "Unsupported compiler: {compiler}")
            }
            DepsError::ProcessFailed(code, output) => {
                write!(f, "Process failed with exit code {code}: {output}")
            }
        }
    }
}

impl std::error::Error for DepsError {}

/// Configuration for dependency extraction
pub struct DepsConfig {
    /// Path where the dependency file should be written
    pub output_path: PathBuf,

    /// Whether to include system headers in dependencies
    pub include_system_headers: bool,
}

impl Default for DepsConfig {
    fn default() -> Self {
        Self {
            output_path: PathBuf::from("deps.d"),
            include_system_headers: false,
        }
    }
}

/// List of supported GCC-compatible compilers
static SUPPORTED_COMPILERS: &[&str] = &[
    "gcc", "g++", "clang", "clang++", "cc", "c++", "emcc", "em++",
];

/// The flag that forces a header into a compile, `-include` or `-imacros`,
/// with the name when it is attached (`-includeconfig.h`) and None when the
/// next word holds it. clang's `-include-pch` names no header. CMake writes
/// `-Xclang -include -Xclang <name>` for clang, so a caller drops the
/// `-Xclang` words first.
pub fn forced_header_flag(word: &str) -> Option<(&'static str, Option<&str>)> {
    if word == "-include-pch" {
        return None;
    }
    ["-include", "-imacros"].into_iter().find_map(|flag| {
        let name = word.strip_prefix(flag)?;
        Some((flag, (!name.is_empty()).then_some(name)))
    })
}

fn file_name(word: &str) -> &str {
    let name = Path::new(word).last_name();
    name.and_then(|name| name.to_str()).unwrap_or(word)
}

/// Whether `word` is one that can stand before the compiler: `env`, a
/// compiler launcher, or a `NAME=value` assignment.
fn before_compiler(word: &str) -> bool {
    let assignment = word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    assignment || ["env", "ccache", "sccache", "distcc"].contains(&file_name(word))
}

/// Creates a command that will only generate dependencies from a compiler command
pub fn create_deps_command(cmdline: &str, config: &DepsConfig) -> Result<Command, DepsError> {
    // Parse the command using shellwords
    let args = match crate::words::split(cmdline) {
        Ok(args) => args,
        Err(e) => return Err(DepsError::ParseError(e.to_string())),
    };
    create_deps_command_of(&args, config)
}

/// What a preprocessor run needs of a compile.
struct Compile<'a> {
    compiler: &'a str,
    include_flags: Vec<Cow<'a, str>>,
    std_flag: Option<&'a str>,
    define_flags: Vec<Cow<'a, str>>,
    source: &'a str,
}

/// The file a compile reads as its source, where the command is one.
pub fn compiled_source(args: &[String]) -> Option<&str> {
    read_compile(args).ok().map(|c| c.source)
}

fn read_compile(args: &[String]) -> Result<Compile<'_>, DepsError> {
    let args: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "-Xclang")
        .collect();

    // `ccache gcc ...`, `env CCACHE_DIR=/x ccache gcc ...`: the compiler is the
    // first word that is not a launcher or an assignment. "ccache" would pass
    // the test below, which only asks for a name holding "cc".
    let Some(at) = args.iter().position(|arg| !before_compiler(arg)) else {
        return Err(DepsError::ParseError("No compiler in command".to_string()));
    };
    let args = &args[at..];

    // Check if compiler is supported
    let compiler = args[0];
    let compiler_name = file_name(compiler);

    if !SUPPORTED_COMPILERS
        .iter()
        .any(|&c| compiler_name == c || compiler_name.contains(c))
    {
        return Err(DepsError::UnsupportedCompiler(compiler.to_string()));
    }

    let mut include_flags: Vec<Cow<str>> = Vec::new();
    let mut std_flag = None;
    let mut define_flags: Vec<Cow<str>> = Vec::new();
    let mut source = None;

    // Process arguments
    let mut i = 1;
    while i < args.len() {
        let arg = args[i];

        // Handle include paths
        if arg.starts_with("-I") {
            if arg.len() > 2 {
                include_flags.push(arg.into());
            } else if i + 1 < args.len() {
                include_flags.push(format!("-I{}", args[i + 1]).into());
                i += 1;
            }
        }
        // Handle the other include-path flags. `-iquote` was dropped here
        // while the scanner honored it, so a TU whose only route to a
        // header was a quote dir preprocessed against a narrower search
        // path than the compile uses and failed for a reason that was not
        // the TU's: qemu's `-iquote .` is where every `<target>-config-
        // target.h` lives.
        else if let Some(flag) = ["-isystem", "-iquote", "-idirafter"]
            .iter()
            .find(|f| arg.starts_with(*f))
        {
            // Pass the flag and directory as two arguments. nvcc does not
            // accept a directory that is directly attached to the flag.
            if arg.len() > flag.len() {
                include_flags.push((*flag).into());
                include_flags.push(arg[flag.len()..].into());
            } else if i + 1 < args.len() {
                include_flags.push((*flag).into());
                include_flags.push(args[i + 1].into());
                i += 1;
            }
        }
        // A forced header and an undefinition decide macros exactly as `-D`
        // does, and `#include HDR` may take its name from either. Their
        // values are consumed here so a header is never read as the source.
        else if let Some((flag, attached)) = forced_header_flag(arg) {
            if attached.is_none() {
                i += 1;
            }
            if let Some(name) = attached.or(args.get(i).copied()) {
                include_flags.push(flag.into());
                include_flags.push(name.into());
            }
        }
        // Handle language standard
        else if arg.starts_with("-std=") {
            std_flag = Some(arg);
        }
        // Handle preprocessor definitions
        // Order matters between the two: the last one wins.
        else if arg.starts_with("-D") || arg.starts_with("-U") {
            if arg.len() > 2 {
                define_flags.push(arg.into());
            } else if i + 1 < args.len() {
                define_flags.push(format!("{arg}{}", args[i + 1]).into());
                i += 1;
            }
        }
        // Find input file
        else if !arg.starts_with("-") && arg.contains(".") {
            source = Some(arg);
        }
        // Skip a file that is neither read as source nor searched for
        else if ["-o", "-MF", "-MQ", "-MT", "-include-pch"].contains(&arg) && i + 1 < args.len() {
            i += 1; // Skip the argument too
        }

        i += 1;
    }

    let Some(source) = source else {
        return Err(DepsError::ParseError(
            "Could not identify input file".to_string(),
        ));
    };
    Ok(Compile {
        compiler,
        include_flags,
        std_flag,
        define_flags,
        source,
    })
}

/// `create_deps_command` for a command already split into its words.
pub fn create_deps_command_of(args: &[String], config: &DepsConfig) -> Result<Command, DepsError> {
    let compile = read_compile(args)?;
    let mut cmd = Command::new(compile.compiler);
    cmd.args(compile.include_flags.iter().map(|f| f.as_ref()));
    cmd.args(compile.std_flag);
    cmd.args(compile.define_flags.iter().map(|f| f.as_ref()));

    // Add dependency generation flags
    if config.include_system_headers {
        cmd.arg("-M");
    } else {
        cmd.arg("-MM");
    }
    // A quoted header another edge has yet to write is listed by its bare
    // spelling and the run goes on; without this it stops there, and a
    // computed include after it is never expanded. A run with no header
    // absent lists the same files either way. The caller drops what is not
    // on disk. nvcc refuses the flag and the whole run with it.
    if !file_name(compile.compiler).contains("nvcc") {
        cmd.arg("-MG");
    }
    cmd.arg("-MF").arg(&config.output_path);
    cmd.arg(compile.source);

    Ok(cmd)
}

/// Spawn a process that will only generate gcc-style dependency information
/// without compiling
pub fn spawn_gcc_generate_depfile(cmdline: &str, config: &DepsConfig) -> Result<(), DepsError> {
    let mut cmd = create_deps_command(cmdline, config)?;
    let output = cmd.output()?;

    if !output.status.success() {
        let error_output = String::from_utf8_lossy(&output.stderr).to_string();
        return Err(DepsError::ProcessFailed(
            output.status.code().unwrap_or(-1),
            error_output,
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Helper function to get command as a string for testing
    fn cmd_to_string(cmd: &Command) -> String {
        let program = cmd.get_program().to_string_lossy();
        let args: Vec<String> = cmd
            .get_args()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect();
        format!("{} {}", program, args.join(" "))
    }

    struct TestCase {
        name: &'static str,
        input: &'static str,
        config: DepsConfig,
        expected: Result<&'static str, DepsError>,
    }

    #[test]
    fn test_create_deps_command() {
        let test_cases = vec![
            TestCase {
                name: "basic command",
                input: "g++ -Iinclude -I. -Wall -O2 -std=c++14 -DDEBUG -o output.o -c src/main.cpp",
                config: DepsConfig::default(),
                expected: Ok("g++ -Iinclude -I. -std=c++14 -DDEBUG -MM -MG -MF deps.d src/main.cpp"),
            },
            TestCase {
                name: "quote and after dirs are forwarded, attached and separate",
                input: "gcc -iquote . -iquote/src/include -idirafter /sys -I. -c cpu.c",
                config: DepsConfig::default(),
                expected: Ok("gcc -iquote . -iquote /src/include -idirafter /sys -I. -MM -MG -MF deps.d cpu.c"),
            },
            TestCase {
                name: "spaces in include paths",
                input: "g++ -I include -I . -I /usr/include -std=c++14 -c main.cpp",
                config: DepsConfig::default(),
                expected: Ok("g++ -Iinclude -I. -I/usr/include -std=c++14 -MM -MG -MF deps.d main.cpp"),
            },
            TestCase {
                name: "unsupported compiler",
                input: "rustc -c file.rs",
                config: DepsConfig::default(),
                expected: Err(DepsError::UnsupportedCompiler("rustc".to_string())),
            },
            TestCase {
                name: "include system headers",
                input: "g++ -isystem /usr/include/boost -c file.cpp",
                config: DepsConfig {
                    output_path: PathBuf::from("system.d"),
                    include_system_headers: true,
                },
                expected: Ok("g++ -isystem /usr/include/boost -M -MG -MF system.d file.cpp"),
            },
            TestCase {
                name: "forced headers and undefinitions, after the source too",
                input: "gcc -DA -U B -UA -DA=2 -c a.c -imacros m.h -MT x.y -include cfg.h",
                config: DepsConfig::default(),
                expected: Ok("gcc -imacros m.h -include cfg.h -DA -UB -UA -DA=2 -MM -MG -MF deps.d a.c"),
            },
            TestCase {
                name: "attached forced headers, and a flag with no name",
                input: "clang -includecfg.h -c a.c -imacrosm.h -include-pch p.pch -include",
                config: DepsConfig::default(),
                expected: Ok("clang -include cfg.h -imacros m.h -MM -MG -MF deps.d a.c"),
            },
            TestCase {
                name: "CMake's precompiled header for clang",
                input: "clang++ -Xclang -include-pch -Xclang p.hxx.pch -Xclang -include -Xclang p.hxx -c a.cc",
                config: DepsConfig::default(),
                expected: Ok("clang++ -include p.hxx -MM -MG -MF deps.d a.cc"),
            },
            TestCase {
                name: "MQ MF flags removal",
                input: "g++ -c file.cpp -MQ file.o -MF file.d",
                config: DepsConfig::default(),
                expected: Ok("g++ -MM -MG -MF deps.d file.cpp"),
            },
            TestCase {
                name: "real world example",
                input: "g++ -Ihello.p -I. -I.. -I/nix/store/b2zcd1z08y0bgiiradpk34g03ny5765y-boost-1.87.0-dev/include -fdiagnostics-color=always -D_GLIBCXX_ASSERTIONS=1 -D_FILE_OFFSET_BITS=64 -Wall -Winvalid-pch -std=c++14 -O0 -g -DBOOST_ALL_NO_LIB -MD -MQ hello.p/main.cpp.o -MF hello.p/main.cpp.o.d -o hello.p/main.cpp.o -c ../main.cpp",
                config: DepsConfig::default(),
                expected: Ok("g++ -Ihello.p -I. -I.. -I/nix/store/b2zcd1z08y0bgiiradpk34g03ny5765y-boost-1.87.0-dev/include -std=c++14 -D_GLIBCXX_ASSERTIONS=1 -D_FILE_OFFSET_BITS=64 -DBOOST_ALL_NO_LIB -MM -MG -MF deps.d ../main.cpp"),
            },
            TestCase {
                name: "escaped quotes and spaces",
                input: "g++ -I\"path with spaces\" -D\"MACRO=\\\"value with spaces\\\"\" -c file.cpp",
                config: DepsConfig::default(),
                expected: Ok("g++ -Ipath with spaces -DMACRO=\"value with spaces\" -MM -MG -MF deps.d file.cpp"),
            },
        ];

        for tc in test_cases {
            println!("Testing: {}", tc.name);

            let result = create_deps_command(tc.input, &tc.config);

            match (&tc.expected, &result) {
                (Ok(expected_cmd), Ok(cmd)) => {
                    let cmd_str = cmd_to_string(cmd);
                    assert_eq!(cmd_str, *expected_cmd, "Test '{}' failed", tc.name);
                }
                (Ok(_), Err(err)) => {
                    panic!(
                        "Test '{}' failed: expected success, got error: {}",
                        tc.name, err
                    );
                }
                (Err(_), Ok(cmd)) => {
                    panic!(
                        "Test '{}' failed: expected error, but got success: {}",
                        tc.name,
                        cmd_to_string(cmd)
                    );
                }
                (Err(expected_err), Err(err)) => {
                    let expected_str = expected_err.to_string();
                    let actual_str = err.to_string();
                    assert_eq!(
                        actual_str, expected_str,
                        "Test '{}' failed: error mismatch",
                        tc.name
                    );
                }
            }
        }
    }

    // `cmd_to_string` joins arguments with spaces, so it cannot tell
    // `-isystem dir` from `-isystem<dir>`. nvcc only accepts the former, so
    // check the actual argument vector.
    #[test]
    fn test_system_include_dirs_are_separate_arguments() {
        let config = DepsConfig::default();

        for cmdline in [
            "nvcc -isystem /usr/include/boost -c file.cu",
            "nvcc -isystem/usr/include/boost -c file.cu",
            "/opt/cuda/bin/nvcc -isystem /usr/include/boost -c file.cu",
        ] {
            let cmd = create_deps_command(cmdline, &config).unwrap();
            let args: Vec<_> = cmd
                .get_args()
                .map(|arg| arg.to_string_lossy().to_string())
                .collect();
            assert_eq!(
                args,
                [
                    "-isystem",
                    "/usr/include/boost",
                    "-MM",
                    "-MF",
                    "deps.d",
                    "file.cu"
                ],
                "unexpected arguments for '{cmdline}'"
            );
        }
    }
}
