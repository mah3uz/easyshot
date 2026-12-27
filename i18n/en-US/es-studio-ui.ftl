## Studio strings: the window that edits a recording.

## Why the video can't be edited
studio-held-window = This video is open in another easyshot window.
studio-held-agent = An agent is editing this video.
studio-held-unknown = This video is being edited elsewhere.
studio-newer = A newer easyshot edited this video. Update easyshot to edit it here.
studio-movie-missing = The movie is missing. It should be at { $path }.
studio-unfinished = This recording never finished, so it can't be edited.
studio-not-a-recording = { $path } is not a recording.
studio-damaged = { $file } is damaged. easyshot left it as it is.
studio-no-access = easyshot is not allowed to use this video's folder.
studio-disk-full = The disk is full.
studio-other-problem = easyshot can't use this video's files: { $reason }.

## Saving
studio-save-failed = Your changes are not saved. { $reason }
studio-conflict = This video's edits were changed outside this window. Use those edits, or keep yours.

## Presets
studio-preset-default = Default

## The window
studio-window-a11y = Video editor
studio-inspector-a11y = Inspector
studio-inspector-show = Show inspector
studio-inspector-hide = Hide inspector
studio-timeline-a11y = Timeline
studio-timeline-show = Show timeline
studio-timeline-hide = Hide timeline
studio-timeline-edge-a11y = Timeline height
studio-preview-a11y = Video preview

## Toolbar
studio-history-a11y = Undo and redo
studio-undo = Undo
studio-undo-step = Undo { $step }
studio-redo = Redo
studio-redo-step = Redo { $step }
studio-saved = Saved
studio-edited = Edited
studio-saving = Saving…
studio-not-saved = Not saved
studio-read-only = Read only
studio-quality = Preview
studio-quality-a11y = Preview quality
studio-quality-auto = Auto
studio-quality-auto-help = As sharp as this window can show
studio-quality-full = Full
studio-quality-full-help = The video's own size, up to 1080p
studio-quality-half = Half
studio-quality-half-help = Half the size, for a slow computer
studio-quality-quarter = Quarter
studio-quality-quarter-help = A quarter of the size, for a very slow computer

## Playing
studio-transport-a11y = Playback
studio-play = Play
studio-pause = Pause
studio-start = Go to start
studio-end = Go to end
studio-previous-frame = Previous frame
studio-next-frame = Next frame
studio-time-length = / { $length }
studio-time-a11y = { $at } of { $length }
studio-position-a11y = Position
studio-speed = { $times }×
studio-speed-a11y = Playback speed
studio-sound-preparing = Preparing sound…
studio-sound-percent = Preparing sound… { $percent }%

## Instead of the picture, and above it
studio-opening = Opening…
studio-no-video = No video left.
studio-try-again = Try Again
studio-close = Close
studio-use-theirs = Use Those Edits
studio-keep-mine = Keep Mine
studio-file-missing = { $name } is missing.
studio-file-damaged = { $name } is damaged or not a video.
studio-file-unplayable = { $name } can't be played: { $reason }.
studio-picture-unplayable = The video can't be shown: { $reason }.
studio-sound-unplayable = The sound can't be played: { $reason }.
studio-sound-needs = Install { $tool } to hear the sound.
studio-sound-no-space = The disk is full, so the sound can't be made.
studio-sound-failed = The sound can't be made: { $reason }.

## Closing with edits that are not saved
studio-close-a11y = Close this video?
studio-close-loses = Closing now loses them.
studio-close-anyway = Close Without Saving
studio-cancel = Cancel

## Timeline

studio-lanes-a11y = Lanes
studio-ruler-a11y = Time ruler
studio-clips-a11y = Clips
studio-clip-a11y = Clip { $number } of { $clips }, starts at { $start }, { $length } long, speed { $speed }
studio-lane-video = Video
studio-lane-mic = Microphone
studio-lane-system = System audio
studio-lane-sound = Sound
studio-lane-numbered = { $name } { $number }
studio-cut-out = { $length } cut out here
studio-tools-a11y = Timeline tool
studio-tool-select = Select
studio-tool-split = Split
studio-snapping = Snapping
studio-timeline-zoom = Timeline zoom
studio-timeline-fit = Fit
studio-timeline-fit-a11y = Show the whole video
studio-step-split = Split
studio-step-delete = { $clips ->
    [one] Delete Clip
   *[other] Delete { $clips } Clips
}
studio-split-too-short = Too close to the end of a clip. A clip is at least { $seconds } seconds long.
studio-split-already = A clip already starts here.
studio-split-outside = There is no clip here to split.
studio-step-trim = Trim Clip
studio-step-move = { $clips ->
    [one] Move Clip
   *[other] Move { $clips } Clips
}
studio-step-speed = Change Speed
studio-step-mute = Mute When Sped Up
studio-step-unmute = Unmute When Sped Up
studio-step-hide-cursor = Hide Cursor
studio-step-show-cursor = Show Cursor
studio-speed-too-short = Too short for this speed. A clip is at least { $seconds } seconds long.
studio-trimmed-a11y = { $change }, now { $length } long
studio-cursor-hidden = Cursor hidden

## A clip's menu
studio-menu-split-here = Split Here
studio-menu-split-playhead = Split at Playhead
studio-menu-speed = Speed
studio-menu-mute = Mute When Sped Up
studio-menu-hide-cursor = Hide Cursor
studio-menu-cursor-in-video = Hide Cursor (it is part of the video)
