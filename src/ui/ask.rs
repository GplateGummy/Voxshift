//! The windows of the system for choosing files.

#[cfg(not(target_os = "macos"))]
pub use rfd::FileDialog as Ask;

/// macOS only opens these from its main thread. The waiting kind takes care of
/// that by itself, so it can be used from our background threads.
#[cfg(target_os = "macos")]
pub struct Ask(rfd::AsyncFileDialog);
#[cfg(target_os = "macos")]
impl Ask {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Ask { Ask(rfd::AsyncFileDialog::new()) }
    pub fn set_title(self, t: impl Into<String>) -> Ask { Ask(self.0.set_title(t)) }
    pub fn set_file_name(self, t: impl Into<String>) -> Ask { Ask(self.0.set_file_name(t)) }
    pub fn add_filter(self, name: impl Into<String>, ends: &[impl ToString]) -> Ask { Ask(self.0.add_filter(name, ends)) }
    pub fn pick_file(self) -> Option<std::path::PathBuf> { pollster::block_on(self.0.pick_file()).map(Into::into) }
    pub fn pick_files(self) -> Option<Vec<std::path::PathBuf>> { pollster::block_on(self.0.pick_files()).map(|l| l.into_iter().map(Into::into).collect()) }
    pub fn pick_folder(self) -> Option<std::path::PathBuf> { pollster::block_on(self.0.pick_folder()).map(Into::into) }
    pub fn save_file(self) -> Option<std::path::PathBuf> { pollster::block_on(self.0.save_file()).map(Into::into) }
}
