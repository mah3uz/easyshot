# es-media

Reads videos for editing: decoding, exact seeking and facts about a file.

`Thumbs` makes the clip lane's small pictures with ffmpeg and keeps them in the cache folder
the caller names, one file per source, at most 64 MB a folder. `Peaks` does the same for the wave of one sound
track: the lowest and highest sample of each 1/100 s, and coarser levels of them.

May depend on: es-model.

Must not depend on: gpui*, es-ui, any layer-3 crate.
