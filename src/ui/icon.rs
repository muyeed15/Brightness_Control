//! Embedded application icon loader.

const APP_ICON_ICO: &[u8] = include_bytes!("../../resources/Brightness Control.ico");

/// Decodes the embedded `.ico` asset into `egui::IconData` for the window viewport.
pub fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(APP_ICON_ICO, image::ImageFormat::Ico).ok()?;
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();

    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ico_decodes_to_valid_rgba_icon() {
        let icon = load_app_icon().expect("embedded .ico should decode cleanly");
        assert!(icon.width >= 32 && icon.height >= 32);
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }
}
