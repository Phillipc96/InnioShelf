mod metadata;
use super::*;
use reborn_ui::shelf::{Entry, Shelf};
use std::{
    collections::{BTreeMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
};
type Catalog = BTreeMap<String, Entry>;
fn catalog(url: &str, auth: &str) -> Result<Catalog> {
    let get = |p: &str| request(url, p, auth, None);
    let libs = get("/api/libraries")?;
    let mut books = Catalog::new();
    for lib in libs
        .field("libraries")
        .as_array()
        .ok_or("Missing libraries")?
    {
        if lib.field("mediaType") != "book" {
            continue;
        }
        let id = lib
            .field("id")
            .as_str()
            .filter(|s| ident(s))
            .ok_or("Library ID")?;
        for page in 0..1000 {
            let path = format!(
                "/api/libraries/{id}/items?limit=100&page={page}&sort={}&minified=1",
                "media.metadata.title"
            );
            let v = get(&path)?;
            let items = v.field("results").as_array().ok_or("Catalog unavailable")?;
            let before = books.len();
            books.extend(items.iter().filter_map(|it| metadata::book(it, id)));
            if items.len() < 100
                || v.field("total")
                    .as_u64()
                    .is_some_and(|n| n <= (page + 1) * 100)
            {
                break;
            }
            if books.len() == before
                && items
                    .iter()
                    .all(|i| i.field("media").field("numTracks") != 0)
            {
                return Err("Repeated catalog page");
            }
        }
        metadata::collections(id, &mut books, get);
    }
    Ok(books)
}
fn binary(url: &str, auth: &str, path: &str, limit: u64) -> Result<Vec<u8>> {
    if !safe_base(url) || auth.contains(['\r', '\n']) {
        return Err("Invalid server");
    }
    let bytes = route::capture(
        url,
        true,
        format!("{auth}\n").as_bytes(),
        limit,
        |command| {
            command.args([
                "--max-time",
                "90",
                "--max-filesize",
                &limit.to_string(),
                "-H",
                "@-",
                "--url",
                &format!("{url}{path}"),
            ]);
        },
    )?;
    if bytes.is_empty() {
        return Err("Download failed");
    }
    Ok(bytes)
}
fn read_book(dir: &Path, key: &str, access: Option<(String, String)>) -> Result<String> {
    let id = key
        .strip_prefix("abs_book:")
        .filter(|s| ident(s))
        .ok_or("Invalid book")?;
    let file = dir.join(format!("{id}.txt"));
    if let Ok(body) = fs::read_to_string(&file) {
        return Ok(body);
    }
    let (url, auth) = access.ok_or("Connect to Wi-Fi")?;
    let item = request(&url, &format!("/api/items/{id}?expanded=1"), &auth, None)?;
    let ebook = item.field("media").field("ebookFile");
    let ino = ebook
        .field("ino")
        .as_str()
        .filter(|s| ident(s))
        .ok_or("Missing EPUB")?;
    let bytes = binary(
        &url,
        &auth,
        &format!("/api/items/{id}/file/{ino}"),
        32 * 1024 * 1024,
    )?;
    let text = super::epub::parse(&bytes)?;
    reborn_core::atomic_write(&file, text.as_bytes()).map_err(|_| "Cannot save ebook")?;
    Ok(text)
}
#[derive(Default)]
pub(super) struct Browser {
    dir: PathBuf,
    pub(super) access: Option<(String, String)>,
    catalog: Option<mpsc::Receiver<Result<Catalog>>>,
    reader: Option<mpsc::Receiver<(String, bool, Result<String>)>>,
    covers: Option<mpsc::Receiver<()>>,
    tried: HashSet<u64>,
    last_grid: Option<(Screen, usize, String)>,
    changed: Option<Instant>,
}
impl Browser {
    pub(super) fn restore(&mut self, root: &Path, owner: &str, s: &mut Shelf) {
        *self = Self::default();
        *s = Shelf::default();
        let mut h = DefaultHasher::new();
        owner.hash(&mut h);
        self.dir = root.join("state").join(format!("abs-{:016x}", h.finish()));
        s.owner = owner.into();
        s.settings = fs::read(self.dir.join("settings.json"))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        s.books = fs::read(self.dir.join("catalog.json"))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        for k in s.books.keys() {
            if let Some(id) = k.strip_prefix("abs_book:").filter(|s| ident(s)) {
                if self.dir.join(format!("{id}.txt")).is_file() {
                    s.saved.insert(k.clone());
                }
            }
        }
    }
    pub(super) fn refresh(&mut self, url: String, auth: String) {
        self.access = Some((url.clone(), auth.clone()));
        self.tried.clear();
        self.last_grid = None;
        let (tx, rx) = mpsc::channel();
        self.catalog = Some(rx);
        let dir = self.dir.clone();
        std::thread::spawn(move || {
            let r = catalog(&url, &auth);
            if let Ok(books) = &r {
                if let Ok(bytes) = serde_json::to_vec(books) {
                    let _ = reborn_core::atomic_write(&dir.join("catalog.json"), &bytes);
                }
            }
            let _ = tx.send(r);
        });
    }
    pub(super) fn tick(
        &mut self,
        root: &Path,
        ui: &mut Ui,
        m: &mut AppModel,
        dirty: &mut DirtyState,
        online: bool,
    ) {
        let connected = online && self.access.is_some();
        if ui.shelf.connected != connected {
            ui.shelf.connected = connected;
            ui.shelf.invalidate();
            dirty.mark_render();
        }
        if ui.shelf.changed {
            ui.shelf.changed = false;
            self.changed = Some(Instant::now());
            self.last_grid = None;
            dirty.mark_render();
        }
        if self
            .changed
            .is_some_and(|t| m.screen != Screen::AbsReader || t.elapsed().as_millis() > 500)
        {
            self.changed = None;
            if let Ok(bytes) = serde_json::to_vec(&ui.shelf.settings) {
                if reborn_core::atomic_write(&self.dir.join("settings.json"), &bytes).is_err() {
                    ui.flash("Cannot save view or bookmark");
                }
            }
        }
        if let Some(r) = self.catalog.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.catalog = None;
            match r {
                Ok(books) => {
                    ui.shelf.install_catalog(books);
                    self.last_grid = None;
                }
                Err(e) => ui.flash(e),
            }
            dirty.mark_render();
        }
        if let Some((key, open, r)) = self.reader.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.reader = None;
            match r {
                Ok(text) => {
                    ui.shelf.invalidate();
                    ui.shelf.saved.insert(key.clone());
                    if open && m.screen == Screen::AbsDetail && m.navigation.filter == key {
                        ui.shelf.open(key, text);
                        Ui::open_reader(m);
                    } else {
                        ui.flash("Ebook downloaded");
                    }
                }
                Err(e) => ui.flash(e),
            }
            dirty.mark_render();
        }
        if let Some((key, open)) = ui.shelf.request.take() {
            if self.reader.is_some() {
                ui.flash("Opening ebook…");
            } else {
                let (tx, rx) = mpsc::channel();
                self.reader = Some(rx);
                let dir = self.dir.clone();
                let access = if online { self.access.clone() } else { None };
                ui.flash("Opening ebook…");
                std::thread::spawn(move || {
                    let r = read_book(&dir, &key, access);
                    let _ = tx.send((key, open, r));
                });
            }
        }
        if self.covers.as_ref().is_some_and(|rx| rx.try_recv().is_ok()) {
            self.covers = None;
            self.last_grid = None;
            dirty.mark_render();
        }
        if !ui.shelf.view(m).grid {
            self.last_grid = None;
            return;
        }
        let state = (
            m.screen,
            m.navigation.focus / 6,
            m.navigation.filter.clone(),
        );
        if self.covers.is_some() || self.last_grid.as_ref() == Some(&state) {
            return;
        }
        self.last_grid = Some(state);
        let cache = root.join("cache");
        let jobs: Vec<_> = ui
            .shelf
            .covers(ui, m)
            .into_iter()
            .filter_map(|(k, row)| {
                let id = row.key.strip_prefix("abs_book:")?.to_owned();
                let file = reborn_platform::radio::logo_file(&cache, k);
                (online && ident(&id) && !file.exists() && self.tried.insert(k))
                    .then_some((id, file))
            })
            .collect();
        if jobs.is_empty() {
            return;
        }
        let Some((url, auth)) = self.access.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.covers = Some(rx);
        std::thread::spawn(move || {
            for (id, file) in jobs {
                if let Ok(bytes) = binary(
                    &url,
                    &auth,
                    &format!("/api/items/{id}/cover?width=180&format=jpeg"),
                    1024 * 1024,
                ) {
                    let _ = reborn_core::atomic_write(&file, &bytes);
                }
            }
            let _ = tx.send(());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "isolated fixture"]
    fn fixture_round_trip_epub() {
        let url = "https://localhost:9443".to_string();
        let auth = "Authorization: Bearer demo-access".to_string();
        let b = catalog(&url, &auth).unwrap();
        assert_eq!(b.len(), 2);
        assert!(b["abs_book:epub"].epub && !b["abs_book:epub"].audio);
        let dir = Path::new("/tmp/reader-test");
        let body = read_book(dir, "abs_book:epub", Some((url, auth))).unwrap();
        assert_eq!(body.trim(), "First chapter.\n\nSecond chapter.");
        assert_eq!(read_book(dir, "abs_book:epub", None).unwrap(), body);
    }
}
