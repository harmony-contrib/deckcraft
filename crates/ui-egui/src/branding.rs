//! Optional identity for applications embedding DeckCraft's presentation UI.

use std::borrow::Cow;

/// Host-owned identity. Contributor/model credits continue to describe the upstream engine.
#[derive(Clone, Copy, Debug)]
pub struct Branding {
    pub name: &'static str,
    pub icon_png: &'static [u8],
    pub attribution: &'static str,
}

pub(crate) fn text<'a>(branding: Option<&Branding>, text: &'a str) -> Cow<'a, str> {
    match branding {
        Some(branding) if text.contains("DeckCraft") => Cow::Owned(text.replace("DeckCraft", branding.name)),
        _ => Cow::Borrowed(text),
    }
}

impl crate::SlideApp {
    pub fn display_name(&self) -> &'static str {
        self.services.branding.map_or(crate::flavor::app_name(), |brand| brand.name)
    }

    /// Document title for the header and the embedding host's native window.
    pub fn window_title(&self) -> String {
        let Some(doc) = self.session.active() else { return self.display_name().into() };
        let mut title = format!("{}{}", doc.title(), if doc.is_dirty() { " — Edited" } else { "" });
        if let Some(branding) = self.services.branding {
            title.push_str(" — ");
            title.push_str(branding.name);
        }
        title
    }
}

impl Branding {
    fn texture(&self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let key = egui::Id::unique(("deckcraft-host-icon", self.icon_png.as_ptr(), self.icon_png.len()));
        ctx.data(|data| data.get_temp::<Option<egui::TextureHandle>>(key)).unwrap_or_else(|| {
            let texture = deckcraft_render::decode_image(self.icon_png).map(|image| {
                let image = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
                crate::textures::upload(ctx, "host-brand", image)
            });
            ctx.data_mut(|data| data.insert_temp(key, texture.clone()));
            texture
        })
    }
}

impl crate::SlideApp {
    /// Draw the configured app mark at the current surface's icon size.
    pub(crate) fn brand_mark(&self, ui: &mut egui::Ui, size: craft::ui::display::PictureSize) {
        #[cfg(feature = "upstream-branding")]
        use craft::ui::contract::Show as _;
        if let Some(brand) = self.services.branding {
            brand.show_icon(
                ui,
                match size {
                    craft::ui::display::PictureSize::Icon => 20.0,
                    _ => 48.0,
                },
            );
        } else {
            #[cfg(feature = "upstream-branding")]
            craft::ui::display::Picture::svg(self.display_name(), crate::branding::MARK).extent(size).show(ui);
        }
    }
}

#[cfg(feature = "upstream-branding")]
pub(crate) const MARK: &[u8] = include_bytes!("../../../assets/app-icon/deckcraft-mark.svg");

impl Branding {
    pub(crate) fn show_icon(self, ui: &mut egui::Ui, side: f32) {
        if let Some(icon) = self.texture(ui.ctx()) {
            ui.add(egui::Image::new(&icon).fit_to_exact_size(egui::Vec2::splat(side)).alt_text(self.name));
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::Services;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    const BRAND: Branding = Branding { name: "Deckune", icon_png: b"invalid PNG", attribution: "Powered by DeckCraft" };

    #[test]
    fn host_identity_preserves_upstream_defaults_and_document_titles() {
        let mut harness = crate::test_harness::harness(deckcraft_engine::Session::new(), Services::default());
        let app = harness.state_mut();
        assert_eq!(app.display_name(), crate::flavor::app_name());
        assert_eq!(app.window_title(), crate::flavor::app_name());
        app.services.branding = Some(BRAND);
        assert_eq!(app.window_title(), "Deckune");
        app.session = deckcraft_engine::Session::with_new();
        let title = app.session.active().unwrap().title();
        assert!(app.window_title().starts_with(&title));
        assert!(app.window_title().ends_with(" — Deckune"));
        assert_eq!(text(None, "About DeckCraft"), "About DeckCraft");
        assert_eq!(text(Some(&BRAND), "About DeckCraft"), "About Deckune");
    }

    #[test]
    fn host_icon_cache_handles_invalid_bytes_and_distinct_icons() {
        let ctx = egui::Context::default();
        assert!(BRAND.texture(&ctx).is_none());
        assert!(BRAND.texture(&ctx).is_none());
        let icon = |pixels| {
            let png = deckcraft_render::Image { width: 1, height: 1, pixels }.to_png();
            Branding { icon_png: Box::leak(png.into_boxed_slice()), ..BRAND }
        };
        let first = icon(vec![255, 0, 0, 255]);
        let second = icon(vec![0, 0, 255, 255]);
        let texture = first.texture(&ctx).unwrap();
        assert_eq!(texture.size(), [1, 1]);
        assert_eq!(texture.id(), first.texture(&ctx).unwrap().id());
        assert_ne!(texture.id(), second.texture(&ctx).unwrap().id());
    }

    #[test]
    fn branded_about_keeps_contributor_tabs() {
        let png = deckcraft_render::Image { width: 1, height: 1, pixels: vec![30, 130, 100, 255] }.to_png();
        let branding = Branding { icon_png: Box::leak(png.into_boxed_slice()), ..BRAND };
        let mut harness = crate::test_harness::harness(deckcraft_engine::Session::new(), Services { branding: Some(branding), ..Default::default() });
        harness.state_mut().run("app.about", serde_json::json!({})).unwrap();
        harness.run_steps(4);
        harness.get_by_role_and_label(Role::Dialog, "About Deckune");
        harness.get_by_label(BRAND.attribution);
        harness.get_by_label("Contributors").click();
        harness.run_steps(3);
        assert_eq!(crate::dialogs::inspect(&harness.ctx)[0]["fields"]["tab"], "contributors");
        harness.get_by_role_and_label(Role::Tab, "Models").click();
        harness.run_steps(3);
        assert_eq!(crate::dialogs::inspect(&harness.ctx)[0]["fields"]["tab"], "models");
        harness.get_by_role_and_label(Role::Tab, "About").click();
        harness.run_steps(3);
        harness.get_by_label(BRAND.attribution);
        // Optional local visual verification without committing a screenshot or requiring a GPU in CI.
        if let Some(path) = std::env::var_os("DECKCRAFT_BRANDING_SCREENSHOT") {
            harness.render().unwrap().save(path).unwrap();
        }
    }
}
