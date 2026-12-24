//! Embeds kayra.exe's Windows manifest from packaging/windows/dev-identity/kayra.exe.manifest:
//! DPI awareness, UTF-8, long paths, and the link to the development identity package.

fn main() {
    let manifest = "../../packaging/windows/dev-identity/kayra.exe.manifest";
    println!("cargo:rerun-if-changed={manifest}");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest::embed_manifest_file(manifest).expect("embed the Windows manifest");
    }
}
