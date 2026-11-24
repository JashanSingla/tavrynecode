//! Extension catalogue and installation, owned by the application core.
//!
//! Marketplace and archive work runs on worker threads and reports back over a
//! channel. The UI only renders the state and sends intents.

use std::path::{Path, PathBuf};

use crossbeam_channel::{Receiver, Sender, unbounded};
use tavryne_ext::{
    Item, Marketplace, NativeExt, Sort,
    zip::{self, Limits},
};

/// A detail page fetched for one extension.
#[derive(Clone, Debug, Default)]
pub struct ExtensionDetail {
    pub id: String,
    pub title: String,
    pub body: String,
    /// The catalogue row this page was opened from, when it came from search.
    pub item: Option<Item>,
}

/// One asynchronous extension result.
enum ExtEvent {
    Search(Result<(Vec<Item>, usize), String>),
    Detail(Result<(Box<Item>, String), String>),
    Install(Result<String, String>),
}

/// Runtime state for the Extensions view.
pub struct ExtensionsState {
    pub installed: Vec<NativeExt>,
    pub results: Vec<Item>,
    pub total: usize,
    pub query: String,
    pub sort: Sort,
    pub category: Option<String>,
    pub page: usize,
    pub searching: bool,
    pub installing: Option<String>,
    pub detail: Option<ExtensionDetail>,
    pub detail_loading: bool,
    pub error: Option<String>,
    sender: Sender<ExtEvent>,
    receiver: Receiver<ExtEvent>,
}

impl Default for ExtensionsState {
    fn default() -> Self {
        let (sender, receiver) = unbounded();
        Self {
            installed: Vec::new(),
            results: Vec::new(),
            total: 0,
            query: String::new(),
            sort: Sort::default(),
            category: None,
            page: 1,
            searching: false,
            installing: None,
            detail: None,
            detail_loading: false,
            error: None,
            sender,
            receiver,
        }
    }
}

impl ExtensionsState {
    pub fn page_count(&self) -> usize {
        self.total.div_ceil(tavryne_ext::PAGE_SIZE).max(1)
    }
}

/// Folder installed extensions live in.
pub fn extensions_dir() -> PathBuf {
    tavryne_ext::default_extensions_dir()
}

impl crate::Application {
    /// Load the installed extensions once.
    pub fn init_extensions(&mut self) {
        if !self.extensions.installed.is_empty() {
            return;
        }
        self.refresh_installed_extensions();
    }

    pub fn extensions(&self) -> &ExtensionsState {
        &self.extensions
    }

    /// Re-read installed manifests from disk.
    pub fn refresh_installed_extensions(&mut self) {
        self.extensions.installed = tavryne_ext::native::installed(&extensions_dir());
    }

    /// Start a Marketplace search on a worker thread.
    pub fn extension_search(
        &mut self,
        query: String,
        sort: Sort,
        category: Option<String>,
        page: usize,
    ) {
        self.extensions.query = query.clone();
        self.extensions.sort = sort;
        self.extensions.category = category.clone();
        self.extensions.page = page.max(1);
        self.extensions.searching = true;
        self.extensions.error = None;
        let sender = self.extensions.sender.clone();
        let page = self.extensions.page;
        std::thread::Builder::new()
            .name("tavryne-ext-search".into())
            .spawn(move || {
                let result = Marketplace::new()
                    .search_page(&query, sort, category.as_deref(), page)
                    .map_err(|error| error.to_string());
                let _ = sender.send(ExtEvent::Search(result));
            })
            .ok();
    }

    /// Fetch the README for one item.
    pub fn extension_detail(&mut self, item: Item) {
        self.extensions.detail_loading = true;
        self.extensions.error = None;
        let sender = self.extensions.sender.clone();
        std::thread::Builder::new()
            .name("tavryne-ext-detail".into())
            .spawn(move || {
                let result = Marketplace::new()
                    .detail(&item)
                    .map(|body| (Box::new(item.clone()), body))
                    .map_err(|error| error.to_string());
                let _ = sender.send(ExtEvent::Detail(result));
            })
            .ok();
    }

    /// Download and unpack one extension.
    pub fn extension_install(&mut self, item: Item) {
        let id = item.id();
        self.extensions.installing = Some(id.clone());
        self.extensions.error = None;
        let sender = self.extensions.sender.clone();
        std::thread::Builder::new()
            .name("tavryne-ext-install".into())
            .spawn(move || {
                let result = install_item(&item).map_err(|error| error.to_string());
                let _ = sender.send(ExtEvent::Install(result));
            })
            .ok();
    }

    /// Close the README window.
    pub fn extension_close_detail(&mut self) {
        self.extensions.detail = None;
        self.extensions.detail_loading = false;
    }

    /// Remove an installed extension.
    pub fn extension_uninstall(&mut self, id: &str) {
        match tavryne_ext::native::remove(&extensions_dir(), id) {
            Ok(()) => {
                self.refresh_installed_extensions();
                self.extensions.error = None;
            }
            Err(error) => self.extensions.error = Some(error.to_string()),
        }
    }

    /// Drain asynchronous extension results.
    pub fn pump_extensions(&mut self) -> bool {
        let mut changed = false;
        for _ in 0..32 {
            let Ok(event) = self.extensions.receiver.try_recv() else {
                break;
            };
            changed = true;
            match event {
                ExtEvent::Search(Ok((items, total))) => {
                    self.extensions.results = items;
                    self.extensions.total = total;
                    self.extensions.searching = false;
                }
                ExtEvent::Search(Err(error)) => {
                    self.extensions.searching = false;
                    self.extensions.error = Some(error);
                }
                ExtEvent::Detail(Ok((item, body))) => {
                    self.extensions.detail = Some(ExtensionDetail {
                        id: item.id(),
                        title: item.display.clone(),
                        body,
                        item: Some(*item),
                    });
                    self.extensions.detail_loading = false;
                }
                ExtEvent::Detail(Err(error)) => {
                    self.extensions.detail_loading = false;
                    self.extensions.error = Some(error);
                }
                ExtEvent::Install(Ok(id)) => {
                    self.extensions.installing = None;
                    self.refresh_installed_extensions();
                    let _ = id;
                }
                ExtEvent::Install(Err(error)) => {
                    self.extensions.installing = None;
                    self.extensions.error = Some(error);
                }
            }
        }
        changed
    }
}

fn install_item(item: &Item) -> tavryne_ext::Result<String> {
    let id = item.id();
    let root = extensions_dir();
    std::fs::create_dir_all(&root).map_err(|error| tavryne_ext::Error::write(&root, error))?;
    let version = item.version.trim();
    let folder = tavryne_ext::market::folder_name(&item.publisher, &item.name, version)
        .ok_or_else(|| tavryne_ext::Error::InvalidName(id.clone()))?;
    let bytes = Marketplace::new().download(item)?;

    let partial = root.join(format!(".install-{}-{}", std::process::id(), folder));
    let _ = std::fs::remove_dir_all(&partial);
    let limits = Limits::new(Limits::GIB, Limits::GIB);
    zip::extract_to(&bytes, &partial, limits)?;

    let source = if partial.join("extension").is_dir() {
        partial.join("extension")
    } else {
        partial.clone()
    };
    let target = root.join(&folder);
    if target.exists() {
        std::fs::remove_dir_all(&target)
            .map_err(|error| tavryne_ext::Error::write(&target, error))?;
    }
    let result = std::fs::rename(&source, &target)
        .map_err(|error| tavryne_ext::Error::write(&target, error));
    let _ = std::fs::remove_dir_all(&partial);
    result?;
    if tavryne_ext::native::load(&root, &id).is_none() {
        return Err(tavryne_ext::Error::Manifest(format!(
            "`{id}` has no readable package.json or extension.json"
        )));
    }
    Ok(id)
}

/// Whether `path` is a VSIX package.
pub fn is_vsix(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("vsix"))
}
