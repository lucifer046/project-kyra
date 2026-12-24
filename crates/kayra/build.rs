//! Embeds kayra.exe's Windows manifest: DPI awareness, UTF-8, long paths.
//!
//! Development builds use packaging/windows/dev-identity/kayra.exe.manifest, which links to the
//! sparse "Kayra.Dev" package (register.ps1). Release packages set KAYRA_PACKAGING=release
//! (packaging/windows/release.ps1) and use packaging/windows/msix/kayra.exe.manifest instead.

fn main() {
    println!("cargo:rerun-if-env-changed=KAYRA_PACKAGING");
    let manifest = if std::env::var("KAYRA_PACKAGING").as_deref() == Ok("release") {
        "../../packaging/windows/msix/kayra.exe.manifest"
    } else {
        "../../packaging/windows/dev-identity/kayra.exe.manifest"
    };
    println!("cargo:rerun-if-changed={manifest}");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest::embed_manifest_file(manifest).expect("embed the Windows manifest");
    }
}
