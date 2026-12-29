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

Clips, images, zooms, effects and sounds are pieces. `piece` holds what is the same for all of them: the outline,
the edges, the focus ring, a lost file and the part past the end of the video (`look`), the fades (`fades`), the Tab stop, press, click, drag and nudge. `bar` moves and resizes a
piece along the video in frames, knows nothing of its kind, and leaves the edit to the end of the drag.
Each kind has a folder in `kinds` with what the `Parts` trait asks for: its pieces, their limits, its
edits, its menu and what is drawn inside the outline. A new kind is a folder there, a `PieceKind` and
its row in `rows`. Clips push each other, so they move and trim in a way of their own.

Every menu of the timeline is made of `Choices` in `menu`, which puts the rows in one order. Going there,
splitting, duplicating, the settings and removing are added for every kind; a kind names only its own
rows, what can be added to its tracks and the edits of a copy. `tracks` holds the names beside the lanes,
which take the focus and have a menu each, as do the ruler and the empty parts of the lanes.

Images lie above all but title cards. Those seen at the same time have a row each, and a row lies on top of
the rows under it, so Bring Forward moves an image up. Choosing one takes the playhead to where it has
faded in. `media` makes the small pictures of them off the UI thread. `place` holds the sums of where an
image is in the frame, for the frame on the picture and for the panel alike; a filled image that is moved or
sized goes on with all of it, also what was cut away.

Zooms, effects (blur, pixelate and highlight, which are masks in the document), drawings and title cards lie
in the time of the video that they are on, so they follow its cuts and speed. All are a `Spanned`, which holds
how they are moved and resized, and all are drawn by `bars`. `stretch` says where a part of a source plays, how much
room it has there and which part it is after a move. Zooms cannot overlap and have one lane above the clips;
the others have a row each where they are seen at the same time. `levelled` is all that those share: a kind
says in `OnLevels` what it is called, which edits it takes and what its menu adds. A new one is 3 s long, lies in
the middle of what is seen of the video at that moment and is shown past its fade; a new text or title card asks
the window with `TypingWanted` to be typed in. A drawing is made by an es-anno `Editor`, styled as the last one
that was styled here or in the image editor (es-app's `StyleStore`); a title card is styled as the last one of the video.

The panel has a tab for each kind that is selected. `picked::styled` reads the options of drawings and title
cards alike and makes the edits, with sizes as on a page 1080 high; `picked::drawing` shows them with the controls of the image editor.

Under the video every stretch of sound is a piece of its own, tied to its clip or free. `sounds` works
the pieces and their rows out of the document whenever it changes, so a row stays as it is during a
drag. What is done to a tied sound becomes edits that free it first, in one undo step. The timeline is
as long as the longest of the video, its images and its sounds. Music is a sound that repeats: `rounds` says which
part of the file plays where, its edges are times in the video, and one that goes to the end of the
video keeps its end there when it is moved or the video changes. `options` holds the edits behind
Repeat and Quieter Under Speech, for the menu and for the panel.

`Inspector` sets the video's look, zooms and sound, on the tabs Background, Cursor, Zoom and Audio,
and makes its captions on the tab Captions. It
follows the session and never the playback, so playing redraws none of it; it uses the playback only to go
to the next zoom, to make the sound once a drag has ended, and to stay at the picture while a clip's speed
changes. A slider's drag, or a run of arrow keys on it, is one undo
step, which any press of the mouse ends; every other choice is a step of its own. A chosen image
is linked by its full path, not copied into the project. When zooms or sounds are selected
on the timeline it goes to their tab, with their options at its top. `picked` holds those options and
the sliders that say Mixed when the selected pieces differ.

Captions come from the sound through `Speech`, which downloads a model and starts this app again as the
worker that listens; tests give the window one that does neither. The work is a thread of its own and goes
on while the video is edited, and closing the window stops it and waits for it. A new transcript is saved
at once and is no undo step; showing the captions after they were made is one. Sound of a video that was
added later is listened to on its own, without the sound that has a transcript.

A selected clip, image and effect have a tab each, Clip, Image and Effect, which is there only while one is
selected and is opened by a press on it or by Settings in the menu, never by selecting. When it goes, the
tab before it is shown again. The choices for a clip are the ones in the clip's menu, made by the same functions of `Timeline`
in `kinds/clips/edits`; only the slide of the speed is the inspector's, so that it is one undo step.
The choices for an image are made the same way in `kinds/images/edits`. Size goes to the width of the frame, and
further only while a larger image is selected.
Mute sets the mute of each sound tied to the clip. Which of them were heard is remembered until the
window closes; without that, turning it off lets all of them be heard.

`Pin` is what can be dragged over the picture: the place of a selected zoom that stays on one place, or
the frame of something placed on the picture. Both share it: `shot` says where the video and the frame are
on screen, from the plan of the document that the player was given, so a handle fits the picture that is
shown; `pin` holds the drag, the run of keys and Escape. While the place of a zoom is dragged or moved with
the arrow keys, `Playback` gives the player a copy of the document without zooms and with Fit, which shows
all of each clip.

A thing on the picture is a `Placed` in `placed`: where it is painted in parts of the frame or of the video,
its name, whether a point hits it, and the edit for a drag of it. A new kind is one more list in
`placed::placed`, and counted in `has_any`; the frame, the handles, snapping, picking with a click and the
keys are the same for all. A drag edits the document as it goes, as one step. Masks and
images are rectangles. A handle that would be outside the pane is at its edge. A shape
or a text is a `Drawing` in `drawing`: every drag, nudge and hit test of it is made by an es-anno `Editor`
that holds only that shape, so it does what it does in the image editor. An arrow has handles at its ends
and its bend and no frame. A title card covers all else while it is shown, and only its words are edited.

`typing` is the text that is edited on the picture. The caret, the selection, the keys and the input method
are es-ui's `text_edit`, the same as in the image editor. The document changes with each key, all in one
step; undo and redo inside the text are `Typing`'s own. A text left empty is put back.

`Cropping` is the crop while it is chosen, in pixels of the first video. The geometry is es-anno's `CropState` and
`CropDrag` and the frame is es-ui's `crop_frame`, the same as in the image editor; snapping is that of `placed`.
Meanwhile `Playback` gives the player a copy of the document with all of each video and no zoom, background,
padding, captions, images or title cards, and the frame is drawn once a picture of that copy came. The document
changes only at Done, in one step. Commands that edit, and the export, wait until then
(`Command::waits_for_the_crop`); an edit from elsewhere leaves the frame as it is, and with no video left it
closes. The crop is kept as parts of a video's sides, so a video of another shape loses the same parts, and the
frame is drawn over the video at the playhead. The inspector's Crop page is there only while it is open.

`Sources` is the files the video is made of. Videos, images and sounds that are chosen or dropped are read off
the UI thread into a copy of the document, and all that can be used come into the real one as one undo
step; they are linked, not copied. The timeline says where they go: videos between clips, images and sounds at the
playhead or where they are dropped, music at the start. Images dropped on the picture have their middle where they fall. `Sources` also looks for videos, images and sounds that are gone, when the project opens, when the window becomes active and when an edit names another file, and
puts a found file in place of a lost one in every undo step. Whoever borrows the project file from the
session with `lend` gives it back; nothing is saved meanwhile.

`Export` is the Export button, its panel and the export that runs. The choices are edits of the
document, one undo step a visit; the export has a thread of its own and the document as it was when
it started. Closing the window while it runs asks first, and waits for the thread to end, so no
unfinished file is left. After an export, Share asks whoever gave the panel a popover host, the app,
to open the share popover for the exported file; without a host there is no Share.

`StudioSession::open` reads the project and takes its lock off the UI thread. Edits are saved two
seconds after the last one, by one job at a time that holds the project file while it runs. A file
that someone else wrote is never overwritten until `keep_mine` is called. A window closes, and the
app quits, through `close`; `can_close` says at once whether dropping the session loses anything.
Dropping the session frees the lock, after a save that is still running.

An agent's edit reaches an open window through `agent_may_change`, which gives out a copy of the
editor to change off the UI thread, and `take_from_agent`, which makes the copy the session's as one
undo step, or refuses it when anything changed meanwhile. Both refuse during a drag or a close, and
when the window cannot save. An agent undoes and redoes only its own steps, and only until the user
changes something.

May depend on: es-geom, es-model, es-store, es-protocol, es-media, es-render, es-studio, es-project, es-whisper,
es-compose, es-engine, es-ui, es-app, gpui, gpui-component.

Must not depend on: es-overlays, es-shell, easyshot.
