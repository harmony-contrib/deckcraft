use craft::ui::dialog::{DialogHost, DialogId};
use craft::ui::patterns::form_dialogs::{AboutInfo, AboutLayout, AboutLink, AboutTab, HostedAbout};
use deckcraft_engine::links;
use serde_json::Value;

use crate::SlideApp;

/// Product information shared by every opening of About.
fn about_info() -> AboutInfo {
    let info = AboutInfo::new(
        crate::flavor::app_name(),
        format!(
            "{}\n{}",
            tl!("Presentations and slide shows, rebuilt from scratch in pure Rust."),
            tl!("An open-source, clean-room project. Not affiliated with Microsoft.")
        ),
        build_version(),
    )
    .community(AboutLink::new(tl!("Join our community on Discord"), links::DISCORD))
    .links([AboutLink::new("getartcraft.com/apps/deckcraft", links::APP_PAGE), AboutLink::new("Source on GitHub", links::GITHUB)])
    .built_with(tl!("MIT OR Apache-2.0 · © 2026 ArtCraft Team and the DeckCraft contributors"));
    #[cfg(feature = "upstream-branding")]
    let info = info.mark(craft::ui::patterns::form_dialogs::AboutImage::svg(crate::flavor::app_name(), crate::branding::MARK));
    info
}

/// "Version X.Y.Z", with the build of [`build_version`].
pub fn version_line() -> String {
    format!("Version {}", build_version())
}

/// "X.Y.Z" plus, for release builds, the short commit and build date. The version comes from
/// `[workspace.package] version` (the single source of truth, `cargo xtask version`); the release
/// workflow sets `DECKCRAFT_BUILD_SHA` / `DECKCRAFT_BUILD_DATE` at build time.
fn build_version() -> String {
    let mut s = crate::flavor::version().to_string();
    let sha = option_env!("DECKCRAFT_BUILD_SHA").map(|s| s.get(..9).unwrap_or(s)).filter(|s| !s.is_empty());
    let date = option_env!("DECKCRAFT_BUILD_DATE").filter(|s| !s.is_empty());
    match (sha, date) {
        (Some(sha), Some(date)) => s.push_str(&format!(" ({sha}, {date})")),
        (Some(x), None) | (None, Some(x)) => s.push_str(&format!(" ({x})")),
        (None, None) => {}
    }
    s
}

/// Opens the product information or the requested credits tab.
pub(crate) fn open(app: &mut SlideApp, _ctx: &egui::Context, host: &mut DialogHost, params: &Value) -> Result<Option<DialogId>, String> {
    let tab = match params.get("tab").and_then(Value::as_str) {
        Some("contributors") => AboutTab::Contributors,
        Some("models") => AboutTab::Models,
        _ => AboutTab::About,
    };
    let branding = app.services.branding;
    let info = branding.map_or_else(about_info, |b| AboutInfo::new(b.name, b.attribution, build_version()));
    let about = HostedAbout::new(info, super::credits::credits()).layout(AboutLayout::Column).tab(tab);
    Ok(Some(match branding {
        Some(brand) => host.open(BrandedAbout { brand, about }),
        None => host.open(about),
    }))
}

/// Opens each activated product or contributor link once, including across passes of a frame.
pub(crate) fn pump(app: &mut SlideApp, _ctx: &egui::Context, host: &mut DialogHost) {
    let url = host
        .get_mut::<HostedAbout>()
        .and_then(HostedAbout::take_link)
        .or_else(|| host.get_mut::<BrandedAbout>().and_then(|dialog| dialog.about.take_link()));
    if let Some(url) = url {
        app.open_url(&url);
    }
}

// HostedAbout accepts SVG marks. A PNG host draws its identity tab and shares the framework's
// contributor tables, tabs, links, automation fields and close handling.
struct BrandedAbout {
    brand: crate::Branding,
    about: HostedAbout,
}

impl craft::ui::dialog::StackDialog for BrandedAbout {
    type Result = ();
    fn id(&self) -> DialogId {
        self.about.id()
    }
    fn key(&self) -> Option<&str> {
        self.about.key()
    }
    fn confirm(&mut self, ctx: &egui::Context) -> Option<()> {
        self.about.confirm(ctx)
    }
    fn json_fields(&self) -> Option<Value> {
        self.about.json_fields()
    }
    fn set_json_field(&mut self, ctx: &egui::Context, field: &str, value: Value) -> Result<(), String> {
        self.about.set_json_field(ctx, field, value)
    }
    fn show(&mut self, ui: &mut egui::Ui, stack: &craft::ui::dialog::DialogStack) -> Option<craft::ui::dialog::DialogResult<()>> {
        use craft::ui::contract::ShowContainer as _;
        use craft::ui::dialog::{Dialog, DialogResult};
        use craft::ui::sections::{DialogRole, FooterButton};
        if self.json_fields().as_ref().and_then(|f| f.get("tab")).and_then(Value::as_str) != Some("about") {
            return self.about.show(ui, stack);
        }
        let title = crate::branding::text(Some(&self.brand), tl!("About DeckCraft"));
        let out =
            Dialog::new(title.into_owned()).close_on_enter(true).buttons([FooterButton::new(tl!("Close"), DialogRole::Accept)]).show(ui, |ui, _| {
                ui.horizontal(|ui| {
                    for (tab, label) in [("about", "About"), ("contributors", "Contributors"), ("models", "Models")] {
                        if ui.selectable_label(tab == "about", tl!(label)).clicked() {
                            let _ = self.set_json_field(ui.ctx(), "tab", Value::from(tab));
                        }
                    }
                });
                ui.vertical_centered(|ui| {
                    self.brand.show_icon(ui, 64.0);
                    ui.heading(self.brand.name);
                    ui.label(version_line());
                    ui.label(self.brand.attribution);
                });
            });
        out.output.closed.map(|_| DialogResult::Ok(()))
    }
}
