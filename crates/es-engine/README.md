# es-engine

Turns an edited video's document into its sound and its frames, for playing it and for exporting it as a file.

`sound` writes the whole timeline's sound as one WAV with ffmpeg, and keeps each source's mix to use again. With `audio.loudness` on, it measures that WAV and writes a second one at the target loudness, the file that is played and exported; the unlevelled one stays in the work folder.

`player` plays the timeline against its sound, seeks, and follows a changing document; `Composer` in it turns one plan and its pictures into a frame, with no clock or thread.

`still` draws one frame of the edited video, with no clock, and keeps its decoders for the next one.

`export` writes the video as MP4, WebM or GIF, with chapters and a cover, and gives the chapters as text. It never replaces a file, and never leaves a part of one. `outcome` gives the length and picture size the file will have.

May depend on: es-model, es-studio, es-media, es-compose.

Must not depend on: gpui*, es-ui, any layer-3 crate.
