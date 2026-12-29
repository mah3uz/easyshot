# es-engine

Turns an edited video's document into its sound and its frames, for playing it and for exporting it as a file.

`sound` writes the whole timeline's sound as one WAV, from the plan of es-studio. ffmpeg prepares each track and each sound file once, without its volume, in a file that is kept while the document has that track or file; the mix of them is made here, block by block, so a change of volume, fade or place makes only the mix again. With `audio.loudness` on, it measures that WAV and writes a second one at the target loudness, the file that is played and exported; the unlevelled one stays in the work folder.

`player` plays the timeline against its sound, seeks, and follows a changing document; `Composer` in it turns one plan and its pictures into a frame, with no clock or thread. An image or a watermark that cannot be used is left out and told as the player's error.

`still` draws one frame of the edited video, with no clock, and keeps its decoders for the next one.

`export` writes the video as MP4, WebM or GIF, with chapters and a cover, and gives the chapters as text. Every image and watermark it shows is read before any other work, and one that cannot be used ends it. It never replaces a file, and never leaves a part of one. `captions` gives the captions in the time of that file. `outcome` gives the length and picture size the file will have.

May depend on: es-model, es-studio, es-media, es-compose.

Must not depend on: gpui*, es-ui, any layer-3 crate.
