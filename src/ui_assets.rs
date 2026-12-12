use crate::data::load_color_image_from_path;
use eframe::egui::{self, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::Path;

#[derive(Default)]
pub struct UiAssets {
    pub teyvat_crest: Option<TextureHandle>,
    pub teyvat_all_icon: Option<TextureHandle>,
    pub guest_avatar: Option<TextureHandle>,
    pub pop_bg_texture: Option<TextureHandle>,
    pub region_icons: HashMap<i64, TextureHandle>,
}

fn load_tex(ctx: &egui::Context, path: &Path, name: &str) -> Option<TextureHandle> {
    if !path.is_file() {
        return None;
    }
    let ci = load_color_image_from_path(path)?;
    Some(ctx.load_texture(name, ci, TextureOptions::LINEAR))
}

impl UiAssets {
    pub fn load(ctx: &egui::Context, base_dir: &Path) -> Self {
        let ui_dir = base_dir.join("icons_data").join("ui");
        if !ui_dir.is_dir() {
            return Self::default();
        }

        let teyvat_crest = load_tex(
            ctx,
            &ui_dir.join("teyvat_header_crest.png"),
            "ui_teyvat_crest",
        );
        let teyvat_all_icon = load_tex(
            ctx,
            &ui_dir.join("region_teyvat.png"),
            "ui_region_teyvat",
        );
        let guest_avatar = load_tex(
            ctx,
            &ui_dir.join("guest_avatar.png"),
            "ui_guest_avatar",
        );
        let pop_bg_texture = load_tex(
            ctx,
            &ui_dir.join("pop_bg_texture.png"),
            "ui_pop_bg_texture",
        );

        let mut region_icons = HashMap::new();
        for (area_id, filename) in [
            (1_i64, "region_mondstadt.png"),
            (2_i64, "region_liyue.png"),
            (3_i64, "region_inazuma.png"),
            (4_i64, "region_sumeru.png"),
            (8_i64, "region_fontaine.png"),
            (11_i64, "region_natlan.png"),
            (13_i64, "region_nodkrai.png"),
            (16_i64, "region_snezhnaya.png"),
        ] {
            if let Some(tex) = load_tex(
                ctx,
                &ui_dir.join(filename),
                &format!("ui_region_{area_id}"),
            ) {
                region_icons.insert(area_id, tex);
            }
        }

        Self {
            teyvat_crest,
            teyvat_all_icon,
            guest_avatar,
            pop_bg_texture,
            region_icons,
        }
    }

    pub fn region_icon(&self, area_id: i64) -> Option<&TextureHandle> {
        self.region_icons.get(&area_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn ui_assets_default_is_empty() {
        let assets = UiAssets::default();
        assert!(assets.teyvat_crest.is_none());
        assert!(assets.teyvat_all_icon.is_none());
        assert!(assets.guest_avatar.is_none());
        assert!(assets.pop_bg_texture.is_none());
        assert!(assets.region_icons.is_empty());
        assert!(assets.region_icon(1).is_none());
    }

    #[test]
    fn ui_assets_load_missing_dir_returns_empty() {
        let ctx = egui::Context::default();
        let assets = UiAssets::load(&ctx, &PathBuf::from("nonexistent_teyvat_ui_dir"));
        assert!(assets.teyvat_crest.is_none());
        assert!(assets.region_icons.is_empty());
    }

    #[test]
    fn ui_assets_load_from_workspace_base_dir() {
        let ctx = egui::Context::default();
        let base = crate::config::base_dir();
        let assets = UiAssets::load(&ctx, &base);
        if base.join("icons_data").join("ui").is_dir() {
            assert!(assets.teyvat_crest.is_some());
            assert!(assets.teyvat_all_icon.is_some());
            assert!(assets.guest_avatar.is_some());
            assert!(assets.pop_bg_texture.is_some());
            assert!(assets.region_icon(1).is_some());
            assert!(assets.region_icon(2).is_some());
            assert!(assets.region_icon(3).is_some());
            assert!(assets.region_icon(4).is_some());
            assert!(assets.region_icon(8).is_some());
            assert!(assets.region_icon(11).is_some());
            assert!(assets.region_icon(13).is_some());
            assert!(assets.region_icon(16).is_some());
        }
    }
}
