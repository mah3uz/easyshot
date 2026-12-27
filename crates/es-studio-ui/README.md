# es-studio-ui

The Studio window, where one video project is edited, and the session behind it: the project's
edits, undo, selection and saving.

`StudioWindow::open` makes the window's root view; the app opens it only when built with its
`studio` feature, and `examples/studio.rs` and the tests do. `Playback` owns the player and the sound made for it, `Canvas` holds the one
picture on screen, and `StudioWindow::fill` puts a view into a pane.
`request_close` is the one way out, for the window's button and for quitting: it saves,
asks when that fails, and waits for the player's threads off the UI thread.

`Timeline` shows the clips and their sound along the finished video. Its sums are in `scale` and
`layout`, which know nothing of drawing. The lanes and the playhead over them are two views, so
playing redraws only the playhead, and only what is in view is laid out. Pictures and waveforms are
made off the UI thread, into the project's `cache` folder; one that cannot be made leaves the clip
plain. Pressing a clip starts a gesture, which becomes a trim or a move after 4 px and otherwise is
a click. A trim edits the document as it goes, as one step; a move edits it when it is dropped.

`Inspector` sets the video's look, zooms and sound, on the tabs Background, Cursor, Zoom and Audio. It
follows the session and never the playback, so playing redraws none of it; it uses the playback only to go
to the next zoom, and to make the sound once a drag has ended. A slider's drag, or a run of arrow keys on it, is one undo
step, which any press of the mouse ends; every other choice is a step of its own. A chosen image or
music file is linked by its full path, not copied into the project.

`Export` is the Export button, its panel and the export that runs. The choices are edits of the
document, one undo step a visit; the export has a thread of its own and the document as it was when
it started. Closing the window while it runs asks first, and waits for the thread to end, so no
unfinished file is left.

`StudioSession::open` reads the project and takes its lock off the UI thread. Edits are saved two
seconds after the last one, by one job at a time that holds the project file while it runs. A file
that someone else wrote is never overwritten until `keep_mine` is called. A window closes, and the
app quits, through `close`; `can_close` says at once whether dropping the session loses anything.
Dropping the session frees the lock, after a save that is still running.

May depend on: es-geom, es-model, es-store, es-protocol, es-media, es-render, es-studio, es-project,
es-compose, es-engine, es-ui, gpui, gpui-component.

Must not depend on: es-overlays, es-shell, easyshot.
