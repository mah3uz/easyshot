## Shell surfaces: tray popover, settings window, media gallery, onboarding.
## Shortcuts are passed in as { $shortcut }. Some platform wording still needs adapting to Linux.

-app-name = easyshot

## Tray popover
tray-title = { -app-name }
tray-region = Region
tray-screen = Screen
tray-window = Window
tray-record = Record
tray-record-missing = Record (install wf-recorder)
tray-scrolling = Scrolling Capture
tray-ocr = OCR
tray-pick-color = Pick Color
tray-recent = Recent Captures
tray-recent-screenshots = Screenshots
tray-recent-recordings = Recordings
tray-recent-screenshots-empty = No screenshots yet
tray-recent-recordings-empty = No recordings yet
tray-gallery = Media Gallery
tray-unpin-all = Unpin All Windows
tray-settings = Settings
tray-quit = Quit
tray-agent-until = Agent access until { $time } — Revoke
tray-agent-session = Agent access until logout — Revoke
tray-agent-always = Agent access always — Revoke
tray-version = Version { $version }
tray-recording = Recording { $elapsed }
tray-recording-paused = Paused { $elapsed }
tray-record-stop = Stop Recording
tray-record-pause = Pause
tray-record-resume = Resume
tray-record-restart = Restart
tray-record-discard = Discard

## Settings: chrome
settings-nav-home = Home
settings-nav-group-settings = Settings
settings-nav-general = General
settings-nav-capture = Capture
settings-nav-overlay = Overlay
settings-nav-recording = Recording
settings-nav-shortcuts = Shortcuts
settings-nav-agents = Agents
settings-nav-sharing = Sharing
settings-nav-group-app = { -app-name }
settings-nav-about = About

## Settings: Home
home-header-capture = Capture
home-link-shortcuts = Shortcuts
home-header-recent = Recent
home-link-gallery = Media Gallery
home-group-setup = Setup
home-tile-region = Region
home-tile-screen = Screen
home-tile-window = Window
home-tile-scrolling = Scrolling
home-tile-record = Record
home-tile-text = Text
home-tile-no-shortcut = No shortcut
home-tile-a11y = { $title } ({ $shortcut })
home-recent-empty-title = No captures yet
home-recent-empty-body = Screenshots and recordings you take appear here.
home-recent-open-a11y = Open { $name }

## Settings: General
general-startup = Startup
general-show-bar-at-launch = Show the capture bar at launch
general-appearance = Appearance
general-theme = Theme
general-theme-system = System
general-theme-light = Light
general-theme-dark = Dark
general-editors-fullscreen = Open editors in full screen
general-low-res-preview = Always use a low-resolution preview
general-low-res-preview-help = Very large screenshots always get one. Exports stay full quality.
general-saving = Saving
general-save-folder = Save folder
general-save-folder-choose = Choose…
general-save-folder-message = Choose where { -app-name } saves new screenshots and recordings.
general-autosave = Save screenshots automatically
general-autosave-on-help = Normal screenshots are saved here right away. Copying or dismissing the preview keeps the file.
general-autosave-off-help = Choose Save or Export when you want a file.
general-file-name = File name
general-copy-to-clipboard = Copy to the clipboard
general-copy-to-clipboard-help = Every new screenshot is ready to paste.
general-shutter-sound = Play a shutter sound
general-saving-footer = Capture & Copy, Edit, and Pin shortcuts skip automatic saving.
general-format = File Format
general-format-save-as = Save as
general-format-png = PNG
general-format-jpeg = JPEG
general-format-png-help = Keeps every pixel exactly as captured, the safer choice for text.
general-format-jpeg-help = Much smaller files. A little detail is lost every time one is saved.
general-format-quality = Quality
general-look = Default Look
general-look-no-background = No Background
general-look-reset-a11y = Reset Default Look
general-look-padding = Padding
general-look-corner-radius = Corner Radius
general-look-shadow = Shadow
general-look-footer = Background, padding, corner radius, and shadow for new screenshots and videos. Saved projects keep their own look.
general-recent = Recent Captures
general-recent-keep = Keep the last
general-recent-keep-help = Older captures move from the gallery to the Trash. Files saved to your folder and recordings stay.
general-recent-unlimited = Unlimited
general-recent-gallery = Media Gallery
general-recent-gallery-help = Browse saved screenshots, videos, and cloud share links.
general-recent-gallery-open-a11y = Open Media Gallery
general-restore = Restore Defaults…
general-restore-help = Restores this page and the default look. Your Recent Captures limit is kept.
general-restore-confirm = Restore Defaults

## Settings: Capture
capture-timer = Timer
capture-countdown = Countdown
capture-countdown-help = A moment to open a menu or hover something before the shot.
capture-timer-off = Off
capture-timer-seconds = { $seconds }s
capture-region = Region
capture-on-release = Capture as soon as I let go
capture-on-release-on-help = The shot is taken when you release the mouse.
capture-on-release-off-help = The area stays up with handles to adjust it. Return or a double-click takes the shot.
capture-preselect = Start with the last area selected
capture-preselect-on-help = Return captures it again. Scrolling capture and recording areas open with it too.
capture-preselect-off-help = Every selection starts empty. Capture Previous Region still uses your last area.
capture-selector-on = Show the selector on
capture-selector-on-pointer = The screen with the pointer
capture-selector-on-specific = A specific screen
capture-selector-screen = Screen
capture-selector-screen-stale = Disconnected screen (using the one with the pointer)
capture-footer-preselect = Your last area opens already selected. Press Return to capture it again, drag its handles to adjust it, or draw a new one. Space switches to window selection, and Escape cancels.
capture-footer-default = Draw an area, then press Return to capture it or drag its handles to adjust it. Space switches to window selection, and Escape cancels.
capture-after = After Capture
capture-open-editor = Open the editor straight away
capture-open-editor-help = Otherwise a preview card appears. Automatic saving follows General › Saving.
capture-keep-previews = Keep screenshot previews open
capture-keep-previews-help = Unsaved captures stay until you act on them. Saved ones follow Overlay › Hide After.
capture-restore-help = Keyboard shortcuts are not affected.

## Settings: Overlay
overlay-quick-setup = Quick Setup
overlay-layout = Layout
overlay-layout-standard = Standard
overlay-layout-sharing = Sharing
overlay-layout-minimal = Minimal
overlay-layout-standard-help = Keeps every action on the card.
overlay-layout-sharing-help = Puts cloud sharing in the center.
overlay-layout-minimal-help = Leaves out Pin, Edit, and Cloud Share; click the image to edit.
overlay-position = Screen position
overlay-position-bottom-right = Bottom Right
overlay-position-bottom-left = Bottom Left
overlay-card-size = Card size
overlay-card-size-small = Small
overlay-card-size-medium = Medium
overlay-card-size-large = Large
overlay-quick-setup-footer = Standard keeps every action. Sharing puts cloud sharing in the center. Minimal leaves out Pin, Edit, and Cloud Share; click the image to edit.
overlay-card-actions = Card Actions
overlay-card-actions-footer = Dismiss is always on, and at least one other action stays on.
overlay-action-copy = Copy
overlay-action-copy-help = Copies the image and closes the card.
overlay-action-save = Save / Show in Folder
overlay-action-save-help = Saves the capture; once auto-save has saved it, shows the file in its folder.
overlay-action-edit = Edit
overlay-action-edit-help = Opens the capture in the editor.
overlay-action-pin = Pin
overlay-action-pin-help = Pins the capture above your windows.
overlay-action-share = Cloud Share
overlay-action-share-help = Shares the capture as a link and copies the link while it uploads.
overlay-action-preview = Preview
overlay-action-preview-help = Opens the capture at full size in a light viewer; Space or Esc closes it.
overlay-action-delete = Delete
overlay-action-delete-help = Moves the capture and its edit files to the Trash, with Undo.
overlay-behavior = Behavior
overlay-always-show-actions = Always show actions
overlay-always-show-actions-help = Otherwise actions appear on hover or keyboard focus.
overlay-edge-margin = Edge Margin
overlay-hide-after = Hide After
overlay-hide-after-never = Never
overlay-behavior-footer = Choose Never to keep previews visible. Unsaved captures, sharing progress, errors, and finished links stay available until you act on them. Changes apply immediately.
overlay-restore-help = Resets only the overlay. Your captures, cloud links, and other settings are kept.

## Settings: Recording
recording-include = Include
recording-microphone = Microphone
recording-microphone-off = Off
recording-system-audio = System audio
recording-system-audio-help = The sound your computer is playing.
recording-cursor = Cursor
recording-cursor-help = Show the cursor in the video.
recording-keystrokes = Keystrokes
recording-keystrokes-help = Saves your clicks and shortcuts, never typed text, to input.json beside the video, for key badges and click effects in the video editor.
recording-keystrokes-state-off = Off: nothing reads your keyboard or mouse.
recording-keystrokes-state-working = On and working: { -app-name } can read your keyboard and mouse while it records.
recording-keystrokes-state-denied = On, but { -app-name } can’t read your keyboard and mouse yet. Add yourself to the input group with sudo usermod -aG input $USER, then log out and in.
recording-keystrokes-state-pending = On, but this session doesn’t have the input group yet. You were added to it: log out and in.
recording-keystrokes-state-not-built = On, but this build of { -app-name } can’t read the keyboard and mouse.
recording-include-footer = The recording bar offers the same choices right before you record.
recording-before = Before Recording
recording-countdown = Countdown
recording-countdown-help = Shown on screen before the capture begins.
recording-restore-help = Resets only recording. Your videos, projects, and other settings are kept.
recording-countdown-none = None
recording-countdown-seconds =
    { $count ->
        [one] { $count } second
       *[other] { $count } seconds
    }
recording-while = While Recording
recording-whole-screen-bar = Show the control bar when recording a whole screen
recording-whole-screen-bar-help = With a second monitor the bar goes there and stays out of the video. With one monitor it sits in the bottom-right corner and is recorded. Off, use the tray.
recording-after = After Recording
recording-open-editor = Open the editor when I stop
recording-open-editor-help = Otherwise a preview card appears with an Edit button.
recording-save-to-folder = Save to the save folder
recording-save-to-folder-help = Renders a video with the cursor and camera. Longer recordings take a while.
recording-export = Default Video Export
recording-export-fps = Frame rate
recording-export-fps-help = 60 fps keeps motion smoother. 30 fps renders faster.
recording-export-codec = Codec
recording-export-footer = New projects start from these, and exporting from the editor updates them.

## Settings: Shortcuts
shortcuts-group-general = General
shortcuts-group-screenshots = Screenshots
shortcuts-group-ocr-color = OCR & Color
shortcuts-group-recording = Screen Recording
shortcuts-group-deck = Capture Deck
shortcuts-group-image-tools = Image Tools
shortcuts-group-image-editing = Image Editing
shortcuts-group-video-editing = Video Editing
shortcuts-editor-footer = Available in this editor. Single keys work when you are not typing in a text field.
shortcuts-recorder-a11y = Record shortcut for { $title }
shortcuts-compositor = Compositor
shortcuts-syntax-hypr-lua = Hyprland, Lua config
shortcuts-syntax-hyprlang = Hyprland, hyprland.conf
shortcuts-syntax-sway = sway
shortcuts-syntax-niri = niri
shortcuts-compositor-help = { -app-name } keeps your keys in { $file } and never edits your compositor config. Add this line to the config yourself.
shortcuts-compositor-none = No bind helper for this compositor
shortcuts-compositor-none-help = Bind the commands below in your compositor’s own settings.
shortcuts-copy-line = Copy Line
shortcuts-include-a11y = Line to add to your compositor config
shortcuts-included = Included
shortcuts-not-found = Not found
shortcuts-include-failed = Couldn’t read your compositor config. { $error }
shortcuts-reload = Reload
shortcuts-reload-help = Reloads your compositor so it reads the keys file.
shortcuts-reload-failed = Couldn’t reload your compositor. { $error }
shortcuts-file-failed = Couldn’t write the keys file. { $error }
shortcuts-copied = Copied
shortcuts-check = Check
shortcuts-check-help = Reads your compositor’s current binds and marks the actions below.
shortcuts-check-summary =
    { $bound ->
        [one] { $bound } action bound
       *[other] { $bound } actions bound
    }, { $conflicts ->
        [one] { $conflicts } conflict
       *[other] { $conflicts } conflicts
    }
shortcuts-check-failed = Couldn’t read your binds. { $error }
shortcuts-status-bound = Bound
shortcuts-status-conflict = Used by { $command }
shortcuts-route = easyshot { $route }
shortcuts-global-footer-compositor = Your compositor runs these keys. Record one and { -app-name } writes it to the keys file.

## Settings: shortcut catalogue titles
shortcut-capture-bar = Capture & Recording Bar
shortcut-gallery = Open Media Gallery
shortcut-restore-last = Restore Last Capture
shortcut-pin-last = Pin Last Capture
shortcut-open-image = Open Image from File
shortcut-settings = Open Settings
shortcut-unpin-all = Unpin All Captures
shortcut-edit-clipboard = Edit Clipboard Image or Last Capture
shortcut-capture-region = Capture Region
shortcut-capture-fullscreen = Capture Fullscreen
shortcut-capture-window = Capture Window
shortcut-capture-previous = Capture Previous Region
shortcut-capture-timed = Capture Region with Timer
shortcut-capture-region-copy = Capture Region & Copy
shortcut-capture-region-save = Capture Region & Save
shortcut-capture-region-annotate = Capture Region & Annotate
shortcut-capture-region-pin = Capture Region & Pin
shortcut-capture-scroll = Scrolling Capture
shortcut-ocr = Capture Text
shortcut-ocr-single-line = Capture Text without Line Breaks
shortcut-color-picker = Pick Color
shortcut-record = Recording Options
shortcut-record-area = Record Area
shortcut-record-stop = Stop & Save Recording
shortcut-record-pause = Pause / Resume Recording
shortcut-record-restart = Restart Recording
shortcut-record-discard = Discard Recording
shortcut-deck-toggle = Hide / Show Capture Deck
shortcut-deck-save-all = Save All Captures
shortcut-deck-close-all = Close All Captures
shortcut-image-background = Background
shortcut-image-select = Select
shortcut-image-crop = Crop
shortcut-image-rectangle = Rectangle
shortcut-image-filled-rectangle = Filled Rectangle
shortcut-image-ellipse = Ellipse
shortcut-image-line = Line
shortcut-image-arrow = Arrow
shortcut-image-freehand = Freehand
shortcut-image-counter = Counter
shortcut-image-text = Text
shortcut-image-highlight = Highlight
shortcut-image-highlighter = Highlighter
shortcut-image-pixelate = Pixelate
shortcut-image-blur = Blur
shortcut-image-save = Save Image
shortcut-image-export = Export Image
shortcut-image-copy = Copy Image
shortcut-image-share = Share Image
shortcut-image-undo = Undo
shortcut-image-redo = Redo
shortcut-image-select-all = Select All
shortcut-image-delete = Delete Selection
shortcut-image-zoom-in = Zoom In
shortcut-image-zoom-out = Zoom Out
shortcut-image-fit = Zoom to Fit
shortcut-image-actual-size = Actual Size
shortcut-image-increase-size = Increase Size
shortcut-image-decrease-size = Decrease Size
shortcut-image-rotate-left = Rotate Left
shortcut-image-rotate-right = Rotate Right
shortcut-image-flip-horizontal = Flip Horizontal
shortcut-image-flip-vertical = Flip Vertical
shortcut-video-save = Save Project
shortcut-video-export = Export Video
shortcut-video-share = Share Video
shortcut-video-copy-frame = Copy Frame
shortcut-video-play = Play / Pause
shortcut-video-pause = Pause
shortcut-video-play-faster = Play, Then Faster
shortcut-video-back-five = Back 5 Seconds
shortcut-video-previous-frame = Previous Frame
shortcut-video-next-frame = Next Frame
shortcut-video-back-one = Back 1 Second
shortcut-video-forward-one = Forward 1 Second
shortcut-video-start = Go to Start
shortcut-video-end = Go to End
shortcut-video-previous-edit = Go to Previous Edit Point
shortcut-video-next-edit = Go to Next Edit Point
shortcut-video-in = Set Export Start
shortcut-video-out = Set Export End
shortcut-video-clear-range = Clear Export Start and End
shortcut-video-marker = Add or Name Marker
shortcut-video-split-tool = Split Tool
shortcut-video-cut = Split at Playhead
shortcut-video-cut-also = Split at Playhead, Second Key
shortcut-video-delete = Delete Selected
shortcut-video-move-earlier = Move Clip Earlier
shortcut-video-move-later = Move Clip Later
shortcut-video-select-all = Select All Clips
shortcut-video-snapping = Snapping
shortcut-video-undo = Undo
shortcut-video-redo = Redo
shortcut-video-zoom-in = Zoom Timeline In
shortcut-video-zoom-out = Zoom Timeline Out
shortcut-video-fit = Fit Timeline
shortcut-video-fit-also = Fit Timeline, Second Key
shortcut-video-crop = Crop Video
shortcut-video-inspector = Show Inspector
shortcut-video-add-zoom = Add Zoom
shortcut-video-add-blur = Add Blur
shortcut-video-add-highlight = Add Highlight
shortcut-video-add-menu = Open Add Menu
shortcut-video-duplicate = Duplicate
shortcut-video-rename = Rename
shortcut-video-find-words = Find in Words
shortcut-video-timeline = Show Timeline
shortcut-video-next-part = Next Part of the Window
shortcut-video-previous-part = Previous Part of the Window
shortcut-video-close = Close Window

## Settings: window and Home additions
settings-window-title = Settings
settings-config-error-title = config.toml can’t be read
settings-config-error = Line { $line }, column { $col }: { $message }. Changes stay in memory and the file is left as it is until you fix it.
settings-save-failed = Couldn’t save settings. { $error }
settings-restore-cancel = Cancel
home-setup-available = Available
home-setup-missing = Not available
home-setup-footer = What your compositor and installed tools offer. Run easyshot doctor for the details.
home-cap-overlay = Selection overlay
home-cap-overlay-help = Draws the area selector above every window.
home-cap-screen = Screen capture
home-cap-screen-help = Captures whole screens.
home-cap-window = Window capture
home-cap-window-help = Captures a single window, even when it is covered.
home-cap-shortcuts = Global shortcuts
home-cap-shortcuts-help = Capture keys that work from any app.
home-cap-recorder = Screen recording
home-cap-recorder-help = Records the screen or an area to a video.
home-cap-ocr = Text recognition
home-cap-ocr-help = Copies the text in a captured area.
home-cap-clipboard = Clipboard
home-cap-clipboard-help = Copies captures without opening a window first.
home-cap-tray = Tray icon
home-cap-tray-help = Keeps { -app-name } in the panel’s tray.
home-cap-pointer = Pointer position
home-cap-pointer-help = Opens the selector on the screen with the pointer.
home-cap-file-picker = File dialog
home-cap-file-picker-help = Chooses folders and images through the desktop’s file dialog.
general-save-folder-default = Pictures › Screenshots
general-recent-gallery-open = Open
recording-microphone-default = Default
recording-export-fps-value = { $fps } fps
recording-export-codec-h264 = H.264
recording-export-codec-hevc = HEVC
recording-export-codec-av1 = AV1
recording-export-codec-h264-help = Plays almost everywhere.
recording-export-codec-hevc-help = Smaller files at the same quality. Some players cannot open them.
recording-export-codec-av1-help = The smallest files. Older graphics cards and players may not support it.
recording-export-container = Container
recording-export-container-mkv = MKV
recording-export-container-mp4 = MP4
recording-export-container-mkv-help = A recording that stops unexpectedly can still be opened.
recording-export-container-mp4-help = Opens in more apps and on more websites.
recording-export-quality = Quality
recording-export-quality-medium = Medium
recording-export-quality-high = High
recording-export-quality-very-high = Very High
recording-export-quality-ultra = Ultra
recording-recorder = Recorder
recording-recorder-help = Auto picks the best one installed.
recording-recorder-auto = Auto
recording-recorder-gsr = GPU Screen Recorder
recording-recorder-wf = wf-recorder
recording-recorder-portal = Desktop portal
about-version-short = Version { $version }
about-onboarding = Onboarding
about-onboarding-help = Walk through capturing, recording, and editing again.
about-onboarding-button = Show Onboarding Again
about-packaging-footer = Updates come from your distribution’s packages. Your captures never leave this computer unless you share them.

## Settings: Sharing
sharing-using-free = Shares use { -app-name } Free
sharing-using-bucket = Shares use your bucket { $name }
sharing-days = Keep shares for
sharing-days-1 = 1 day
sharing-days-3 = 3 days
sharing-days-7 = 7 days
sharing-unlisted = Share links are unlisted, not private: anyone who has a link can open it.
sharing-terms = Terms
sharing-terms-a11y = Open the terms of the free share service
sharing-bucket-group = Own bucket
sharing-endpoint = Endpoint
sharing-endpoint-prompt = https://s3.example.com
sharing-bucket = Bucket
sharing-bucket-prompt = my-bucket
sharing-region = Region
sharing-region-prompt = auto
sharing-public-url = Public URL
sharing-public-url-prompt = https://share.example.com
sharing-prefix = Folder prefix
sharing-prefix-prompt = Optional
sharing-access-key-id = Access key ID
sharing-secret-key = Secret access key
sharing-keys = Keys
sharing-keys-checking = Looking for saved keys…
sharing-keys-in-keyring = Saved in your keyring.
sharing-keys-in-file = Saved in a private file in { $folder }, as no keyring is running.
sharing-keys-replace = Replace
sharing-keys-remove = Remove Keys
sharing-keys-footer = Region is auto for Cloudflare R2. Keys are kept in your keyring, or in a private file in { $folder } when no keyring is running, and are never shown again once saved.
sharing-keys-incomplete = Enter both the access key ID and the secret access key.
sharing-keys-keyring-failed = The keyring refused the keys. Unlock it and save again.
sharing-keys-not-saved = The keys could not be saved.
sharing-keys-not-removed = The keys could not be removed.
sharing-save = Save
sharing-test = Test Connection
sharing-test-help = Uploads a small file and reads it back from the public URL.
sharing-test-running = Testing…
sharing-test-works = Works. Shares can go to this bucket.
sharing-test-credentials = The bucket refused the keys. Check the access key ID and secret.
sharing-test-bucket = The bucket was not found or refused the upload. Check its name, region and endpoint.
sharing-test-public-url = The public URL does not serve the uploaded file. Check the public URL.
sharing-test-network = The bucket could not be reached. Check the endpoint and your connection.
sharing-test-not-configured = Fill in the endpoint, bucket, region, public URL and keys, then save.
sharing-test-keyring = The keyring could not be read. Unlock it and try again.
sharing-test-failed = The test failed unexpectedly. Try again.

## Settings: About
about-title = { -app-name }
about-logo-a11y = { -app-name } logo
about-tagline = One app for the whole screen. Capture, record, and edit on your computer.
about-tour = Tour
about-open-source = Open Source
about-website = Website
about-website-help = Guides, news and downloads.
about-website-link = easyshot.site
about-source = Source code
about-source-help = Browse the code and every release.
about-source-link = View on GitHub
about-feedback = Feedback
about-feedback-help = Report a bug or suggest a feature.
about-feedback-link = Open an Issue
about-license-footer = { -app-name } is free and open source under the MIT license. If it saves you time, a star on GitHub helps others find it.

## Settings: permission rows (shared by Home, Shortcuts and onboarding)
perm-input-monitoring = Input Monitoring
perm-input-monitoring-help = Precise cursor effects and shortcut overlays. Never plain typing.

## Media Gallery
gallery-section-local = Library
gallery-section-cloud = Cloud Shares
gallery-all-media = All Media
gallery-screenshots = Screenshots
gallery-videos = Videos
gallery-sidebar-a11y-local = Local { $title }
gallery-sidebar-a11y-cloud = Cloud { $title }
gallery-search-prompt = Search media
gallery-view-help = Gallery view
gallery-sort-help = Sort media
gallery-refresh-help = Refresh media
gallery-sort-name = Name
gallery-sort-kind = Kind
gallery-sort-name-reversed = Name, Z to A
gallery-sort-kind-reversed = Kind, Videos First
gallery-sort-largest = Largest First
gallery-sort-smallest = Smallest First
gallery-sort-newest = Newest First
gallery-sort-oldest = Oldest First
gallery-column-name = Name
gallery-column-date = Date Created
gallery-column-size = Size
gallery-column-dimensions = Dimensions
gallery-column-kind = Kind
gallery-kind-screenshot = Screenshot
gallery-kind-video = Video
gallery-status-count =
    { $count ->
        [one] { $count } item
       *[other] { $count } items
    }
gallery-status-selected = { $count } selected
gallery-bytes-kb = { $size } KB
gallery-bytes-mb = { $size } MB
gallery-bytes-gb = { $size } GB
gallery-group-today = Today
gallery-group-yesterday = Yesterday
gallery-group-week = Past Week
gallery-group-month-pattern = MMMM yyyy
gallery-select-a11y = Select { $title }
gallery-more-help = More actions
gallery-more-select-all = Select All
gallery-more-delete-all = Delete All…
gallery-more-remove-expired = Remove Expired Links…
gallery-bulk-copy = Copy
gallery-bulk-copy-links = Copy Links
gallery-bulk-delete = Delete
gallery-bulk-clear = Clear selection
gallery-bulk-menu-copy = Copy { $count } Items
gallery-bulk-menu-trash = Move { $count } Items to Trash…
gallery-bulk-menu-delete-cloud = Delete { $count } Cloud Shares…
gallery-preview-a11y = Preview of { $title }
gallery-preview-close = Close preview
gallery-clear-search = Clear Search
gallery-rename-title = Rename screenshot
gallery-rename-message = The gallery shows this name. The file on disk keeps its own.
gallery-rename-confirm = Rename
gallery-item-help = { $title } — Double-click to open. Right-click for actions.
gallery-item-help-unavailable = { $title } — Local source unavailable for editing.
gallery-share-expires-days = Expires in { $days ->
        [one] { $days } day
       *[other] { $days } days
    }
gallery-share-expires-hours = Expires in { $hours ->
        [one] { $hours } hour
       *[other] { $hours } hours
    }
gallery-share-left-days = { $days ->
        [one] { $days } day left
       *[other] { $days } days left
    }
gallery-share-left-hours = { $hours ->
        [one] { $hours } hour left
       *[other] { $hours } hours left
    }
gallery-share-expired = Expired
gallery-share-live = Shared
gallery-share-a11y = Cloud share: { $state }
gallery-menu-open = Open
gallery-menu-edit = Edit
gallery-menu-open-studio = Open in Studio
gallery-menu-continue-editing = Continue Editing
gallery-mark-edited = Edited
gallery-mark-edited-a11y = Edited in the Studio
gallery-menu-rename = Rename…
gallery-menu-copy = Copy
gallery-menu-save = Save to Folder…
gallery-menu-reveal = Show in Folder
gallery-menu-copy-link = Copy Link
gallery-menu-link-copied = Link Copied
gallery-menu-open-link = Open Link
gallery-menu-copy-file-link = Copy File Link
gallery-menu-trash = Move to Trash
gallery-menu-delete-cloud = Delete Cloud Share…
gallery-menu-remove-expired = Remove Expired Link
gallery-menu-a11y = Actions for { $title }
gallery-trash-many-title = Move { $count } items to Trash?
gallery-trash-all-title = Move everything in the library to Trash?
gallery-trash-all-screenshots-title = Move all screenshots to Trash?
gallery-trash-all-videos-title = Move all videos to Trash?
gallery-trash-found-title = Move everything found for “{ $query }” to Trash?
gallery-trash-many-message =
    { $count ->
        [one] { $count } item, { $size }, and its edit files will move to Trash. Existing cloud shares stay online.
       *[other] { $count } items, { $size }, and their edit files will move to Trash. Existing cloud shares stay online.
    }
gallery-error-trash =
    { $count ->
        [one] Couldn’t move { $count } item to the Trash. { $error }
       *[other] Couldn’t move { $count } items to the Trash. { $error }
    }
gallery-trash-open-in-studio = It is open in the Studio. Close it there first.
gallery-trash-agent-editing = An agent is editing it. Try again when the agent is done.
gallery-trash-confirm = Move to Trash
gallery-delete-cloud-alert-title = Delete this cloud share?
gallery-delete-cloud-alert-message = The shared copy of “{ $title }” will be permanently deleted and its link will stop working. Local files stay on your computer.
gallery-delete-cloud-confirm = Delete Cloud Share
gallery-delete-cloud-many-title =
    { $count ->
        [one] Delete { $count } cloud share?
       *[other] Delete { $count } cloud shares?
    }
gallery-delete-cloud-many-message = The shared copies will be permanently deleted and their links will stop working. Expired links are removed from the list. Local files stay on your computer.
gallery-delete-cloud-many-confirm = Delete Cloud Shares
gallery-remove-expired-title =
    { $count ->
        [one] Remove { $count } expired link?
       *[other] Remove { $count } expired links?
    }
gallery-remove-expired-message = They no longer open for anyone. Local files stay on your computer.
gallery-remove-expired-confirm = Remove Links
gallery-deleting = Deleting…
gallery-error-missing = This file was moved or deleted. Refresh the gallery.
gallery-error-project-no-video = A Studio project is not a video file. Open it in the Studio and export it first.
gallery-error-open-link = Couldn’t open the link. Try again or copy it.
gallery-error-copy-link = Couldn’t copy the link. Try again.
gallery-error-delete-share = Couldn’t delete the cloud share. { $error }
gallery-error-storage-mismatch = This link belongs to different cloud storage. Select its original R2 settings in Settings > Sharing, then retry.
gallery-empty-local-title = No saved media yet
gallery-empty-local-body = Save a screenshot or finish a recording, then refresh.
gallery-empty-cloud-title = No cloud shares yet
gallery-empty-cloud-body = Share a screenshot or video from its editor to see it here.
gallery-empty-search-title = No matching media
gallery-empty-search-body = Try another name or media type.
gallery-window-title = Media Gallery
gallery-view-icons = Icons
gallery-view-list = List
gallery-size = Preview size
gallery-size-value = { $size } pixels
gallery-size-help = Preview size. Ctrl+scroll over the grid or press Ctrl+plus and Ctrl+minus; Ctrl+0 resets it.
gallery-banner-dismiss = Dismiss
gallery-cancel = Cancel
gallery-date-pattern = MMM d, yyyy
gallery-date-full-pattern = MMM d, yyyy, HH:mm

## Home window
home-window-title = { -app-name }
preview-window-title = { $name }
home-window-tabs = Sections
home-window-gallery = Media Gallery
home-window-settings = Settings
home-window-open = Open…
home-window-open-tip = Open an image or video from your computer

## The Studio's start window
studio-start-title = Easy Studio
studio-start-recent = Recent
studio-start-open = Open Video…
studio-start-open-tip = Open a video from your computer (Ctrl+O)
studio-start-record = Record Screen
studio-start-record-tip = Choose what to record, then edit it here
studio-start-empty-title = No videos yet
studio-start-empty-body = Record the screen, or open a video. You can also drop one here.
studio-start-empty-body-no-chooser = Record the screen, or drop a video here.
studio-start-age-now = Just now
studio-start-age-minutes =
    { $minutes ->
        [one] { $minutes } minute ago
       *[other] { $minutes } minutes ago
    }
studio-start-age-hours =
    { $hours ->
        [one] { $hours } hour ago
       *[other] { $hours } hours ago
    }
studio-start-age-days =
    { $days ->
        [one] { $days } day ago
       *[other] { $days } days ago
    }

## Onboarding
onboarding-step1-title = Capture anything on your screen
onboarding-step1-subtitle = Screenshots and recordings, polished and ready to share.
onboarding-step2-title = Your desktop
onboarding-step2-subtitle = What { -app-name } can use on this desktop. The first two are required; everything else adds a feature.
onboarding-step3-title = Choose where screenshots go
onboarding-step3-subtitle = Every capture opens in a preview first. Keep a copy in your folder, or save only when you choose.
onboarding-step4-title = Try it now
onboarding-step4-subtitle = Take a screenshot and watch it land here.
onboarding-bullet-capture = Press { $shortcut } to capture an area
onboarding-bullet-capture-unbound = Capture an area from the capture bar
onboarding-bullet-annotate = Add arrows, text, and a soft background
onboarding-bullet-record = Record your screen with zoom and 3D shots
onboarding-bullet-tray = Find everything in the easyshot icon in your tray
onboarding-autosave = Save screenshots automatically
onboarding-autosave-on-help = Each new screenshot is saved to your folder right away.
onboarding-autosave-off-help = Choose Save or Export when you want a file.
onboarding-save-folder = Save folder
onboarding-save-folder-choose = Choose…
onboarding-practice-done = Nice. Your screenshot is ready in the floating preview.
onboarding-practice-hint-shortcut = Press { $shortcut }, then drag across any part of your screen.
onboarding-practice-hint-button = Click Capture an Area, then drag across any part of your screen.
onboarding-practice-thumbnail-a11y = Your screenshot
onboarding-practice-capture = Capture an Area
onboarding-practice-open = Open a Practice Image
onboarding-step-a11y = Step { $n } of { $total }
onboarding-skip = Skip
onboarding-back = Back
onboarding-continue = Continue
onboarding-done = Done
onboarding-check-ready = Ready
onboarding-check-missing = Missing
onboarding-check-required = Required
onboarding-check-capture = Screen capture
onboarding-check-capture-help = Takes screenshots of your screens and windows.
onboarding-check-capture-fix = Your compositor needs wlr-screencopy or ext-image-copy-capture. Hyprland, sway and niri have them.
onboarding-check-layer-shell = Selection overlay
onboarding-check-layer-shell-help = Draws the region selector above every window.
onboarding-check-layer-shell-fix = Your compositor needs wlr-layer-shell. Hyprland, sway and niri have it.
onboarding-check-clipboard = Background clipboard
onboarding-check-clipboard-help = Copies captures without opening a window.
onboarding-check-clipboard-fix = Copying works only while an { -app-name } window has focus. A compositor with ext-data-control or wlr-data-control removes the limit.
onboarding-check-tray = Tray icon
onboarding-check-tray-help = Keeps the { -app-name } menu one click away.
onboarding-check-tray-fix = Start a tray, such as the one in waybar, then reopen { -app-name }.
onboarding-check-recorder = Screen recording
onboarding-check-recorder-help = Records your screen with gpu-screen-recorder.
onboarding-check-recorder-fix = Install gpu-screen-recorder, then reopen { -app-name }.
onboarding-check-ocr = Text recognition
onboarding-check-ocr-help = Copies the text in a capture with tesseract.
onboarding-check-ocr-fix = Install tesseract and a language pack, such as tesseract-data-eng.
onboarding-step-shortcuts-title = Set your shortcuts
onboarding-step-shortcuts-subtitle = Pick keys for the capture commands. You can change them later in Settings.
onboarding-shortcuts-portal = Your desktop asks you to confirm the shortcuts the first time { -app-name } starts.
onboarding-shortcuts-none = Bind the commands in your compositor’s own settings, for example “easyshot capture region”.
onboarding-shortcuts-none-free = No free key
onboarding-shortcuts-use = Use These Shortcuts
onboarding-shortcuts-saved = Saved
onboarding-shortcuts-include = Add one line to your compositor config
onboarding-shortcuts-include-help = { -app-name } keeps your keys in { $file } and never edits your compositor config.

crash-notice-title = { -app-name } stopped unexpectedly
crash-notice-body = A crash report was saved on this computer. It is never sent anywhere.
crash-notice-open = Open crash report

agents-enabled = Let programs use easyshot
agents-enabled-help = Programs you run, such as AI agents, can list your screens and windows and capture them with easyshot agent. Off until you turn it on.
agents-asking = Asking
agents-consent = Ask first
agents-consent-help = Once asks the first time in a session and remembers your answer for as long as you choose.
agents-consent-once = Once
agents-consent-always-ask = Every time
agents-consent-never-ask = Never
agents-consent-once-help = Asks at the first request, then remembers your answer for as long as you choose.
agents-consent-always-ask-help = Asks at every request. Each answer covers that request only.
agents-consent-never-ask-help = Never asks. Every request is allowed.
agents-grant-until = Allowed until { $time }
agents-grant-session = Allowed until you log out
agents-grant-always = Always allowed
agents-grant-none = Not allowed right now
agents-grant-help = What you chose the last time easyshot asked.
agents-revoke = Revoke
agents-scope = What programs may capture
agents-scope-outputs = Screens
agents-scope-windows = Windows, by app id
agents-scope-outputs-placeholder = Every screen
agents-scope-windows-placeholder = Every window
agents-scope-footer = Separate names with commas. Leave a field empty to allow every screen or window.
agents-redact = Hide secrets in returned images
agents-redact-help = Covers passwords and keys a program could read in a capture.
agents-keep-captures = Keep agent captures in the gallery
agents-keep-captures-help = When off, agent captures are not added to your library or history. They are written to a cache folder that is emptied when easyshot starts.
agents-log = Recent actions
agents-log-footer = Newest first. The full list is in the easyshot.agent file.
agents-log-empty = No program has used easyshot yet.
agents-log-ok = Done
agents-log-denied = Refused
agents-log-off = Access off
agents-log-pid = Process { $pid }
agents-log-unknown = Unknown
agents-cli-help = Programs ask with easyshot agent; run easyshot agent --help to see what they can do.
