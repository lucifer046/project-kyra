//! The speech spike carries an application manifest with an <msix> element, so that once the
//! development identity package is registered (packaging/windows/dev-identity), Windows runs
//! it with package identity. Without the registration it runs unpackaged, which is the other
//! half of what the spike measures.

fn main() {
    let manifest = "../../packaging/windows/dev-identity/kayra-speech-spike.exe.manifest";
    println!("cargo:rerun-if-changed={manifest}");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest::embed_manifest_file(manifest).expect("embed the spike manifest");
    }
}
