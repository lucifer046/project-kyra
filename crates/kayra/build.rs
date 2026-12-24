//! Embeds the Windows application manifest: per-monitor DPI awareness (so screenshots and
//! window snapping use real pixels), UTF-8 as the active code page, long paths, and the
//! Windows 10/11 compatibility entry.

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, Setting, SupportedOS};
        use embed_manifest::{embed_manifest, new_manifest};
        embed_manifest(
            new_manifest("Kayra.Core")
                .supported_os(SupportedOS::Windows10..=SupportedOS::Windows10)
                .active_code_page(ActiveCodePage::Utf8)
                .dpi_awareness(DpiAwareness::PerMonitorV2)
                .long_path_aware(Setting::Enabled),
        )
        .expect("embed the Windows manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
