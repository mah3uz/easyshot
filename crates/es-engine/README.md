# es-engine

Turns an edited video's document into its sound and its frames, for playing it and for exporting it as a file.

`sound` writes the whole timeline's sound as one WAV with ffmpeg, and keeps each source's mix to use again.

`player` plays the timeline against its sound, seeks, and follows a changing document; `Composer` in it turns one plan and its pictures into a frame, with no clock or thread.

`export` writes the video as MP4, WebM or GIF, with chapters and a cover, and gives the chapters as text. It never replaces a file, and never leaves a part of one.

May depend on: es-model, es-studio, es-media, es-compose.

Must not depend on: gpui*, es-ui, any layer-3 crate.
