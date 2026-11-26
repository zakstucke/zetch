// AUTOFILE
// Key: rust.channel-build-script
// Generated file. Update through the repository template.
use rustc_version::{Channel, version_meta};

fn main() {
    // Release channel flags:
    // https://stackoverflow.com/questions/61417452/how-to-get-a-feature-requirement-tag-in-the-documentation-generated-by-cargo-do
    println!("cargo::rustc-check-cfg=cfg(CHANNEL_STABLE, values(none()))");
    println!("cargo::rustc-check-cfg=cfg(CHANNEL_BETA, values(none()))");
    println!("cargo::rustc-check-cfg=cfg(CHANNEL_NIGHTLY, values(none()))");
    println!("cargo::rustc-check-cfg=cfg(CHANNEL_DEV, values(none()))");
    println!(
        "cargo:rustc-cfg={}",
        match version_meta().unwrap().channel {
            Channel::Stable => "CHANNEL_STABLE",
            Channel::Beta => "CHANNEL_BETA",
            Channel::Nightly => "CHANNEL_NIGHTLY",
            Channel::Dev => "CHANNEL_DEV",
        }
    );
}
