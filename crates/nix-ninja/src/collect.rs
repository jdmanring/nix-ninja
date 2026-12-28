//! The output-derivation route's result as one directory, for a caller that
//! wants more than one file: the files of every requested target at their
//! build paths (`--collect`), or what an install command writes to `$out`
//! when run in the build tree as configuring left it, with every built file
//! placed over it (`--install`). One more derivation, run by the task
//! binary, whose `out` the outer derivation hands back.
//!
//! Adapted from tobim/nix-ninja 55f57a0.

use crate::derived::DerivedFile;
use crate::task::{extract_store_paths, task_binary_derivation, Tools};
use anyhow::{anyhow, bail, Context as _, Result};
use harmonia_store_content_address::ContentAddressMethodAlgorithm;
use harmonia_store_derivation::derivation::DerivationOutput;
use harmonia_store_derivation::derived_path::{OutputName, SingleDerivedPath};
use harmonia_store_derivation::placeholder::Placeholder;
use harmonia_store_path::{StoreDir, StorePath};
use nix_builder_rpc_client::BuilderRpcClient;
use nix_ninja_task::derived_file::ENCODED_LIST_SEP;
use std::path::{Component, Path};
use std::str::FromStr;
use std::sync::Arc;

/// How the built files become the output.
pub(crate) enum Collect<'a> {
    /// Copy each file to its build path below `$out`.
    Copy,
    /// Run the command in the build directory with `$out` set.
    Install { command: &'a str },
}

/// Write the collecting derivation and return its store path.
///
/// INSTALL RECREATES THE SOURCE TREE AT ITS ORIGINAL ABSOLUTE PATH, because
/// a generated install script (`cmake_install.cmake`) names files that way.
/// On the output-derivation route nothing is placed in the build directory,
/// so the tree uploaded here is the state configuring left; `files` are
/// placed over it in the sandbox.
pub(crate) fn collect_derivation(
    rpc_client: &Arc<BuilderRpcClient>,
    store_dir: &StoreDir,
    build_dir: &Path,
    system: &str,
    files: &[DerivedFile],
    collect: Collect,
) -> Result<StorePath> {
    let tools = Tools::new(store_dir)?;
    let out = Placeholder::standard_output(&OutputName::from_str("out")?)
        .render()
        .into_os_string()
        .into_string()
        .map_err(|_| anyhow!("the output placeholder is not UTF-8"))?;
    let name = match collect {
        Collect::Copy => "ninja-collect",
        Collect::Install { .. } => "ninja-install",
    };
    let mut drv = task_binary_derivation(name, system, store_dir, &tools)?;

    let build_dir_str = build_dir
        .to_str()
        .context("the build directory is not UTF-8")?;
    drv.args.push(b"--build-dir"[..].into());
    drv.args.push(build_dir_str.as_bytes().to_vec().into());

    let cmdline = match collect {
        Collect::Copy => {
            let mut cmdline = String::from(r#"mkdir -p "$out" && cp -L --parents --"#);
            for file in files {
                if file
                    .build_path
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
                {
                    bail!(
                        "cannot collect {}: it is outside the build directory, and \
                         --collect places each file at its build path below $out",
                        file.build_path.display()
                    );
                }
                let path = file
                    .build_path
                    .to_str()
                    .context("a build path is not UTF-8")?;
                cmdline.push(' ');
                cmdline.push_str(&shell_words::quote(path));
            }
            cmdline.push_str(r#" "$out""#);
            cmdline
        }
        Collect::Install { command } => {
            let source_dir = build_dir
                .parent()
                .ok_or_else(|| anyhow!("{} has no parent", build_dir.display()))?;
            let source = rpc_client
                .add_to_store_nar("source", source_dir)
                .with_context(|| format!("uploading {}", source_dir.display()))?;
            drv.inputs.insert(SingleDerivedPath::Opaque(source.clone()));
            drv.args.push(
                format!("--source={}", store_dir.display(&source))
                    .into_bytes()
                    .into(),
            );
            drv.args
                .push(format!("--materialize={out}").into_bytes().into());
            // The task rewrites the installed files' RPATH after the install
            // (`fix_installed_rpaths`), which runs patchelf.
            drv.inputs
                .insert(SingleDerivedPath::Opaque(tools.patchelf.clone()));
            if let Some(path) = drv.env.get_mut(&b"PATH"[..]) {
                let with = format!(
                    "{}:{}/bin",
                    String::from_utf8_lossy(path),
                    store_dir.display(&tools.patchelf)
                );
                *path = with.into_bytes().into();
            }
            // Without it CMake leaves an installed file as it is where the next
            // one for its place has the same time, and in the store all have.
            drv.env
                .insert(b"CMAKE_INSTALL_ALWAYS"[..].into(), b"1"[..].into());
            command.to_string()
        }
    };

    for store_path in extract_store_paths(store_dir, &cmdline)? {
        drv.inputs.insert(SingleDerivedPath::Opaque(store_path));
    }
    let mut inputs: Vec<String> = Vec::with_capacity(files.len());
    for file in files {
        drv.inputs.insert(file.derived_path.clone());
        inputs.push(file.to_encoded(store_dir));
    }
    inputs.sort();
    inputs.dedup();

    drv.args
        .push(format!("--description={name}").into_bytes().into());
    drv.args.push(cmdline.into_bytes().into());
    drv.env.insert(
        b"NIX_NINJA_INPUTS"[..].into(),
        inputs.join(ENCODED_LIST_SEP).into_bytes().into(),
    );
    drv.env
        .insert(b"NIX_NINJA_OUTPUTS"[..].into(), Vec::new().into());
    drv.env.insert(b"out"[..].into(), out.into_bytes().into());
    drv.outputs.insert(
        "out".parse()?,
        DerivationOutput::CAFloating(ContentAddressMethodAlgorithm::NixArchive(
            harmonia_utils_hash::Algorithm::SHA256,
        )),
    );
    Ok(rpc_client.add_drv_to_store(store_dir, drv)?)
}
