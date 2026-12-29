# es-project

Opens, locks and saves one video project: a recording folder with its `edit.json` and
`transcript.json`.

`open` needs no lock and never writes `edit.json`; a recording without one gets the same first
document every time. `ProjectFile::save` writes only under the lock, and only over the `rev` it
last read or wrote. The sound tracks are the document's `audio.tracks`, in file order.

Music from before it was a sound piece becomes one whenever a document or its undo steps are read for
editing, with its `rev` one higher; the file keeps the old form until the next save. Music whose file
is gone is as long as the video until `relink` finds it. Music that cannot be a piece, because its
file cannot be read or is too short, stays in `audio.music` and is still heard.

`import` makes a new project over an outside video, `append` adds one as a single undo step and
`relink` points a source, a sound file or every image from one picture at a file that moved.
`check_sound` measures a sound file for the timeline, and a video gives its first sound track;
`check_image` reads a picture and gives its size as shown, at most 8192 pixels on a side. An outside video is linked by its absolute path
or copied under `sources/`, and the original is only read. `project_for` finds the project that
edits a video, a finished recording or an earlier linked import, and imports it when there is none.

`records` reads the recorded pointer, clicks and keys for a document, and the transcript its captions are made from, as es-engine takes them.

`transcribe` makes one source's transcript: ffmpeg takes the sound out, a worker process from
es-whisper listens to it, and only the save takes the lock. `hear` does all but the save, for a
project that is open for editing and has the lock already.

May depend on: es-model, es-store, es-studio, es-media, es-whisper, es-engine, es-render (reading pictures).

Must not depend on: gpui*, es-ui, any layer-3 crate.
