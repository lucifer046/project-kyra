//! For Windows targets: compiles the Slint UI (ui/app.slint) to Rust with the dark Fluent
//! style, and embeds a DPI-aware manifest. Other targets build a stub binary.

fn main() {
    println!("cargo:rerun-if-changed=ui");
    // Build scripts run on the host; the target is only known from this variable.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("compile the Slint UI");

    use embed_manifest::manifest::{ActiveCodePage, DpiAwareness};
    use embed_manifest::{embed_manifest, new_manifest};
    embed_manifest(
        new_manifest("Kayra.UI")
            .active_code_page(ActiveCodePage::Utf8)
            .dpi_awareness(DpiAwareness::PerMonitorV2),
    )
    .expect("embed the Windows manifest");
}
