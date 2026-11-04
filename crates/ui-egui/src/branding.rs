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
        Some(branding) => Cow::Owned(text.replace("DeckCraft", branding.name)),
        None => Cow::Borrowed(text),
    }
}

impl crate::SlideApp {
    pub fn display_name(&self) -> &'static str {
        self.services.branding.map_or("DeckCraft", |brand| brand.name)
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

pub(crate) fn paint_logo(ui: &egui::Ui, rect: egui::Rect, branding: Option<Branding>) {
    if let Some(branding) = branding {
        if let Some(texture) = branding.texture(ui.ctx()) {
            ui.painter().image(texture.id(), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
    } else {
        crate::dialogs::paint_logo(ui.painter(), rect);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::{Services, SlideApp};
    use egui_kittest::{Harness, kittest::Queryable};

    const BRAND: Branding = Branding { name: "Deckune", icon_png: b"invalid PNG", attribution: "Powered by DeckCraft" };

    #[test]
    fn host_identity_preserves_upstream_defaults_and_document_titles() {
        let mut app = SlideApp::new(deckcraft_engine::Session::new(), Services::default());
        assert_eq!(app.display_name(), "DeckCraft");
        assert_eq!(app.window_title(), "DeckCraft");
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
        let mut app = SlideApp::new(deckcraft_engine::Session::new(), Services { branding: Some(branding), ..Default::default() });
        app.dialog = Some(crate::dialogs::Dialog::new("about"));
        let mut harness = Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        harness.run_steps(4);
        harness.get_by_label("About Deckune");
        harness.get_by_label(BRAND.attribution);
        harness.get_by_label("Contributors").click();
        harness.run_steps(3);
        assert_eq!(harness.state().dialog.as_ref().unwrap().fields.get("tab").map(String::as_str), Some("contributors"));
        harness.get_by_label("Models").click();
        harness.run_steps(3);
        assert_eq!(harness.state().dialog.as_ref().unwrap().fields.get("tab").map(String::as_str), Some("models"));
        harness.get_by_label("About").click();
        harness.run_steps(3);
        harness.get_by_label(BRAND.attribution);
        // Optional local visual verification without committing a screenshot or requiring a GPU in CI.
        if let Some(path) = std::env::var_os("DECKCRAFT_BRANDING_SCREENSHOT") {
            harness.render().unwrap().save(path).unwrap();
        }
    }
}
