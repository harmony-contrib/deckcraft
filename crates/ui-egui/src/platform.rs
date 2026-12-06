//! Entry-point choices are handed to the window together so construction installs a single host and runtime.

/// Everything an entry point chooses for its platform, handed to the app in one value.
pub struct Platform {
    /// The runtime installation specification.
    pub install: craft::ui::runtime::InstallSpec,
    /// The app host services.
    pub host: craft::host::Host,
    /// The settings store location.
    pub settings: craft::settings::Location,
    /// The operating system file intake.
    pub intake: Option<craft::platform::open::FileIntake>,
    /// The platform audio output.
    pub audio_out: Option<Box<dyn deckcraft_media::AudioOut>>,
    /// The automation control channel.
    pub control: Option<craft::automation::control::ControlChannel>,
    /// The platform window frame policy.
    pub frame: craft::window::policy::Frame,
    /// The entry point exit work, run once.
    pub at_exit: Option<Box<dyn FnOnce()>>,
}

impl crate::SlideApp {
    /// Installs the native embedded editor, including IME, local file I/O and settings in the
    /// host's private directory. Forward the eframe input, logic and UI passes, and call
    /// [`Self::leave`] on exit to flush settings.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_embedded(ctx: &egui::Context, directory: &std::path::Path, mut services: crate::Services) -> Result<Self, crate::AppError> {
        use std::sync::Arc;
        let name = services.branding.map_or(crate::flavor::app_name(), |b| b.name);
        let mut host = craft::host::Host::builder(craft::host::AppInfo { id: "deckcraft", name, version: crate::flavor::version() })
            .files(Arc::new(crate::confined_files::ConfinedFiles::embedded(&mut services)))
            .i18n(crate::i18n::host_i18n());
        if let Some(brand) = services.branding {
            host = host.icon_png(brand.icon_png);
        }
        let platform = Platform {
            install: craft::ui::runtime::InstallSpec::new(Default::default(), Arc::new(craft::window::system::SystemWindows)).app_id("deckcraft"),
            host: host.build(),
            settings: craft::settings::Location::Dir(directory.into()),
            intake: None,
            audio_out: None,
            control: None,
            frame: craft::window::policy::Frame::Native,
            at_exit: None,
        };
        Self::new_with_services(ctx, platform, services)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use crate::{Services, SlideApp, theme::Brightness};

    #[test]
    fn embedded_host_uses_its_file_callbacks_and_restores_its_preferences() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let dir = std::env::temp_dir().join(format!("deckcraft-embed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Embedded.deckcraft");
        let picked = path.clone();
        let read = Arc::new(AtomicBool::new(false));
        let write = Arc::new(AtomicBool::new(false));
        let (r, w) = (read.clone(), write.clone());
        let services = Services {
            initial_brightness: Some(Brightness::Dark),
            pick_save: Some(Box::new(move |_| Some(picked.to_string_lossy().into_owned()))),
            read: Some(Box::new(move |p| {
                r.store(true, Ordering::Relaxed);
                std::fs::read(p).map_err(|e| e.to_string())
            })),
            write: Some(Box::new(move |p, bytes| {
                w.store(true, Ordering::Relaxed);
                std::fs::write(p, bytes).map_err(|e| e.to_string())
            })),
            ..Default::default()
        };
        let mut app = SlideApp::new_embedded(&egui::Context::default(), &dir, services).unwrap();
        assert_eq!(app.ui.brightness, Brightness::Dark);
        app.session.execute("file.new", &serde_json::json!({})).unwrap();
        app.save_as_dialog("deckcraft");
        assert!(write.load(Ordering::Relaxed));
        app.session.execute("file.close", &serde_json::json!({})).unwrap();
        app.open_path(path.to_str().unwrap()).unwrap();
        assert!(read.load(Ordering::Relaxed));
        app.ui.brightness = Brightness::Light;
        app.flush_settings().unwrap();
        let services = Services { initial_brightness: Some(Brightness::Dark), ..Default::default() };
        let reopened = SlideApp::new_embedded(&egui::Context::default(), &dir, services).unwrap();
        assert_eq!(reopened.ui.brightness, Brightness::Light);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
