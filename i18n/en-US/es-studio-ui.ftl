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


## The window
studio-window-title = { $name } — Easy Studio
studio-window-a11y = Video editor
studio-inspector-a11y = Inspector
studio-inspector-show = Show inspector
studio-inspector-hide = Hide inspector
studio-timeline-a11y = Timeline
studio-timeline-show = Show timeline
studio-timeline-hide = Hide timeline
studio-timeline-edge-a11y = Timeline height
studio-preview-a11y = Video preview
studio-picture-a11y = Picture

## Toolbar
studio-history-a11y = Undo and redo
studio-undo = Undo
studio-undo-step = Undo { $step }
studio-redo = Redo
studio-redo-step = Redo { $step }
studio-save = Save
studio-save-help = Save the project
studio-saved = Saved
studio-saved-help = Edits save automatically. Open the video again to continue.
studio-made-from = You opened an exported video. This is its project, with your edits.
studio-made-from-ok = OK
studio-agent-changed = An agent changed this video.
studio-step-by-agent = { $step } (Agent)
studio-step-change = Change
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
studio-tracks-a11y = Tracks
studio-ruler-a11y = Time ruler
studio-clips-a11y = Clips
studio-clip-a11y = Clip { $number } of { $clips }, starts at { $start }, { $length } long, speed { $speed }
studio-lane-video = Video
studio-lane-zoom = Zoom
studio-lane-images = Images
studio-lane-masks = Effects
studio-lane-drawings = Text & Drawings
studio-lane-titles = Titles
studio-lane-mic = Microphone
studio-lane-system = System audio
studio-lane-sound = Sound
studio-lane-numbered = { $name } { $number }
studio-cut-out = { $length } cut out here
studio-tools-a11y = Timeline tool
studio-tool-select = Select
studio-tool-split = Split
studio-crop = Crop Video
studio-crop-help = For the whole video. Zooms and effects stay where they are on it.
studio-crop-shape = Shape
studio-crop-size = Size
studio-crop-width = Width
studio-crop-height = Height
studio-crop-others = { $videos ->
    [one] “{ $name }” has another shape. The same share of each side is cut from it.
   *[other] { $videos } videos have another shape. The same share of each side is cut from them.
}
studio-crop-reset = Reset
studio-crop-reset-help = Back to the whole video
studio-crop-cancel = Cancel
studio-crop-cancel-help = Leave the video as it was (Escape)
studio-crop-done = Done
studio-crop-done-help = Crop the video (Enter)
studio-crop-frame-a11y = Crop frame
studio-crop-value = { $width } by { $height } pixels, { $across } across, { $down } down
studio-step-crop = Crop Video
studio-step-no-crop = Remove Crop
studio-tool-draw = Draw
studio-draw-a11y = Draw { $name } on the video
studio-draw-under-title = A title card is over the video here.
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
studio-moved-a11y = Starts at { $at }, { $length } long
studio-trimmed-a11y = { $change }, now { $length } long
studio-cursor-hidden = Cursor hidden
studio-step-delete-selection = Delete Selection

## Zooms on the timeline
studio-zooms-a11y = Zooms
studio-zoom-a11y = Zoom, { $times } times, from { $start } to { $end }
studio-more-places-a11y = { $places ->
    [one] and in 1 more place
   *[other] and in { $places } more places
}
studio-zoom-locked-a11y = locked
studio-zoom-off-a11y = zooms are hidden
studio-zoom-locked = Locked: Zoom at Clicks keeps it
studio-menu-add-zoom = Add Zoom
studio-step-zoom-move = Move Zoom
studio-step-zoom-length = Change Zoom Length
studio-step-zoom-duplicate = Duplicate Zoom
studio-step-zoom-remove = { $zooms ->
    [one] Remove Zoom
   *[other] Remove { $zooms } Zooms
}
studio-step-zoom-lock = { $zooms ->
    [one] Lock Zoom
   *[other] Lock { $zooms } Zooms
}
studio-step-zoom-unlock = { $zooms ->
    [one] Unlock Zoom
   *[other] Unlock { $zooms } Zooms
}
studio-zoom-already = There is already a zoom here.
studio-zoom-outside = There is no clip here to zoom in on.
studio-zoom-near-zoom = Too close to the next zoom. A zoom is at least { $seconds } seconds long.
studio-zoom-near-end = Too close to the end of the clip. A zoom is at least { $seconds } seconds long.

## Sounds on the timeline
studio-sound-a11y = { $name }, starts at { $start }, { $length } long
studio-sound-free-a11y = apart from its clip
studio-sound-muted-a11y = muted
studio-sound-to-end-a11y = repeats to the end of the video
studio-sound-repeats-a11y = repeats
studio-sound-quieter-a11y = quieter under speech
studio-sound-past-a11y = not heard past the end of the video
studio-fade-in-a11y = fades in for { $seconds } seconds
studio-fade-out-a11y = fades out for { $seconds } seconds
studio-sound-silenced = This sound is muted because its clip is sped up. Unmute it first.
studio-sound-split-outside = The selected sound doesn't play here.
studio-sound-split-too-short = Too close to the end of the sound. A sound is at least { $seconds } seconds long.
studio-step-sound-trim = Trim Sound
studio-step-sound-split = Split Sound
studio-step-sound-replace = Replace Sound
studio-menu-duplicate = Duplicate
studio-menu-replace = Replace…
studio-step-sound-duplicate = Duplicate Sound
studio-menu-repeat = Repeat
studio-step-sound-repeat = Change Repeat
studio-menu-quieter = Quieter Under Speech
studio-step-sound-quieter = Change Quieter Under Speech
studio-step-sound-how-much = Change How Much Quieter
studio-menu-settings = Settings
studio-step-sound-restore = Restore Sound
studio-step-sound-mute = { $sounds ->
    [one] Mute
   *[other] Mute { $sounds } Sounds
}
studio-step-sound-unmute = { $sounds ->
    [one] Unmute
   *[other] Unmute { $sounds } Sounds
}
studio-step-sound-remove = { $sounds ->
    [one] Remove Sound
   *[other] Remove { $sounds } Sounds
}

## Images on the timeline
studio-caption-a11y = Caption “{ $said }”, from { $start } to { $end }
studio-caption-stays = A caption follows the words that are said, so it can't be moved. Move or trim the clip under it.
studio-menu-caption-edit = Edit Words
studio-menu-caption-cut = Cut from Video
studio-image-a11y = Image { $name }, starts at { $start }, { $length } long
studio-image-past-a11y = not seen past the end of the video
studio-image-split-outside = The selected image isn't shown here.
studio-image-split-too-short = Too close to the end of the image. An image is shown for at least { $seconds } seconds.
studio-menu-image-fit = Fit
studio-menu-image-fill = Fill the Frame
studio-step-image-place = Move Image
studio-step-image-size = Resize Image
studio-step-image-opacity = Change Image Opacity
studio-step-image-corners = Change Image Corners
studio-step-image-fit = Fit Image
studio-step-image-fill = Fill the Frame
studio-step-image-move = Move Image
studio-step-image-trim = Trim Image
studio-step-image-split = Split Image
studio-step-image-replace = Replace Image
studio-step-image-duplicate = Duplicate Image
studio-step-image-remove = { $images ->
    [one] Remove Image
   *[other] Remove { $images } Images
}

## Blur, pixelate and highlight on the timeline
studio-placed-a11y = { $name }, from { $start } to { $end }
studio-placed-outside = There is no clip here.
studio-placed-split-outside = What is selected isn't shown here.
studio-placed-split-too-short = Too close to where it starts or ends. Each part is shown for at least { $seconds } seconds.
studio-step-placed-add = Add { $name }
studio-menu-forward = Bring Forward
studio-menu-back = Send Back
studio-step-forward = Bring { $name } Forward
studio-step-back = Send { $name } Back
studio-step-drawing-remove = { $drawings ->
    [one] Remove from Picture
   *[other] Remove { $drawings } from Picture
}
studio-step-title-remove = { $titles ->
    [one] Remove Title Card
   *[other] Remove { $titles } Title Cards
}
studio-step-mask-effect = Change Effect
studio-step-placed-split = Split { $name }
studio-step-mask-remove = { $masks ->
    [one] Remove Effect
   *[other] Remove { $masks } Effects
}

## Adding videos, images, sounds, music, zooms, blur and highlights
studio-add = Add
studio-add-help = Add a video, an image, a sound, music, text, a shape, a title, captions, a zoom, a blur or a highlight
studio-add-video = Video
studio-add-image = Image…
studio-add-sound = Sound…
studio-add-music = Music…
studio-add-zoom = Zoom
studio-add-mask = Blur or Highlight
studio-add-shape = Shape
studio-add-title = Title
studio-add-at-end = At the End…
studio-add-at-playhead = At the Playhead…
studio-choose-videos = Choose Videos to Add
studio-step-add = { $videos ->
    [one] Add Video
   *[other] Add { $videos } Videos
}
studio-choose-images = Choose Images to Add
studio-choose-image = Choose an Image
studio-step-add-images = { $images ->
    [one] Add Image
   *[other] Add { $images } Images
}
studio-choose-sounds = Choose Sounds to Add
studio-choose-sound = Choose a Sound
studio-step-add-sounds = { $sounds ->
    [one] Add Sound
   *[other] Add { $sounds } Sounds
}
studio-step-add-music = Add Music
studio-choose-music = Choose a Music File
studio-step-add-files = Add { $files } Files
studio-adding = Adding { $name }
studio-adding-count = { $number } of { $files }
studio-adding-cancel = Stop adding files
studio-adding-wait = Wait until the last files are in.
studio-adding-needs = Install { $tool } to add files.
studio-drop-at-end = Add to the end
studio-drop-at-playhead = Add at the playhead
studio-drop-on-picture = Add here, at the playhead
studio-not-added = The files could not be added: { $reason }.
studio-not-a-file = { $name } is a folder, not a file.
studio-not-a-video = { $name } is not a video.
studio-no-picture = { $name } has sound only, no picture.
studio-silent = { $name } has no sound in it.
studio-sound-too-short = { $name } is too short. A sound is at least { $seconds } seconds long.
studio-gif = { $name } is a GIF, which can't be edited.
studio-not-an-image = { $name } can't be used. Choose a PNG, JPEG, WebP or SVG image.
studio-image-moves = { $name } is a moving picture. Choose a still one.
studio-image-too-large = { $name } is too large to open.
studio-image-damaged = { $name } is damaged.
studio-in-project = { $name } belongs to another recording. Copy it out of that folder first.
studio-not-used = { $name } can't be used: { $reason }.

## Files that are missing
studio-clip-missing = Missing
studio-clip-missing-a11y = { $clip }, its file is missing
studio-missing-source = { $name } is missing. Its part of the video is black, and an export stops there.
studio-missing-sound = The sound { $name } is missing. The video has no sound and can't be exported without it.
studio-missing-image = The image { $name } is missing. The video is shown without it and can't be exported.
studio-missing-wallpaper = The background image { $name } is missing, so a plain gradient takes its place.
studio-missing-watermark = The watermark image { $name } is missing. The video can't be shown or exported without it.
studio-missing-music = The music { $name } is missing. The video has no sound and can't be exported without it.
studio-missing-more = { $files ->
    [one] One more file is missing.
   *[other] { $files } more files are missing.
}
studio-find-file = Find File…
studio-choose-another = Choose Another…
studio-remove = Remove
studio-choose-lost-video = Find the Missing Video
studio-choose-lost-image = Find the Missing Image
studio-choose-lost-sound = Find the Missing Sound
studio-misfit-shorter = { $name } doesn't fit: it is { $found } seconds long, and this video uses { $needed } seconds of it.
studio-misfit-shape = { $name } doesn't fit: it is { $width } × { $height }, which is another shape.
studio-misfit-tracks = { $name } doesn't fit: this video uses { $needed ->
    [one] a sound track
   *[other] { $needed } sound tracks
} of it, and it has { $found }.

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

## The menus of tracks, of their empty parts and of the ruler
studio-menu-go = Go To
studio-menu-go-there = Go To { $at }
studio-menu-add-video = Add Video
studio-menu-add-video-here = Add Video Here…
studio-menu-add-image = Add Image…
studio-menu-add-image-here = Add Image Here…
studio-menu-add-sound = Add Sound…
studio-menu-add-sound-here = Add Sound Here…
studio-menu-add-music = Add Music…
studio-menu-add-zoom-here = Add Zoom Here
studio-menu-add-mask = Add Blur or Highlight
studio-menu-add-mask-here = Add Blur or Highlight Here
studio-menu-add-text = Add Text
studio-menu-add-text-here = Add Text Here
studio-menu-add-shape = Add Shape
studio-menu-add-shape-here = Add Shape Here
studio-menu-add-title = Add Title
studio-menu-add-title-here = Add Title Here
studio-menu-select-all = Select All
studio-menu-select-track = Select All on This Track

## A clip's menu
studio-step-duplicate = Duplicate Clip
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
studio-export-share = Share
studio-export-share-a11y = Share the exported video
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

## Inspector
studio-tabs-a11y = Inspector tabs
studio-tab-background = Background
studio-tab-cursor = Cursor
studio-tab-zoom = Zoom
studio-tab-audio = Audio
studio-tab-captions = Captions
studio-tab-clip = Clip
studio-tab-image = Image
studio-tab-mask = Effect
studio-tab-drawing = Drawing
studio-tab-title = Title
studio-tab-crop = Crop
studio-look-padding = Padding
studio-look-corners = Corners
studio-look-shadow = Shadow
studio-look-size = Size
studio-look-opacity = Opacity
studio-look-blur = Motion blur
studio-look-delay = Hide after
studio-look-shrink = Shrink on click

## Inspector: looks
studio-preset-default = Default
studio-look = Look
studio-looks = Looks
studio-look-custom = Custom
studio-look-help = The background, frame, cursor and zoom style, saved under a name
studio-look-save = Save Look…
studio-look-update = Update
studio-look-delete = Delete
studio-look-for-new = Use for New Videos
studio-look-new = New Look
studio-look-rename = Rename “{ $name }”
studio-look-name = Look name
studio-look-taken = There is already a look called “{ $name }”.
studio-look-not-saved = The look was not saved: { $reason }.
studio-look-not-deleted = The look was not deleted: { $reason }.
studio-look-default-gone = The look for new videos can't be used.
studio-look-delete-title = Delete Look?
studio-look-delete-message = “{ $name }” will be removed from your looks. Videos that use it don't change.
studio-look-delete-default = “{ $name }” will be removed from your looks, and new videos will start with the Default look. Videos that use it don't change.

## Inspector: background
studio-no-background = No Background
studio-fill = Fill
studio-fill-color = Color
studio-fill-gradient = Gradient
studio-fill-wallpaper = Wallpaper
studio-fill-any-color = Any color
studio-wallpapers-from = Wallpapers
studio-wallpapers-built-in = Built-in
studio-wallpapers-own = Your Images
studio-wallpaper-numbered = Wallpaper { $number }
studio-wallpaper-missing = { $name }, missing
studio-choose-wallpaper = Choose a Background Image
studio-not-a-picture = { $name } can't be used. Choose a PNG or JPEG image.
studio-layout = Layout
studio-shape = Shape
studio-shape-auto = Auto
studio-shape-16-9 = 16:9
studio-shape-9-16 = 9:16
studio-shape-1-1 = 1:1
studio-shape-4-5 = 4:5
studio-shape-4-3 = 4:3
studio-fit = Video in the shape
studio-fit-fit = Fit
studio-fit-fit-help = Show the whole video
studio-fit-fill = Fill
studio-fit-fill-help = Fill the shape and cut off what is outside it
studio-fit-follow = Follow Pointer
studio-fit-follow-help = Fill the shape and keep the pointer in view
studio-fit-auto = With Shape on Auto, this makes little difference.
studio-watermark = Watermark
studio-watermark-add = Add Image…
studio-watermark-change = Change…
studio-watermark-corner = Corner
studio-choose-watermark = Choose a Watermark Image

## Inspector: cursor and keys
studio-cursor-in-video = The cursor is part of this video, so it can't be changed.
studio-no-pointer = The cursor's movements were not recorded, so there is no cursor to change.
studio-cursor-show = Show cursor
studio-cursor-hide-still = Hide when still
studio-cursor-ring = Ring on click
studio-ring-color = Ring color
studio-smoothing = Smoothing
studio-smoothing-slow = Slow
studio-smoothing-smooth = Smooth
studio-smoothing-mellow = Mellow
studio-smoothing-fast = Fast
studio-clicks = Clicks
studio-keys = Keys
studio-no-keys = No keys were recorded with this video.
studio-keys-show = Show keys
studio-keys-place = Place

## Inspector: zooms
studio-no-pointer-zoom = The cursor's movements were not recorded, so there are no clicks to zoom in on.
studio-no-pointer-follow = The cursor's movements were not recorded, so there is no pointer to follow.
studio-zoom-show = Show zooms
studio-zooms-none = This video has no zooms.
studio-zooms = { $zooms ->
    [one] 1 zoom
   *[other] { $zooms } zooms
}
studio-zooms-cut-out = { $zooms ->
    [one] The zoom is in a part that was cut out.
   *[other] The { $zooms } zooms are in parts that were cut out.
}
studio-zoom-next = Next Zoom
studio-zoom-next-a11y = Go to the start of the next zoom
studio-no-clicks = No clicks were recorded with this video.
studio-no-click-to-use = No click can be used. Each one is in a part that was cut out, in the last second, or in a zoom that is kept.
studio-zoom-strength = Strength
studio-zoom-gentle = Gentle
studio-zoom-balanced = Balanced
studio-zoom-intense = Intense
studio-zoom-all = All Zooms
studio-zoom-speed = Speed
studio-zoom-slow = Slow
studio-zoom-normal = Normal
studio-zoom-fast = Fast
studio-zoom-amount = Amount
studio-zoom-apply-all = Apply to All
studio-zoom-selected = { $zooms ->
    [one] Selected Zoom
   *[other] { $zooms } Selected Zooms
}
studio-zoom-selected-off = Zooms are hidden. Turn on “Show zooms” to change them.
studio-zoom-follow = Follow
studio-zoom-smart = Smart
studio-zoom-smart-help = Stays still while the pointer works in one area, and moves when it goes to another.
studio-zoom-pointer = Pointer
studio-zoom-pointer-help = Goes wherever the pointer goes.
studio-zoom-place = A Place
studio-zoom-place-help = Stays on one place. Drag the handle on the picture, or click the picture, to set it.
studio-zoom-place-a11y = Place the zoom stays on
studio-zoom-place-value = { $across }% across, { $down }% down
studio-zoom-place-keys = The arrow keys move it
studio-mask-blur = Blur
studio-mask-pixelate = Pixelate
studio-mask-highlight = Highlight
studio-placed-value = { $across }% across, { $down }% down, { $wide }% wide, { $high }% high
studio-placed-keys = The arrow keys move it, with Shift further
studio-placed-text-keys = The arrow keys move it, with Shift further, and Enter edits the words
studio-words-keys = Enter edits the words
studio-step-words = Edit { $name }
studio-title-card = Title Card
studio-title-words = Title
studio-edit-text = Edit Text
studio-drawing-rectangle = Rectangle
studio-drawing-ellipse = Ellipse
studio-drawing-line = Line
studio-drawing-arrow = Arrow
studio-drawing-highlighter = Highlighter
studio-drawing-step = Numbered Step
studio-drawing-step-number = Step { $number }
studio-drawing-text = Text
studio-drawing-freehand = Freehand
studio-zoom-ease = Move in and out
studio-zoom-spring = Smoothly
studio-zoom-spring-help = Starts and stops gently
studio-zoom-linear = Evenly
studio-zoom-linear-help = At the same speed all the way
studio-zoom-instant = At Once
studio-zoom-instant-help = Without any movement
studio-zoom-lock = Locked
studio-zoom-some-locked = Locked, { $locked } of { $zooms }
studio-zoom-lock-help = Zoom at Clicks keeps a locked zoom. Changing a zoom locks it.
studio-zoom-every = Zooms in This Video

## Inspector: what is selected
studio-mixed = Mixed

## Inspector: a selected clip
studio-clip-selected = { $clips ->
    [one] Selected Clip
   *[other] { $clips } Selected Clips
}
studio-clip-mute-when-sped = Mute when sped up
studio-clip-hide-cursor = Hide cursor
studio-clip-some = { $name }, { $on } of { $clips }

## Inspector: a selected image
studio-image = Image
studio-image-place = Position
studio-image-frame = In the frame
studio-image-fit-help = Show the whole image, as large as the frame allows
studio-image-fill-help = Cover the whole frame and cut off what is outside it
studio-image-selected = { $images ->
    [one] Selected Image
   *[other] { $images } Selected Images
}

## Inspector: a selected blur, pixelate or highlight
studio-mask-selected = { $masks ->
    [one] Selected Effect
   *[other] { $masks } Selected Effects
}
studio-mask-effect = Effect
studio-drawing-selected = Selected { $name }
studio-drawings-selected = { $drawings } Selected Drawings
studio-title-selected = { $titles ->
    [one] Selected Title Card
   *[other] { $titles } Selected Title Cards
}
studio-drawing-color = Color
studio-drawing-fill = Fill
studio-drawing-outline = Outline
studio-drawing-filled = Filled
studio-drawing-width = Line width
studio-drawing-start = Start
studio-drawing-end = End
studio-drawing-font = Font
studio-drawing-text-style = Size and style
studio-drawing-background = Background
studio-title-strength = Background strength
studio-mask-amount = Strength
studio-mask-block = Block size
studio-mask-dim = Dim outside

## Inspector: sound
studio-sound-selected = { $sounds ->
    [one] Selected Sound
   *[other] { $sounds } Selected Sounds
}
studio-sound-mute = Mute
studio-sound-some-muted = Muted, { $muted } of { $sounds }
studio-sound-fade-in = Fade in
studio-sound-fade-out = Fade out
studio-sound-frees = { $sounds ->
    [one] A change to anything but volume and mute makes this sound a piece of its own, apart from its clip.
   *[other] A change to anything but volume and mute makes each sound a piece of its own, apart from its clip.
}
studio-sound-repeat-no = No
studio-sound-repeat-end = To the End
studio-sound-quieter = Quieter under speech
studio-sound-some-quieter = Quieter under speech, { $quieter } of { $sounds }
studio-sound-how-much = How much quieter
studio-sound-every = Sound in This Video
studio-no-sound = This video has no sound of its own.
studio-sound-recorded = From this recording
studio-sound-from = From { $name }
studio-sound-volume = Volume
studio-sound-move = Move sound
studio-sound-in-time = In time with the picture
studio-sound-later = { $seconds } seconds later than the picture
studio-sound-earlier = { $seconds } seconds earlier than the picture
studio-clean-up = Clean Up
studio-denoise = Reduce noise
studio-denoise-help = For the microphone and added videos. System audio stays as it is.
studio-mono = Same sound on both sides
studio-loudness = Even out loudness
studio-loudness-target = Loudness in LUFS
studio-loudness-quiet = Quiet, like television
studio-loudness-usual = Usual, like a podcast
studio-loudness-loud = Loud, like music online
studio-tidy = Tidy Up
studio-tidy-silences = Find Silences…
studio-tidy-fillers = Find Filler Words…
studio-tidy-help = You look over what is found before it is removed.
studio-tidy-all = Remove all of them
studio-tidy-tick = Remove
studio-tidy-place = { $name } at { $at }, { $length } long
studio-tidy-shorter = { $length } shorter
studio-tidy-everything = That is the whole video. Untick something to keep it.
studio-silence = Silence
studio-silences = Silences
studio-silence-level = Quieter than
studio-silence-length = Longer than
studio-silence-kept = Kept at each end
studio-silence-reading = Reading the sound…
studio-silence-cancel = Cancel finding silences
studio-silence-needs = Finding silences needs { $tool }, which is not installed.
studio-silence-unread = The sound can't be read.
studio-silences-no-sound = This video has no sound to find silences in.
studio-silences-none = No silences like this. Try a louder level or a shorter length.
studio-silences-left-out = Not looked at, because it has no sound: { $names }
studio-silences-count = { $ticked } of { $all } silences
studio-silences-remove = { $places ->
    [one] Remove { $places } Silence
   *[other] Remove { $places } Silences
}
studio-silences-removed = { $places ->
    [one] { $places } silence removed. The video is { $length } shorter.
   *[other] { $places } silences removed. The video is { $length } shorter.
}
studio-fillers = Filler Words
studio-fillers-need-words = Filler words are found in what was said, and this video has no captions yet. Make them first.
studio-fillers-to-captions = Go to Captions
studio-fillers-none = No filler words were found.
studio-fillers-left-out = Not looked at, because only English filler words are known: { $names }
studio-fillers-count = { $ticked } of { $all } filler words
studio-fillers-remove = { $places ->
    [one] Remove { $places } Filler Word
   *[other] Remove { $places } Filler Words
}
studio-fillers-removed = { $places ->
    [one] { $places } filler word removed. The video is { $length } shorter.
   *[other] { $places } filler words removed. The video is { $length } shorter.
}
studio-music = Music
studio-music-help = Music repeats to the end of the video and gets quieter when someone speaks.
studio-music-add = Add Music…
studio-music-unusable = This file can't be opened or is too short to be on the timeline.
studio-not-a-sound = { $name } can't be used. Choose a file with sound in it, such as an MP3.

## Inspector: the names of its undo steps
studio-step-look = Use Look “{ $name }”
studio-step-padding = Change Padding
studio-step-corners = Change Corners
studio-step-shadow = Change Shadow
studio-step-mark-size = Change Watermark Size
studio-step-mark-opacity = Change Watermark Opacity
studio-step-mark-corner = Move Watermark
studio-step-watermark = Set Watermark
studio-step-no-watermark = Remove Watermark
studio-step-background = Change Background
studio-step-shape = Change Shape
studio-step-fit = Change Fit
studio-step-cursor-size = Change Cursor Size
studio-step-smoothing = Change Smoothing
studio-step-blur = Change Motion Blur
studio-step-hide-still = Change Hide When Still
studio-step-delay = Change Hiding Delay
studio-step-shrink = Change Click Shrink
studio-step-ring = Change Click Ring
studio-step-ring-color = Change Ring Color
studio-step-show-keys = Show Keys
studio-step-hide-keys = Hide Keys
studio-step-keys-size = Change Keys Size
studio-step-keys-place = Move Keys
studio-step-show-zooms = Show Zooms
studio-step-hide-zooms = Hide Zooms
studio-step-zoom-at-clicks = Zoom at Clicks
studio-step-zoom-speed = Change Zoom Speed
studio-step-zoom-amount = Change Zoom Amount
studio-step-zoom-follow = Change What a Zoom Follows
studio-step-zoom-ease = Change How a Zoom Moves
studio-step-zoom-place = Move Zoom Place
studio-step-placed-move = Move { $name }
studio-step-placed-size = Resize { $name }
studio-step-placed-length = Change { $name } Length
studio-step-placed-duplicate = Duplicate { $name }
studio-step-drawing-color = Change Color
studio-step-drawing-style = Change Drawing Style
studio-step-drawing-opacity = Change Opacity
studio-step-title-style = Change Title Style
studio-step-title-strength = Change Background Strength
studio-step-mask-amount = Change Blur Strength
studio-step-mask-block = Change Block Size
studio-step-mask-dim = Change Dimming
studio-step-no-music = Remove Music
studio-step-no-zooms = Remove All Zooms
studio-step-sound-on = Turn Sound On
studio-step-sound-off = Turn Sound Off
studio-step-volume = Change Volume
studio-step-fade-in = Change Fade In
studio-step-fade-out = Change Fade Out
studio-step-move-sound = Move Sound
studio-step-denoise = Change Noise Reduction
studio-step-mono = Change Same Sound on Both Sides
studio-step-loudness = Change Even Loudness
studio-step-loudness-target = Change Loudness Target
studio-step-silences = Remove Silences
studio-step-fillers = Remove Filler Words
studio-step-captions-make = Make Captions
studio-step-captions-show = Show Captions
studio-step-captions-hide = Hide Captions
studio-step-captions-style = Change Caption Style
studio-step-captions-size = Change Caption Size
studio-step-captions-move = Move Captions
studio-step-captions-words = Change Caption Color
studio-step-captions-spoken = Change Spoken Word Color
studio-step-captions-panel = Change Caption Panel
studio-step-words-cut = { $words ->
    [one] Delete Word
   *[other] Delete { $words } Words
}
studio-step-words-correct = { $words ->
    [one] Correct Word
   *[other] Correct { $words } Words
}
studio-step-words-replace = { $places ->
    [one] Replace Word
   *[other] Replace in { $places } Places
}
studio-frame-menu = Frame
studio-frame-copy = Copy Frame
studio-frame-edit = Open Frame in Image Editor
studio-frame-cover = Use as Cover
studio-frame-go-to-cover = Go to Cover
studio-frame-remove-cover = Remove Cover
studio-step-cover = Set Cover
studio-step-no-cover = Remove Cover
studio-cover-mark = Cover
studio-frame-copied = Frame copied
studio-frame-not-copied = The frame could not be copied
studio-frame-not-opened = The frame could not be opened in the image editor
studio-frame-failed = The frame could not be drawn: { $reason }

## Captions
studio-captions-about = Writes what is said in the video on the picture. The sound stays on this computer.
studio-captions-quality = Quality
studio-captions-fast = Fast
studio-captions-standard = Standard
studio-captions-best = Best
studio-captions-fast-help = The quickest, with the most mistakes.
studio-captions-standard-help = Good for clear speech.
studio-captions-best-help = The fewest mistakes, and the slowest.
studio-captions-model-there = Downloaded
studio-captions-language = Language
studio-captions-automatic = Automatic
studio-captions-language-name = { $code ->
    [ar] Arabic
    [bn] Bengali
    [bg] Bulgarian
    [ca] Catalan
    [zh] Chinese
    [hr] Croatian
    [cs] Czech
    [da] Danish
    [nl] Dutch
    [en] English
    [et] Estonian
    [fi] Finnish
    [fr] French
    [de] German
    [el] Greek
    [he] Hebrew
    [hi] Hindi
    [hu] Hungarian
    [id] Indonesian
    [it] Italian
    [ja] Japanese
    [ko] Korean
    [ms] Malay
    [no] Norwegian
    [fa] Persian
    [pl] Polish
    [pt] Portuguese
    [ro] Romanian
    [ru] Russian
    [sr] Serbian
    [sk] Slovak
    [es] Spanish
    [sv] Swedish
    [ta] Tamil
    [th] Thai
    [tr] Turkish
    [uk] Ukrainian
    [vi] Vietnamese
   *[other] { $code }
}
studio-captions-make = Make Captions
studio-captions-download-and-make = Download { $size } and Make Captions
studio-captions-starting = Starting…
studio-captions-downloading = Downloading…
studio-captions-listening = Listening…
studio-captions-downloaded = { $there } of { $of }. This is needed once.
studio-captions-go-on = You can go on editing.
studio-captions-cancel = Cancel captions
studio-captions-show = Show captions
studio-captions-style = Style
studio-captions-subtitle = Subtitle
studio-captions-highlight = Highlight
studio-captions-position = Position
studio-captions-top = Top
studio-captions-middle = Middle
studio-captions-bottom = Bottom
studio-captions-colors = Colors
studio-captions-words = Words
studio-captions-spoken = Spoken word in its own color
studio-captions-panel = Panel behind the words
studio-captions-save = Save as Subtitles
studio-captions-srt = SRT…
studio-captions-vtt = VTT…
studio-captions-srt-help = Save as an SRT file, which most players and sites take
studio-captions-vtt-help = Save as a WebVTT file, for web pages
studio-captions-saved = Saved as { $name }.
studio-captions-not-saved = The subtitles were not saved: { $reason }.
studio-captions-none = There are no captions in this video to save.
studio-captions-from-sound = Captions from the Sound
studio-captions-again = Make Again…
studio-captions-again-title = Make Captions Again
studio-captions-again-loses = The sound is listened to again, and the new words replace these.
studio-captions-again-loses-words = { $words ->
    [one] The new words replace these, with the word you corrected.
   *[other] The new words replace these, with the { $words } words you corrected.
}
studio-captions-not-heard = Not listened to yet: { $names }
studio-captions-listen = Listen
studio-captions-download-and-listen = Download { $size } and Listen
studio-captions-no-sound = This video has no sound to make captions from.
studio-captions-no-words = No speech was found.
studio-captions-processor = This computer's processor is too old to make captions: it lacks AVX2.
studio-captions-offline = The download can't get through. Check your connection and try again.
studio-captions-server = The server did not send the speech model. Try again later.
studio-captions-no-space = The speech model needs { $needed } and the disk has { $free } free.
studio-captions-wrong-model = What was downloaded is not the speech model. Try again.
studio-captions-downloading-already = This speech model is already being downloaded. Try again when that is done.
studio-captions-not-kept = The speech model was not saved: { $reason }.
studio-captions-bad-model = The speech model can't be used. Try again, or choose another quality.
studio-captions-no-memory = There is not enough free memory for this quality. Choose a faster one.
studio-captions-needs = Making captions needs { $tool }, which is not installed.
studio-captions-listening-already = Captions are already being made for this video.
studio-captions-source-changed = The video changed while it was listened to. Try again.
studio-captions-app-replaced = easyshot was updated. Start it again to make captions.
studio-captions-failed = The captions were not made: { $reason }.

## Inspector: the words of the video

studio-script-shown = What to change
studio-script-look = Look
studio-script-a11y = What is said in the video
studio-script-find = Find
studio-script-with = Replace with
studio-script-place = { $at } of { $of }
studio-script-places = { $places ->
    [one] 1 place
   *[other] { $places } places
}
studio-script-none = None
studio-script-previous = Previous place
studio-script-next = Next place
studio-script-case = Match case
studio-script-replace = Replace
studio-script-replace-all = Replace All
studio-script-correct = Correct…
studio-script-correct-a11y = What was said
studio-script-delete = Delete
studio-script-delete-help = Cut the chosen words out of the video
studio-script-none-chosen = Drag over words
studio-script-chosen = { $words ->
    [one] 1 word
   *[other] { $words } words
}
studio-script-cut = { $words ->
    [one] Cut out here: { $said }
   *[other] { $words } words cut out here: { $said }
}
studio-script-nothing = No words are left in the video. Undo brings back what you cut.
