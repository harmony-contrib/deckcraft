/// A chosen path, cancellation, or a host picker error.
pub type SaveDialogAnswer = Result<Option<String>, String>;
/// Starts a host picker and returns immediately. The window polls its answer in the logic pass.
pub type SaveDialogFn = Box<dyn FnMut(&str) -> std::sync::mpsc::Receiver<SaveDialogAnswer>>;

/// Reads a host path. Background open jobs can call this from a worker thread.
pub type ReadFn = Box<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;
/// Writes to a host path. The embedded file service serializes calls to the writer.
pub type WriteFn = Box<dyn FnMut(&str, &[u8]) -> Result<(), String> + Send>;
/// A synchronous host path picker.
pub type PickFn = Box<dyn FnMut(&str) -> Option<String>>;

/// Optional services supplied by an embedding application.
#[derive(Default)]
pub struct Services {
    /// Identity shown in this window.
    pub branding: Option<crate::Branding>,
    /// Appearance on first launch. Saved or migrated preferences take precedence.
    pub initial_brightness: Option<crate::Brightness>,
    /// Native save picker, preferred over the platform file picker when supplied.
    pub save_dialog: Option<SaveDialogFn>,
    /// Synchronous save picker used when the asynchronous picker is absent.
    pub pick_save: Option<PickFn>,
    /// Native path reader installed by [`crate::SlideApp::new_embedded`].
    pub read: Option<ReadFn>,
    /// Native path writer installed by [`crate::SlideApp::new_embedded`].
    pub write: Option<WriteFn>,
    /// Presenter popup link; absent on native hosts.
    pub presenter: Option<Box<dyn craft::web_host::link::WindowLink>>,
}

impl Services {
    pub(crate) fn has_save_picker(&self) -> bool {
        self.save_dialog.is_some() || self.pick_save.is_some()
    }
}
