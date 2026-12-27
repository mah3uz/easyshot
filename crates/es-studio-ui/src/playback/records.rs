use es_engine::player::{Recorded, Records};
use es_model::StreamRecord;
use es_model::studio::{EditDocument, SourceKind};
use es_store::streams::StreamReader;
use std::path::Path;

pub(super) fn read(folder: &Path, document: &EditDocument) -> Records {
    let recorded = document
        .sources
        .iter()
        .find(|s| s.kind == SourceKind::Recorded);
    let sources = recorded.map(|source| Recorded {
        source: source.id,
        pointer: stream(folder),
        clicks: stream(folder),
        keys: stream(folder),
    });
    Records {
        sources: sources.into_iter().collect(),
    }
}

fn stream<R: StreamRecord>(folder: &Path) -> Vec<R> {
    let records = StreamReader::<R>::open(folder)
        .and_then(|reader| reader.into_iter().flatten().collect::<Result<_, _>>());
    records.unwrap_or_else(|error| {
        tracing::warn!(%error, file = R::FILE, "recorded data is not used");
        Vec::new()
    })
}
