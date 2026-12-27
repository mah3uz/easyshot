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

## The part to export, and markers
studio-range-start = The export starts here, at { $at }
studio-range-end = The export ends here, at { $at }
studio-range-a11y = { $at }, { $length } to export
studio-range-repeated = A piece of this video is in it more than once, so the part to export can't be set here.
studio-step-range-start = Set Export Start
studio-step-range-end = Set Export End
studio-step-range-clear = Clear Export Start and End
studio-marker-unnamed = Marker at { $at }
studio-marker-a11y = { $name }, marker at { $at }
studio-marker-name = Marker name
studio-menu-rename = Rename
studio-step-marker-add = Add Marker
studio-step-marker-move = Move Marker
studio-step-marker-rename = Rename Marker
studio-step-marker-delete = Delete Marker

## A clip's menu
studio-menu-split-here = Split Here
studio-menu-split-playhead = Split at Playhead
studio-menu-speed = Speed
studio-menu-mute = Mute When Sped Up
studio-menu-hide-cursor = Hide Cursor
studio-menu-cursor-in-video = Hide Cursor (it is part of the video)

## Export: the button and its panel
studio-export = Export
studio-export-a11y = Export this video
studio-export-title = Export Video
studio-step-export = Export Settings
studio-export-format = Format
studio-export-mp4 = MP4
studio-export-webm = WebM
studio-export-gif = GIF
studio-export-codec = WebM codec
studio-export-av1 = AV1
studio-export-vp9 = VP9 (slow)
studio-export-size = Size
studio-export-720 = 720p
studio-export-1080 = 1080p
studio-export-4k = 4K
studio-export-fps = Frames per second
studio-export-quality = Quality
studio-export-small = Small
studio-export-balanced = Balanced
studio-export-high = High
studio-export-chapters = Chapters
studio-export-gif-limits = A GIF has no sound. It is made at 720p with 15 frames a second.
studio-export-name = Name
studio-export-folder-a11y = Saved in { $folder }
studio-export-outcome = { $width } × { $height }, { $length }
studio-export-needs-h264 = MP4 needs an ffmpeg with x264.
studio-export-needs-webm = WebM needs an ffmpeg with SVT-AV1 or VP9.
studio-export-needs-av1 = AV1 needs an ffmpeg with SVT-AV1.
studio-export-needs-vp9 = VP9 needs an ffmpeg with libvpx.
studio-export-first-chapter = Start

## Export: while it runs
studio-export-sound = Sound
studio-export-picture = Picture
studio-export-finishing = Finishing
studio-export-stopping = Stopping…
studio-export-progress-a11y = Exporting: { $step }, { $share }
studio-export-cancel = Cancel Export

## Export: how it ended
studio-export-done = Exported
studio-export-show = Show in Folder
studio-export-again = Export Again
studio-export-copy-chapters = Copy Chapters
studio-export-copied = Copied
studio-export-nvenc-failed = The graphics card could not encode it, so the processor did.
studio-export-no-chapters = Chapters are left out: a GIF cannot have them.
studio-export-no-cover = The cover frame is left out: only an MP4 can have one.
studio-export-cover-cut = The cover frame is left out: it is not in this video.
studio-export-same-chapter = { $chapters ->
    [one] The chapter “{ $name }” is left out: another starts at the same moment.
   *[other] { $chapters } chapters are left out: others start at the same moments.
}
studio-bytes-kb = { $size } KB
studio-bytes-mb = { $size } MB
studio-bytes-gb = { $size } GB

## Export: why it failed
studio-export-failed = Export Failed
studio-export-bad-edits = This video's edits are damaged, so it can't be exported.
studio-export-empty = There are no clips to export.
studio-export-range-start = The part to export starts in a piece that was cut out.
studio-export-range-end = The part to export ends in a piece that was cut out.
studio-export-range-order = The part to export ends before it starts.
studio-export-no-folder = The folder { $folder } is not there.
studio-export-exists = There is already a file called { $name }.
studio-export-missing-at = { $name } is missing. The video needs it at { $time }.
studio-export-unreadable-at = { $name } can't be read at { $time } in the video.
studio-export-unreadable = { $name } can't be read.
studio-export-no-gpu = easyshot found no graphics card or driver that can draw this video.
studio-export-gpu-stopped = The graphics card stopped answering at { $time } in the video.
studio-export-undrawable = The picture at { $time } in the video can't be drawn.
studio-export-needs-tool = Install { $tool } to export videos.
studio-export-no-sound = { $name } has no sound in it.
studio-export-tool-failed = ffmpeg stopped before the file was finished.
studio-export-incomplete = Some frames were missing from the file, so it was not kept.
studio-export-no-space = The disk is full.
studio-export-no-access = easyshot is not allowed to save in this folder.
studio-export-not-written = The file could not be saved.
studio-export-cancelled = The export was cancelled.

## Closing while a video is exported
studio-closing-export = This video is still being exported.
studio-closing-export-loses = Closing now stops the export, and no file is made.
studio-export-keep = Keep Exporting
studio-export-stop = Stop and Close
studio-closing-stopping = Stopping the export…
studio-closing-stopping-wait = This window closes as soon as it has stopped.
