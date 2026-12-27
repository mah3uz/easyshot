# es-engine

Turns an edited video's document into its sound and its frames, for playing it.

`sound` writes the whole timeline's sound as one WAV with ffmpeg, and keeps each source's mix to use again.

May depend on: es-model, es-studio, es-media, es-compose.

Must not depend on: gpui*, es-ui, any layer-3 crate.
