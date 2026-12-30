//! ABS list endpoints flatten author, narrator and numbered series data.
//! Accept the expanded representation as well when it is supplied.
use super::*;
use reborn_ui::shelf::Series;

use serde::Deserialize;

#[derive(Deserialize)]
struct BookItem {
    id: String,
    media: BookMedia,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookMedia {
    metadata: Metadata,
    duration: Option<f64>,
    num_tracks: Option<u64>,
    num_audio_files: Option<u64>,
    audio_files: Option<Vec<serde::de::IgnoredAny>>,
    ebook_format: Option<String>,
    ebook_file_format: Option<String>,
    ebook_file: Option<EbookFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EbookFile {
    ebook_format: Option<String>,
    metadata: Option<FileInfo>,
}

#[derive(Deserialize)]
struct FileInfo {
    ext: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    title: String,
    authors: Option<Vec<Name>>,
    author_name: Option<String>,
    narrators: Option<Vec<Name>>,
    narrator_name: Option<String>,
    series: Option<Groups>,
    series_name: Option<String>,
    genres: Option<Vec<String>>,
    published_date: Option<Label>,
    published_year: Option<Label>,
    description: Option<String>,
    description_plain: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Label {
    String(String),
    Number(serde_json::Number),
}

fn label(value: Option<Label>) -> String {
    match value {
        Some(Label::String(s)) => s.trim().into(),
        Some(Label::Number(n)) => n.to_string(),
        None => String::new(),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Name {
    Text(String),
    Person { name: String },
}

fn names(entries: Option<Vec<Name>>, flattened: Option<String>) -> Vec<String> {
    let values: Vec<String> = entries
        .into_iter()
        .flatten()
        .map(|entry| match entry {
            Name::Text(name) | Name::Person { name } => name.trim().into(),
        })
        .filter(|name: &String| !name.is_empty())
        .collect();
    if values.is_empty() {
        flattened
            .as_deref()
            .unwrap_or_default()
            .split(", ")
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(String::from)
            .collect()
    } else {
        values
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Groups {
    Many(Vec<Group>),
    One(Group),
}

#[derive(Deserialize)]
struct Group {
    name: String,
    sequence: Option<Label>,
}

fn series(value: Option<Groups>, flattened: Option<String>) -> Vec<Series> {
    let entries = match value {
        Some(Groups::One(s)) => vec![s],
        Some(Groups::Many(list)) => list,
        None => vec![],
    };
    if !entries.is_empty() {
        return entries
            .into_iter()
            .map(|s| Series {
                name: s.name,
                sequence: label(s.sequence),
            })
            .collect();
    }
    let mut result = vec![];
    if let Some(names) = flattened {
        for name in names.split(", ").map(str::trim).filter(|s| !s.is_empty()) {
            let (name, sequence) = name.rsplit_once(" #").unwrap_or((name, ""));
            result.push(Series {
                name: name.trim().into(),
                sequence: sequence.trim().into(),
            });
        }
    }
    result
}

pub(super) fn book(item: &Value, library: &str) -> Option<(String, Entry)> {
    let BookItem { id, media } = BookItem::deserialize(item).ok()?;
    if !ident(&id) {
        return None;
    }
    let meta = media.metadata;
    let epub = media
        .ebook_format
        .or(media.ebook_file_format)
        .or_else(|| {
            let file = media.ebook_file?;
            file.ebook_format.or_else(|| file.metadata?.ext)
        })
        .is_some_and(|f| f.trim_start_matches('.').eq_ignore_ascii_case("epub"));
    let audio = media.num_tracks.or(media.num_audio_files).map_or_else(
        || media.audio_files.is_none_or(|list| !list.is_empty()),
        |n| n > 0,
    );
    if !audio && !epub {
        return None;
    }
    let authors = names(meta.authors, meta.author_name.clone());
    let mut published = label(meta.published_date);
    if published.is_empty() {
        published = label(meta.published_year);
    }
    // Keep the catalog small even if the source contains very long HTML.
    let mut description = String::new();
    if let Some(body) = meta.description_plain.or(meta.description) {
        let text: String = body.chars().take(8192).collect();
        super::super::epub::plain(&format!("<p>{text}</p>"), &mut description);
    }
    let entry = Entry {
        title: meta.title,
        author: meta
            .author_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| authors.join(", ")),
        authors,
        narrators: names(meta.narrators, meta.narrator_name),
        genres: meta.genres.unwrap_or_default(),
        series: series(meta.series, meta.series_name),
        description: description.trim().to_owned(),
        library: library.into(),
        published,
        seconds: media.duration.unwrap_or(0.) as u64,
        epub,
        audio,
        ..Default::default()
    };
    Some((format!("abs_book:{id}"), entry))
}

#[derive(Deserialize)]
struct CollectionsPage {
    total: Option<u64>,
    #[serde(alias = "collections")]
    results: Vec<Collection>,
}

#[derive(Deserialize)]
struct Collection {
    name: String,
    books: Vec<Value>,
}

#[derive(Deserialize)]
struct CollectionMember {
    id: Option<String>,
    #[serde(rename = "libraryItemId")]
    library_item_id: Option<String>,
}

fn attach(books: &mut Catalog, collection: Collection) {
    let name = collection.name.trim();
    if name.is_empty() {
        return;
    }
    for member in collection.books {
        // A member may be just the ID or a full library item with many audio
        // files. Discard unused fields without copying the nested data again.
        let id = match member {
            Value::String(id) => Some(id),
            value => serde_json::from_value::<CollectionMember>(value)
                .ok()
                .and_then(|v| v.library_item_id.or(v.id)),
        };
        let Some(id) = id else { continue };
        if let Some(book) = books.get_mut(&format!("abs_book:{id}")) {
            if !book.collections.iter().any(|n| n == name) {
                book.collections.push(name.into());
            }
        }
    }
}

// Some releases expand all files for every book in a collection. Keep
// responses bounded and avoid losing the main catalog on an optional API error.
pub(super) fn collections(library: &str, books: &mut Catalog, get: impl Fn(&str) -> Result<Value>) {
    let mut page: u64 = 0;
    let mut limit: u64 = 10;
    while page < 1000 {
        let path =
            format!("/api/libraries/{library}/collections?limit={limit}&page={page}&minified=1");
        let data = match get(&path) {
            Ok(data) => data,
            Err(_) if limit > 1 => {
                page *= limit;
                limit = 1;
                continue;
            }
            Err(_) => break,
        };
        let Ok(data) = serde_json::from_value::<CollectionsPage>(data) else {
            break;
        };
        let count = data.results.len() as u64;
        for collection in data.results {
            attach(books, collection);
        }
        page += 1;
        if count < limit || data.total.is_some_and(|n| n <= page * limit) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_book_detail_is_offline_ready() {
        let item = json!({"id":"id1","media":{"numTracks":1,"metadata":{
            "title":"Book", "authorName":"Author 1, Author 2", "narratorName":"Voice 1, Voice 2",
            "seriesName":"Cycle #2, Other Series #2.5", "publishedYear":2007,
            "description":"<p>Story &amp; more</p><script>ignore</script>"
        }}});
        let (key, book) = book(&item, "one").unwrap();
        assert_eq!(key, "abs_book:id1");
        assert_eq!(book.authors, ["Author 1", "Author 2"]);
        assert_eq!(book.narrators, ["Voice 1", "Voice 2"]);
        assert_eq!(book.series[1].sequence, "2.5");
        assert_eq!(book.series[0].name, "Cycle");
        assert_eq!(book.published, "2007");
        assert_eq!(book.description, "Story & more");
    }

    #[test]
    fn expanded_metadata_and_collection_members() {
        let item = json!({"id":"a","media":{"numAudioFiles":0,"ebookFileFormat":"epub",
            "metadata":{"title":"Book","authors":[{"name":"Author"}],
            "narrators":["Reader"],"series":[{"name":"Series","sequence":3}],
            "publishedDate":"2010-01-02","publishedYear":"2010"}
        }});
        let (key, entry) = book(&item, "lib").unwrap();
        assert_eq!(entry.author, "Author");
        assert_eq!(entry.series[0].sequence, "3");
        assert!(entry.epub && !entry.audio);
        assert_eq!(entry.published, "2010-01-02");
        let mut books = Catalog::from([(key.clone(), entry)]);
        collections("lib", &mut books, |path| {
            assert!(path.starts_with("/api/libraries/lib/collections?"));
            Ok(json!({"total":1,"results":[
                {"name":"Want to read","books":[{"id":"a"},"a","unknown"]}
            ]}))
        });
        assert_eq!(books[&key].collections, ["Want to read"]);
        assert_eq!(books.len(), 1);
    }
}
