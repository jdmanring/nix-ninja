// `DerivedFile` keeps the hash of its path, which neither its equality nor its
// order reads.
#![allow(clippy::mutable_key_type)]

// `eprintln!` in one write.
#[macro_use(eprintln)]
extern crate nix_builder_rpc_client;

mod build;
pub mod cli;
mod collect;
mod configure_state;
pub mod derived;
mod dir_links;
mod discovery_cache;
mod dyndep;
mod found_on_path;
mod install_sources;
pub mod local;
pub(crate) mod local_edge;
pub mod made_inputs;
pub mod narrow;
mod ninja_state;
mod placed_before;
mod relative_from;
mod resolve_cache;
mod subtool;
mod task;
/// Test fixtures embedded as `.rs`, because the driver's flake `src` globs
/// `.rs` alone: a binary fixture beside them is invisible to the nix build.
#[cfg(test)]
pub mod tests {
    pub mod zlib_debug_placeholder;
}
