//! Audiobookshelf catalog navigation. Category lists and their books reuse
//! the same wheel screens, with distinct settings per section.
use super::*;

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Series {
    pub name: String,
    pub sequence: String,
}

impl Series {
    fn number(&self) -> Option<f64> {
        self.sequence
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
    }

    fn label(&self) -> String {
        if self.sequence.is_empty() {
            self.name.clone()
        } else {
            format!("{} #{}", self.name, self.sequence)
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadState {
    #[default]
    Unstarted,
    Started,
    Finished,
}

impl ReadState {
    fn from_position(position_ms: u64, finished: bool) -> Self {
        if finished {
            Self::Finished
        } else if position_ms > 0 {
            Self::Started
        } else {
            Self::Unstarted
        }
    }
}

pub(crate) fn category(filter: &str) -> &'static str {
    match filter.split(':').next() {
        Some("series") => "series",
        Some("author") => "author",
        Some("narrator") => "narrator",
        Some("collection") => "collection",
        _ => "genre",
    }
}

pub(crate) fn section(m: &AppModel) -> Option<&'static str> {
    if matches!(m.screen, Screen::AbsGenre | Screen::AbsGenres) {
        Some(category(&m.navigation.filter))
    } else {
        group(m.screen)
    }
}

pub(crate) fn category_title(filter: &str) -> &'static str {
    match category(filter) {
        "series" => "Series",
        "author" => "Authors",
        "narrator" => "Narrators",
        "collection" => "Collections",
        _ => "Genres",
    }
}

pub(crate) fn category_name(filter: &str) -> &str {
    // v10 stored genre names directly, without a prefix.
    match filter.split_once(':') {
        Some(("series" | "author" | "narrator" | "collection" | "genre", name)) => name,
        _ => filter,
    }
}

impl Entry {
    pub(crate) fn details(&self) -> String {
        let mut lines = vec![self.title.clone()];
        if !self.author.is_empty() {
            lines.push(format!("By {}", self.author));
        }
        if !self.narrators.is_empty() {
            lines.push(format!("Narrated by {}", self.narrators.join(", ")));
        }
        lines.extend(self.series.iter().map(Series::label));
        if !self.published.is_empty() {
            lines.push(format!("Published {}", self.published));
        }
        if self.seconds > 0 {
            lines.push(format!(
                "{}h {:02}m",
                self.seconds / 3600,
                self.seconds / 60 % 60
            ));
        }
        if !self.genres.is_empty() {
            lines.push(self.genres.join(", "));
        }
        if !self.description.is_empty() {
            lines.push(String::new());
            lines.push(self.description.clone());
        }
        lines.join("\n")
    }

    fn matches(&self, query: &str) -> bool {
        let contains = |s: &str| s.to_lowercase().contains(query);
        contains(&self.title)
            || contains(&self.author)
            || self.authors.iter().any(|s| contains(s))
            || self.narrators.iter().any(|s| contains(s))
            || self.series.iter().any(|s| contains(&s.name))
    }

    fn categories(&self, group: &str, mut add: impl FnMut(&str)) {
        let names = match group {
            "series" => {
                for s in &self.series {
                    add(&s.name);
                }
                return;
            }
            "author" if self.authors.is_empty() => {
                if !self.author.is_empty() {
                    add(&self.author);
                }
                return;
            }
            "author" => &self.authors,
            "narrator" => &self.narrators,
            "collection" => &self.collections,
            _ => &self.genres,
        };
        for name in names {
            add(name);
        }
    }

    fn in_category(&self, group: &str, name: &str) -> bool {
        let mut found = false;
        self.categories(group, |s| found |= s == name);
        found
    }

    fn part_of(&self, series: &str) -> Option<&Series> {
        self.series.iter().find(|s| s.name == series)
    }
}

impl Shelf {
    /// A status change affects filters. Normal progress ticks do not need
    /// another catalog rebuild or settings write.
    pub fn set_progress(&mut self, key: &str, position_ms: u64, finished: bool) {
        let state = ReadState::from_position(position_ms, finished);
        if self.state(key) == state {
            return;
        }
        if state == ReadState::Unstarted {
            self.settings.reading.remove(key);
        } else {
            self.settings.reading.insert(key.to_owned(), state);
        }
        self.changed = true;
        self.invalidate();
    }

    pub fn replace_progress(&mut self, records: impl IntoIterator<Item = (String, u64, bool)>) {
        let reading: BTreeMap<_, _> = records
            .into_iter()
            .filter_map(|(key, ms, finished)| {
                let status = ReadState::from_position(ms, finished);
                (status != ReadState::Unstarted).then_some((key, status))
            })
            .collect();
        if reading != self.settings.reading {
            self.settings.reading = reading;
            self.changed = true;
            self.invalidate();
        }
    }

    fn state(&self, key: &str) -> ReadState {
        self.settings.reading.get(key).copied().unwrap_or_default()
    }

    pub fn finished(&self, key: &str) -> bool {
        self.state(key) == ReadState::Finished
    }

    pub(super) fn accepts(&self, key: &str, pref: Pref) -> bool {
        if pref.epub
            && !self
                .books
                .get(key)
                .is_some_and(|b| b.epub && (self.connected || self.saved.contains(key)))
        {
            return false;
        }
        match pref.progress {
            1 => self.finished(key),
            2 => !self.finished(key),
            3 => self.state(key) == ReadState::Unstarted,
            4 => self.state(key) == ReadState::Started,
            _ => true,
        }
    }

    pub fn install_catalog(&mut self, books: BTreeMap<String, Entry>) {
        self.books = books;
        self.next_cache.get_mut().clear();
        self.invalidate();
    }

    /// A suggestion must point to a later, numbered audio installment.
    /// Do not guess from title order or silently cross into a same-named
    /// series on another library.
    pub fn next_book(&self, key: &str) -> Option<String> {
        if let Some(cached) = self.next_cache.borrow().get(key) {
            return cached.clone();
        }
        let current = self.books.get(key)?;
        let next = current.series.iter().find_map(|series| {
            let n = series.number()?;
            self.books
                .iter()
                .filter_map(|(k, b)| {
                    if !b.audio || b.library != current.library || k == key {
                        return None;
                    }
                    let other = b.part_of(&series.name)?.number()?;
                    (other > n).then_some((other, k))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, k)| k.clone())
        });
        self.next_cache
            .borrow_mut()
            .insert(key.to_owned(), next.clone());
        next
    }

    pub(crate) fn catalog_rows(&self, ui: &Ui, m: &AppModel, p: Pref) -> Vec<Item> {
        let mut categories = BTreeSet::new();
        let mut rows = vec![];
        let group = category(&m.navigation.filter);
        let name = category_name(&m.navigation.filter);
        let downloaded: BTreeSet<_> = if self.connected {
            BTreeSet::new()
        } else {
            ui.abs_downloads.iter().map(|r| r.key.as_str()).collect()
        };
        for (key, book) in &self.books {
            if !self.connected && !self.saved.contains(key) && !downloaded.contains(key.as_str()) {
                continue;
            }
            if !self.accepts(key, p) {
                continue;
            }
            match m.screen {
                Screen::AbsGenres => {
                    book.categories(group, |s| {
                        categories.insert(s.to_owned());
                    });
                }
                Screen::AbsGenre if !book.in_category(group, name) => continue,
                Screen::AbsResults if !book.matches(&m.navigation.filter) => continue,
                _ => rows.push(book.row(key)),
            }
        }
        if m.screen == Screen::AbsGenres {
            rows = categories
                .into_iter()
                .map(|s| Item::new(&s, format!("abs_group:{group}:{s}")))
                .collect();
        }
        rows
    }

    pub(super) fn series_rows(&self, rows: &mut [Item], name: &str, ordered: bool) {
        let part = |r: &Item| self.books.get(&r.key).and_then(|b| b.part_of(name));
        if ordered {
            rows.sort_by(|a, b| {
                let n = |r| part(r).and_then(Series::number).unwrap_or(f64::INFINITY);
                n(a).total_cmp(&n(b))
            });
        }
        for row in rows {
            if let Some(book) = part(row).filter(|s| !s.sequence.is_empty()) {
                row.label = format!("#{}  {}", book.sequence, row.label);
            }
        }
    }
}
