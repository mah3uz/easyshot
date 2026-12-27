# es-studio-ui

The Studio window's session: one open video project, its edits, undo, selection and saving.

`StudioSession::open` reads the project and takes its lock off the UI thread. Edits are saved two
seconds after the last one, by one job at a time that holds the project file while it runs. A file
that someone else wrote is never overwritten until `keep_mine` is called. A window closes, and the
app quits, through `close`; `can_close` says at once whether dropping the session loses anything.
Dropping the session frees the lock, after a save that is still running.

May depend on: es-model, es-store, es-studio, es-project, gpui.

Must not depend on: es-overlays, es-shell, easyshot.
