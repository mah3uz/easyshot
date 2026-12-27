# es-project

Opens, locks and saves one video project: a recording folder with its `edit.json`.

`open` needs no lock and never writes `edit.json`; a recording without one gets the same first
document every time. `ProjectFile::save` writes only under the lock, and only over the `rev` it
last read or wrote. The sound tracks are the document's `audio.tracks`, in file order.

May depend on: es-model, es-store, es-studio, es-media.

Must not depend on: gpui*, es-ui, any layer-3 crate.
