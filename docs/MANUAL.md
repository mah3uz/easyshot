# easyshot manual

**easyshot is early software.** It runs end to end and has been
used on Hyprland. sway has been run only headless, and niri has not been run. Expect rough
edges, and report what you find.

easyshot takes screenshots and screen recordings on Linux/Wayland, lets you annotate them,
and keeps a history.

## What it needs

easyshot needs a Wayland compositor and a few common tools, some of them only for one feature.

- A Wayland compositor. easyshot targets Hyprland 0.57+, sway 1.12 and niri 26.04. Any
  compositor with layer-shell and a capture protocol should work for basic capture.
  river, labwc and COSMIC have not been tried; KDE and GNOME are not supported.
- ffmpeg for exporting and trimming recordings and for video thumbnails.
- To play videos in the trim viewer and Easy Studio: GStreamer's good plugins
  (`gst-plugins-good`) and the `gst-libav` H.264 decoder.
- For Easy Studio: ffmpeg, and a graphics card with a working driver. Captions need a processor
  with AVX2.
- For a window recording made from the window's own frames: GStreamer's good plugins, the bad
  plugins' H.264 parser (`gst-plugins-bad-libs`) and an H.264 encoder (x264 from
  `gst-plugins-ugly`, or NVENC or VA-API from the bad plugins), plus the Opus encoder
  (`gst-plugins-base`) for its sound. Without
  one, window recordings record the window's area on screen; `easyshot doctor` says which
  applies.
- Tesseract for reading text (OCR). Without it, OCR still reads QR codes; when the region
  has none, it shows "Text recognition needs Tesseract" and how to install it.
- gpu-screen-recorder or wf-recorder for recording; easyshot uses gpu-screen-recorder when
  both are installed. Without one, the tray's Record item is greyed out and reads "Record (install wf-recorder)", the
  capture bar's Recording button is greyed out with the same hint, and every other way to
  start a recording (shortcut, `easyshot record`, link) answers at
  once with "No screen recorder is installed" and the install hint, before anything is
  selected or frozen.

`easyshot doctor` reports what your compositor and tools provide.

## Installing it

On Arch Linux there are two AUR packages: `easyshot`, which builds the release from source,
and `easyshot-bin`, which installs the prebuilt release. They conflict with each other, so
install one.

### Other distributions

One line installs the latest release for every user, under `/usr/local`:

```
curl -fsSL https://easyshot.site/install.sh | sh
```

It downloads the release for Linux on x86_64, checks it against `SHA256SUMS`, and installs it
through sudo or doas, which ask for your password. If [minisign](https://jedisct1.github.io/minisign/)
is installed, it first checks the signature on `SHA256SUMS`; if not, it says so and checks the
checksum only. If any check fails, nothing is installed. Then it starts `easyshot.service`
for you; every other user runs `systemctl --user enable --now easyshot.service` once.
It needs curl or wget, tar, gzip, sha256sum and bash.

Add options after `sh -s --`:

```
curl -fsSL https://easyshot.site/install.sh | sh -s -- --user
curl -fsSL https://easyshot.site/install.sh | sh -s -- --uninstall
```

`--user` (or `--local`) installs for you only, under `~/.local`, without sudo; put
`~/.local/bin` on your `PATH`. `--uninstall` removes what the same kind of install put there;
add `--user` to remove a `--user` install. `EASYSHOT_VERSION=0.1.0` before `sh` installs that
release instead of the latest.

To install by hand instead: every release carries a prebuilt tarball and an install script. Download
`easyshot-VERSION-x86_64-unknown-linux-gnu.tar.gz`, `SHA256SUMS` and `SHA256SUMS.minisig`
from the [releases page](https://github.com/mah3uz/easyshot/releases/latest), then check
them with [minisign](https://jedisct1.github.io/minisign/) and extract:

```
minisign -Vm SHA256SUMS -P RWRZb1Z2R8olADDs9ZWFvon7YercRduazJtfJoN3vltGVOU8I7zXuZE5
sha256sum -c --ignore-missing SHA256SUMS
tar xzf easyshot-VERSION-x86_64-unknown-linux-gnu.tar.gz
cd easyshot-VERSION-x86_64-unknown-linux-gnu
```

Then install it for every user, under `/usr/local`, or for yourself only, under `~/.local`:

```
sudo ./install.sh
./install.sh --user
```

`PREFIX=/usr ./install.sh` picks another prefix, and `DESTDIR` stages the files for a
package. For your own install, the script enables and starts `easyshot.service`. For a
system-wide install, each user runs `systemctl --user enable --now easyshot.service` once.
Put `~/.local/bin` on your `PATH` if you installed with `--user`.

The tarball holds easyshot only. Install the packages listed in [What it needs](#what-it-needs)
yourself: GStreamer and its plugins, ffmpeg, and, if you want them, Tesseract and a screen
recorder.

To remove it, run `./install.sh --uninstall` (with `--user` or `sudo`, as you installed) from
the same directory. It deletes only the files it installed; your captures and settings stay.

Installing the package enables `easyshot.service` for every user and starts it for each user
who is logged in. Updating or reinstalling it restarts the daemon where it is running and
leaves a stopped one stopped. Removing the package stops it.

## Running it

easyshot runs as one background program, the daemon, started by a systemd user unit
(`easyshot.service`), by D-Bus activation or by XDG autostart. Commands like `easyshot capture region` talk to
it, and start it if it is not running.

With the package installed, the daemon starts with each graphical session of a regular
user; it does not start for a display manager's login screen. To stop it from
starting for your user only, run `systemctl --user mask --now easyshot.service`; a plain
`disable` does not override the package's enable for all users. `systemctl --user unmask
easyshot.service` undoes it. Without the package, the first command you run starts the daemon
through D-Bus activation, and `systemctl --user enable --now easyshot.service` keeps it
running for the whole session. The package adds two entries to your application menu: Easyshot
opens the Home window, and your file manager offers it for PNG, JPEG, GIF, MP4, WebM, MKV and MOV
files; Easy Studio opens the [video editor](#easy-studio), and is offered for MP4, WebM, MKV and MOV
files. It also registers `easyshot://` links, which open through `easyshot open`.

easyshot cannot register global keyboard shortcuts for you on Hyprland or wlroots
compositors. You bind keys in your own compositor config to call `easyshot <command>`.
easyshot sets no global key by default, so none clashes with your own binds: you choose each
key in Settings > Shortcuts, or accept the suggestions in the first-run step "Set your
shortcuts" (Print, Shift+Print, Alt+Print and Ctrl+Print where your compositor leaves them
free, otherwise a Super+Shift key). easyshot keeps the chosen keys in its own binds file in
`~/.config/easyshot/` and rewrites it whenever they change, and brings the file up to date when it
starts, keeping your keys; it never edits your compositor
config. You add one line to that config yourself, once:

| Compositor | Binds file | Line to add |
|---|---|---|
| Hyprland, Lua config | `binds.lua` | `pcall(require, "~/.config/easyshot/binds")` |
| Hyprland, `hyprland.conf` | `binds.conf` | `source = ~/.config/easyshot/binds.conf` |
| sway | `binds.conf` | `include ~/.config/easyshot/binds.conf` |
| niri (26.04 or later) | `binds.kdl` | `include optional=true "~/.config/easyshot/binds.kdl"` |

Settings > Shortcuts shows the line for your compositor with Copy Line, and Check reads your
compositor config, and the files it includes directly, and shows Included or Not found. sway
reads the file only on reload, so Settings has a Reload button that runs `swaymsg reload`;
Hyprland and niri reload when the file changes. In sway, put the line after your own binds,
and on niri after your `binds { }` block, so easyshot's keys win a clash. Every command in the
file is one `easyshot --help` lists. On Hyprland the file also holds a window rule that floats
and centres the card Preview window instead of tiling it.

On a desktop where easyshot can write no binds file, it uses the desktop's global-shortcuts
portal instead, when there is one, and your desktop asks you to confirm the shortcuts the
first time easyshot starts. The binds file always comes first where it can be written.

## Capturing

Take an area, a window, the whole screen or a scrolling page, at once or after a countdown.

- **Region.** The screen freezes, you drag a selection, and you can adjust it. The previous
  area is preselected. Space switches to window mode.
- **Previous.** Captures the last target again: the same area, the same display, or the
  same window if it is still open. If that window has closed, a toast says so and nothing is
  captured.
- **Fullscreen.** The output under the pointer.
- **Window.** Hover highlights a window; click to capture it.
- **Timed.** Works with region, window and fullscreen. You pick first on the frozen screen,
  then a countdown runs, then easyshot takes a fresh frame of what you picked, so a menu or
  hover you open during the countdown is in the shot. From the command line, add `--timed`
  for the self-timer setting (3 seconds unless you change it) or `--timed N` for N seconds,
  1 to 60. On the capture bar, the timer button sets Off, 3, 5 or 10 seconds for Area,
  Fullscreen and Window.
- **Text (OCR).** Reads text from a region, with or without line breaks, and reads QR
  codes, which works without Tesseract.
- **Colour picker.** Copies the colour as `#RRGGBB`.
- **Scrolling capture.** Draw the region to scroll; press Space to pick a window instead, or
  Shift-click the capture bar's Scroll button to start on the window picker (Space there
  draws a region). You scroll, or Auto Scroll scrolls for you, and easyshot joins
  what scrolls into view into one tall image, up to 30000 pixels. A bar under the area shows the
  size so far, with Stop and, where your compositor allows it, Auto Scroll, which scrolls for
  you and stops at the end of the page. Scrolling by hand works with the wheel, a touchpad
  or the keyboard, wherever the pointer is. Between steps Auto Scroll moves the pointer onto
  the capture bar, so the pointer and the hover effects under it stay out of the image. A preview beside the area shows the image as it
  grows. Press the scrolling-capture shortcut again to stop. Escape does not cancel it; use
  the ✕ on the bar. If the area fills the whole screen, the bar sits over it and is captured.
  A bar that stays put while the page scrolls appears once: a menu bar at the top of the
  image, a bar along the bottom at its end. Each part of the page is taken from the first
  frame that showed it. A see-through top bar that appears only after you start scrolling is
  left out. A strip at either side that does not scroll with the page, such as a code
  editor's minimap or a side panel, keeps what the first frame showed; below that
  it shows only its background colour. A scrollbar at the right edge is cut off the saved
  image, so the image is narrower by its width; a scrollbar that hides until you scroll may
  not be found, and then stays. A heading or picture that reaches into such a strip is
  kept whole, and a background that stays still behind the page is not taken for a strip.
  Content that animates, whether it scrolls by or stays in place, is left out when frames are
  matched. When an Auto Scroll step does not join, it goes back half way and tries
  again, never further.
- **Variants.** Region capture also comes as "& Copy", "& Save", "& Annotate" and "& Pin".

One capture runs at a time, and a request never waits for another to finish. Key binds,
the command line, the tray, the capture bar and `easyshot://` links all follow this:

- While you are still picking (selecting an area, a window, a colour or text), another mode
  takes over on the same frozen screen: from region to window, for example, without a second
  freeze. Fullscreen takes the frozen screen under the pointer, and Previous closes the
  picker and captures the previous target. The mode the picker shows closes it.
- Once a capture is under way (a timed capture's countdown, a recording's start delay, a scrolling
  capture, or saving and processing), a new one is refused and a toast says "A capture is in progress". The
  scrolling-capture shortcut still stops a running scrolling capture.
- Screenshots work while a recording runs.
- The capture bar's area recording picks its area like any other capture: another mode
  takes it over, and the region mode closes it.

The screen always freezes during a capture. There is no option to turn that off.

## After a capture

Each capture lands as a card in a corner of the screen, where you can copy, save, edit, pin or
share it.

Depending on your settings, easyshot plays a shutter sound (Settings, General, "Play a
shutter sound"; only builds with the `sound` feature make it), saves the file, copies it, and
opens the editor. Each capture also appears as a card in a floating preview deck:

- up to 5 cards, stacked in the corner: the newest in front, up to two older ones peeking out
  above it, and a badge with the number of cards. Hover the stack and it fans out into a
  column, so you can reach every card; move the pointer away and it folds back;
- hover actions in slots you can configure; on a card that auto-save has already saved, Save
  becomes Show in Folder, which opens your file manager on the saved file;
- Settings › Overlay › Card Actions chooses which actions a card shows: Copy, Save / Show in
  Folder, Edit, Pin, Cloud Share, Preview and Delete. Cloud Share opens the share popover (see
  Sharing). Dismiss is always there, and at least one other action stays on. Preview and Delete are off at first; with them on, Preview sits at
  the top middle of the card and Delete at the bottom middle. In `config.toml` they are the
  `[overlay.actions]` table (`copy`, `save`, `edit`, `pin`, `share`, `preview`, `delete`);
  a table with every action off reads as the defaults;
- Preview opens the capture in a plain window, fitted to the window. Click it or press Z to
  switch between fitted and 100%, and press Space or Esc to close it. The card stays on the
  deck, and there are no editing tools;
- Delete moves the capture, with its annotations, to the desktop Trash and shows a toast with
  an Undo button, which works for as long as the toast is shown; Undo puts the files back and the card returns to the deck.
  A capture that was never saved is discarded the same way and Undo returns the card. Neither
  action appears on a recording's card;
- Copy on a recording's card puts an MP4 of it on the clipboard as a file, so it pastes into a file
  manager or chat app; a recording not yet saved is converted first, and the card goes once it is copied;
- drag a card out into another app or a file manager, which gets a copy of the file;
- cards disappear on their own, each on its own clock, and all of them wait while the pointer
  is on the deck; when the front card goes, the next one comes forward;
- Save All and Clear All, above the cards while the deck is fanned out.

A toast stays for 2.5 seconds, an error for 5 and one with Undo for 8. It waits while the pointer
is on it and goes on with the time it had left when the pointer leaves.

Cards on the deck survive a restart if they are younger than 24 hours. A card shows the
capture inside your default look, and the editor opens it with that look still editable.
`easyshot deck toggle` hides the deck and shows it again; hidden cards do not disappear on
their own, and the next capture shows the deck. A pin that you never save is gone when you
close it or restart.

## Pinned screenshots

A pin is a screenshot that stays on top of other windows. Drag to move it. Scroll to resize
it; the top-left corner stays fixed. Hover for a close button. The context menu has Copy
and Close.

## The tray menu

The tray icon holds the same actions as the keys, so everything is one click away:

- Region, Screen, Window, Record, Scrolling Capture, OCR and Pick Color. A global shortcut you
  set in Settings > Shortcuts is written beside its item; an item whose action has no key shows
  none. While a recording runs, Record reads Stop Recording, and the top of the menu shows the
  elapsed time with Stop Recording, Pause (Resume), Restart and Discard. The icon carries a red
  dot while recording and changes while paused. Without a recorder installed, Record is greyed
  out and reads "Record (install wf-recorder)".
- Recent Captures, with Screenshots and Recordings under it: your eight newest of each, newest
  first, saved or not. A screenshot opens in the editor and a recording in the trim viewer.
  An empty list reads "No screenshots yet" or "No recordings yet".
- Media Gallery.
- Unpin All Windows, which is there only while a screenshot is pinned.
- While an agent has access, a row such as "Agent access until 14:05 — Revoke" (see [Consent](#consent)).
- Settings, Quit, and the version, greyed.

A capture started from the menu begins about a third of a second after your click, once your
panel has taken the menu off the screen, so the menu is never in the frozen screen or the shot.

## The editor

The editor has 13 tools. You can select, move, resize and rotate shapes, bind arrows to
shapes, edit text, and undo and redo. You can crop, rotate and flip, and zoom and pan.

The window has the title bar (undo, redo, the name, Save and Export) on top, the tool row
under it, the image in the middle, the inspector on the right and the footer (zoom, Copy)
at the bottom. The button at the right end of the tool row hides and shows the inspector.
Tab moves through the title bar, the tool row, the inspector, then the footer.

When you pick a tool, its options take the place of the inspector, in labelled sections, and
the inspector opens if it was hidden. They stay while you draw; clicking on the image does
not change them. The back arrow at the top returns to the usual inspector (presets,
background, camera, blur, border, watermark) until you pick a tool again; clicking the tool
you already have brings its options back, and the tool stays picked. A newly opened editor
shows the usual inspector. Shapes and pens offer colour and stroke
width; Arrow adds a head for each end (None, Arrow, Triangle, Square, Dot, Diamond,
Inverted, Bar) and a line style (Solid, Dashed, Dotted), which Line also has; Text offers
the font, colour, size, bold, italic, underline and alignment, and a background and a
border for the text box (None or a colour; a border is 2, 3 or 5 px wide); Blur and Pixelate offer the
strength; the Highlighter offers colour, width and its mode. The Highlight tool has no
options, and neither does Select with nothing selected, so both show the usual inspector.
The font list has the three bundled fonts (Inter, Inter Tight, Nunito) first, then every font
installed on your system in alphabetical order, with a search field when the list is long.
The export draws exactly the font the editor shows. If a document uses a font that is not
installed on this computer, its text draws in Inter and the font list names the font with
"(not installed)"; the document keeps the font, so it draws in that font again where it is
installed. A character the chosen font lacks, such as Bengali, Arabic, Devanagari or Chinese
in Inter, draws in an installed font that has it, in the text tool and in the watermark; with
no such font installed it draws as a box.
With the Select tool, selecting shapes shows the options of the first one, with a button to
delete the selection. A change applies to new shapes and to the selection, as one
undo step.

The editor remembers your last style: the colour, stroke width, arrowheads and line style,
text options, strength, the Highlighter's mode and the armed tool come back the next time an
editor opens. A change is saved a moment after you make it; editors that are already open do
not change when another one saves, and the last change you made wins. Reset to defaults, at
the bottom of a tool's options, puts that tool's options back to their defaults and saves
them. If the style file was made by a newer easyshot or cannot be read, the editor starts
from the defaults and leaves the file alone.

Over the image, each tool's pointer shows what a press makes. Rectangle and Filled Rectangle,
Ellipse, Line and Arrow show a cross with a small rectangle, circle, line or arrow beside it;
the centre of the cross is where the shape starts. Freehand and the Highlighter show a pen,
Text a text cursor, the counter a numbered badge, Highlight a dotted square whose solid
corner is where the drag starts, and Pixelate and Blur an eraser whose rubber edge is where
the drag starts.

The Highlighter (key M) paints translucent colour over text without hiding it: the stroke
is multiplied into the image at about 40% strength, so dark text stays dark. It has two
modes. Freehand follows the pointer; Straight draws one line from where you press, and Shift
snaps it to 15 degrees. Press M again to switch mode; the tool button and its tooltip show
which mode is on, and its options switch it too. Pick the colour and the thickness in its
options. Strokes stay on the image, and the editor and export show the same result. The
Highlight tool, which dims everything outside an area, is separate.

New text starts at size 24. Change the size in the Text options with − and +, or click the number,
type a size from 4 to 300 and press Enter; Escape keeps the old size. While you type, a dashed box in the
accent colour shows where the text goes, and an empty text shows a small box so you can see
where you clicked. The box is only a guide: it is not saved or exported.

Annotations stay on the image. A shape starts only on the image, and drawing, moving,
resizing and rotating stop at its edge, whatever the shape's rotation. After a crop, the
edge is the cropped image's. A stroke is held by its points, so its thick line can reach
slightly past the edge.

To crop, press the crop button in the tool row. Drag a corner or edge handle to resize the
selection, or drag inside it to move it; hold Alt to resize about the centre. The crop
options take the place of the inspector, which opens if it was hidden: the aspect menu offers Freeform, Original, 1:1, 16:9, 9:16, 4:3 and 3:2; while an
aspect is locked only the corners resize. The footer shows the size the image will have.
Enter or Crop applies; Escape, Cancel or the crop button again leaves without a change, and
Reset returns to the whole image. Save and Export wait until the crop is applied or left. Rotate and flip are in the menu beside the crop button.
Your annotations move with the pixels under them. Crop, rotate and flip are undoable: undo
first steps back through the edits you made after them. The editor keeps the last 16 image
steps, and drops the oldest sooner when they would hold more than 768 MiB of pixels.

Beautify options: background (colour, one of 24 gradients or your own, wallpaper), padding, corners, shadow and
its style, alignment, canvas shape, camera 3D, progressive blur, border, watermark and
presets.

The background's fill library has three tabs: Color, Gradient and Wallpaper. Wallpaper has
Recent and Built-in lists. Built-in is seven wallpapers that come with easyshot. The + tile in
Recent opens your desktop's file chooser to pick any image of your own; the last 24 you chose
are listed, newest first. A wallpaper whose file has moved or gone is marked "missing", and
saving a look that uses it asks you to choose it again.

Your own gradients follow the 24 built-in ones in the Gradient grid. The + tile after them
starts a new gradient from the one selected. Under the grid, Edit gradient changes the
selected gradient of yours; on a built-in one the button reads Edit a copy, since the
built-ins stay as they are. While you edit, the canvas shows the gradient: pick two to four
colours (the + after them adds one between the last two, the × beside a colour removes it),
set the angle with the slider (0° points up, 90° runs left to right, 180° top to bottom) or
one of the quick angles, and give it a name. Save keeps it; Cancel or Escape puts the
background back as it was, and picking another fill leaves the edit unsaved. The bin button
deletes one of your gradients after you confirm; images and presets that use it keep their
colours, since they hold the colours themselves. Your gradients are kept in
`$XDG_CONFIG_HOME/easyshot/gradients.json`.

Canvas shape, in the inspector's Background section, sets the shape of the whole picture:
Free (the image's own shape plus padding), 1:1, 4:3, 3:2 or 16:9. The background grows
around the image to fill the shape. Picking a shape while padding is 0 sets padding to 8%,
so you see the change at once. Canvas shape is hidden while there is no background, camera
effect or bleeding blur, since then there is nothing around the image to shape; it appears
as soon as you pick a background. Picking a preset, or a first background on an image that
had none, draws the padding and shadow into place; with Reduce Motion they appear at once.

In the Camera section you tilt and roll the camera, set its lens (FOV), zoom and pan, and
rotate the card itself. Progressive Blur blurs the screenshot alone or the whole scene,
around a round or a band-shaped sharp area. Drag on its focus pad to move the sharp area;
double-click the pad to centre it. Drag anywhere on a slider to change it, or type a value
in its field; a slider that runs through zero stops at zero on the way. While you drag a
camera or blur slider the picture stays sharp and shows what you will export; on a large
screenshot it follows your hand a few frames behind.

Smart Redaction (the eye-off button) reads the image with Tesseract and covers what looks
sensitive with Pixelate or Blur shapes: e-mail addresses, web links, IPv4 addresses, phone
numbers, card numbers that pass the Luhn check, JSON web tokens, API keys and tokens, long
random-looking strings, and values after labels such as `password:` or `token=`. When the
value touches its label, the cover can take in the label's last letter too. Choose
Pixelate or Blur in the popover. The button's tooltip reads "Hide emails, keys and other
private text". The footer shows "Scanning screenshot…" while it works (the button is greyed
meanwhile). The regions found flash briefly, and a message appears: "Hid N items: emails,
keys" naming the kinds, with an Undo button that removes everything just added in one step,
or "No sensitive text found." The message is a toast: it goes after six seconds, waits while the
pointer is on it and goes on with the time it had left when the pointer leaves. All the shapes are added as
one undo step and stay selected, so you can move, resize or delete them. Without Tesseract the button is disabled and its tooltip says why.

Smart Redaction only covers text Tesseract can read. Small, low-contrast, rotated or
stylised text, and languages other than English, can be missed. Look over the result
before you share the image.

Redaction shapes are Blur or Pixelate only; there is no solid fill. To keep text
unreadable, their strength has a floor that grows with the shape's short side (the text
height): pixel blocks are at least half that side and never under 12 px, and the blur
radius is at least 40% of it and never under 8 px. The Strength slider can only raise
these. Export uses the same values, and the edges of an unrotated shape are covered to
whole pixels. Smart Redaction uses a high strength.

A screenshot over 40 megapixels, or with a side over 16384 px, opens with a low-resolution
preview: the editor shows a copy shrunk to at most 8192 px on its long edge and 32 megapixels,
so it stays fast. A small info button in the footer explains this. Only the picture on screen
is smaller. Annotations keep their exact positions, and Save, Export, Copy, Crop, Smart
Redaction and the blur and pixelate shapes work on the full image. Settings > General > Always
use a low-resolution preview shows every screenshot at half size the same way; it applies to
editors already open as well as new ones.

Saving keeps a sidecar file so you can reopen and edit again. Export writes PNG or JPEG.
Closing with unsaved changes asks first. If easyshot stops unexpectedly, it reopens your
unsaved edits the next time it starts ("Recovered unsaved edits").

### Editor keys

These are additional editor keys. They are fixed: only Ctrl+Shift+C also appears in Settings > Shortcuts, and none of the others can be rebound.

| Key | What it does |
|---|---|
| Arrow keys | Nudge the selection by 1 pixel. Shift: 10 pixels. Both steps are set by `nudge_step` and `nudge_step_shift` under `[editor]`. |
| Esc | Steps back one level per press: commits the text you are typing, leaves crop, clears the selection, then switches to the Select tool. |
| Middle-button drag, or hold Space and drag from empty canvas | Pan. It stops when you let go, even outside the canvas. |
| Hold Space and drag an annotation | Move it, with any tool; the pointer is a pointing hand over it. |
| Mouse wheel, Ctrl/Alt + wheel, or pinch | Zoom about the pointer. |
| Touchpad two-finger scroll | Pan. |
| Ctrl+D | Duplicate the selection. |
| Ctrl+C / Ctrl+V | Copy and paste shapes (with Select active and a selection). |
| Ctrl+Shift+C | Copy the image. |
| Ctrl+] / Ctrl+[ | Move the selection one step forward or back. |
| Ctrl+Shift+] / Ctrl+Shift+[ | Bring to front or send to back. |
| Tab / Shift+Tab | Select the next or previous shape. |

## The Home window

The Home window holds the media gallery and Settings, one per tab; the switcher at the top
of the window moves between them. Easyshot in your application menu, a bare `easyshot` and
an `easyshot://home` link open it, on the gallery the first time. `easyshot gallery` and the tray's Media
Gallery open it on the gallery; `easyshot settings [page]`, the tray's Settings and an
`easyshot://settings` link open it on Settings, at that page when you name one: `home`,
`general`, `capture`, `overlay`, `recording`, `shortcuts`, `agents` or `about`. There is
only one Home window: opening it again brings it to the front and switches to the tab you
asked for, or keeps the tab it shows when you asked for none.

### Opening a file

Easyshot opens a file from anywhere on your computer: a PNG or JPEG opens in the editor,
and an MP4, WebM, MKV, MOV or GIF opens in the trim viewer. Three ways in:

- the Open… button at the right of the Home window's header, which asks for a file in your
  desktop's file chooser (images and videos only; the button is missing when the desktop
  has no file chooser portal as the Home window opens);
- dropping a file onto the Home window (with several, the first opens);
- Open with Easyshot in your file manager, or `easyshot open <file>`.

Any other file raises a toast, "Can’t open that file", and nothing opens.

## History and gallery

Captures are kept in a history with retention, search, sorting, icon and list views, and a
trash. The default limit is 100 entries. Captures over the limit move to
your desktop's Trash with their edits, oldest first; Settings, General, Recent Captures changes the
limit or turns it off.

In the icon view, the slider in the toolbar sets the preview size, from 64 to 256 pixels; the
largest shows two previews a row in a window of the default width. Ctrl+scroll over the grid
changes it too, as do Ctrl+plus and Ctrl+minus, and Ctrl+0 goes back to the default of 96. The
size is remembered in `config.toml` as `item_size` under `[gallery]`. The list view keeps its
small icons. The gallery also remembers the view and the sort order, as `view` and `sort` in the
same place.

Sorted by date, items are grouped under Today, Yesterday, Past Week and then by month. The list
view has columns for the date, the size, the dimensions of screenshots and the kind; press a
column to sort by it and again to reverse it. The dimensions column is left out in a narrow
window, and it cannot be sorted by. The status bar shows how many items there are and their
total size. The gallery updates on its own when files are added to or removed from its folders.

### Selecting

- Click an item to select it. Ctrl+click adds or removes one, Shift+click selects everything
  up to it, and Ctrl+Shift+click adds that range to the selection.
- Each item has a checkbox: it shows under the pointer, and on every item once something is
  selected. The box at the top of the list view selects everything or nothing.
- Drag from an empty spot, or from the columns at the right of the list, to draw a box over
  the items you want; hold it at the top or bottom edge to scroll. Hold Ctrl or Shift to keep
  what is already selected.
- Ctrl+A selects everything shown, and Escape or a click on an empty spot clears the selection.
- A search or another category lets go of the items it hides.

With two or more items selected, the toolbar shows how many and their size, with buttons for
Copy, Save to Folder, Show in Folder, Delete and Clear. A right-click on a selected item acts on
the whole selection; on any other item it selects that one first.

### Keys

| Key | What it does |
| --- | --- |
| Arrows, Page Up, Page Down, Home, End | Move the selection |
| Shift with those | Extend the selection |
| Ctrl with those, then Ctrl+Space | Move without selecting, then add or remove the item |
| Enter | Same as a double-click |
| Space | Preview, or close the preview |
| Ctrl+A, Ctrl+C | Select all, copy |
| F2 | Rename a screenshot |
| Delete | Move to Trash |
| Escape | Close the preview, then clear the selection |

### Preview, copy, save and rename

Space shows the item large over the others, and the arrow keys go through the rest. A video
shows its first frame.

Copy puts the files on the clipboard, to paste in a file manager or a chat; one PNG screenshot
is copied as an image too. Save to Folder… asks for a folder and puts copies there under the
names the gallery shows; it never overwrites a file, and numbers the copy instead. You can also
drag items out of the window into another app: a selected item takes the whole selection along.

Rename changes the name the gallery shows for a screenshot, and the name its saved copies get.
The file in the library keeps its own name. Videos cannot be renamed.

### Deleting

Delete moves one item to your desktop's Trash at once, with its edits, and a message offers
Undo. For several items it asks once, with the number and total size, and one Undo brings them
all back. **Delete All…**, in the toolbar's More menu, takes everything the view shows: with a
search or a category on, only what that shows. If an item cannot be moved, it stays, still
selected, and a banner says why; the others go. Links you shared stay online.

This message, and those about copying and saving, show in the bottom right corner of the
gallery. If you closed the window or went to Settings before one came, it shows at the top of
the screen.

### Opening

Double-clicking a screenshot opens it in the editor and double-clicking a video opens the trim
viewer; the item menu's Open opens a screenshot in your default image viewer.

Each item shows its file extension after the name, in a quieter colour, in both views; a long
name is shortened, never the extension.

Videos are in the gallery too, under Videos and All Media: recordings you have not saved yet
(the project folders in `$XDG_DATA_HOME/easyshot/recordings/`), saved recordings and trim
exports (`~/Videos/easyshot/`). A video shows its first frame, a play badge and, for a
recording not yet saved, its length; the frame is a placeholder until ffmpeg has made it, or
for good if ffmpeg is missing. Opening a video opens the trim viewer. A video's context menu
also has Open in Studio, or Continue Editing once you have edited it (see
[Easy Studio](#easy-studio)). Show in Folder and Move to Trash work as for a screenshot; trashing
a recording that is not saved yet takes its whole project folder. Videos are not counted in the
history limit. The tray's recent recordings list
the same videos, newest first, and the list updates when a recording is kept, saved, exported
or trashed.

## Recording

A capture bar and recording picker start a recording of an area, a display or a window.
System sound is recorded unless you turn it off in Settings, Recording; the microphone is
off until you choose one there. The capture bar's recording panel starts with those settings
and the start delay; changing them on the bar affects only that recording. With both on, the
video has two audio tracks, system sound first and the microphone second, kept apart in the
file; a player that plays one track at a time plays only the system sound unless you switch
track. `capture.json` in the recording's folder lists the tracks in file order. The trim
viewer plays both tracks together, and an MP4 or WebM export mixes them into one track.

The cursor is in the video unless you turn it off, with Cursor on the recording panel for that
recording, or in Settings, Recording for every recording. This covers area, display and window
recordings. wf-recorder cannot leave the cursor out: with it the recording starts with the
cursor shown, and you get the notice "The cursor will show in this recording".
`capture.json` records whether the cursor is in the video (`cursor_in_video`).
Each sound the recording takes has a mute button on the control bar, system sound and
microphone separately. A muted source is recorded as silence until you unmute it, and its
button turns red. Muting needs `pactl`, except in a window recording made from the window's own frames, which mutes by itself. wf-recorder records only one sound at a time, on one
track, and its mute button mutes that one.
If the recorder cannot be muted, you get a notice and the button stays as it was.
If the microphone you chose is not found, or the area is not on any monitor, you get a notice
that says so. If you unplug the microphone while recording, you get a notice, "Microphone
disconnected", and the recording goes on without it (with gpu-screen-recorder, and in a window recording made from the window's own frames, where the microphone track goes on as silence). There is a countdown, and then a control bar with stop,
pause and resume, restart and discard. The recorded area is highlighted; a window recording made from the window's own frames does not dim the screen. Drag the bar by the
dotted grip on its left to put it anywhere on the screen it is on; it stays on that screen, and
easyshot remembers where you left it for each screen, for the next recording. A tooltip names
each button. Without
gpu-screen-recorder or wf-recorder, nothing starts: you get a notice that names both and the
Arch package to install.

The recording panel's Window menu lists every open window, grouped by workspace, with the
workspaces on screen first. Each window shows its app's icon, its title and, after it, the app's
name from its desktop entry; a window without a title shows the app's name instead. An app
without a desktop entry is named from the last part of its app id, and one without an icon shows
a plain window symbol. With many windows the menu stops at about 60% of the screen's height and
scrolls with the wheel. Up and Down move through the windows, Page Up, Page Down, Home and End
jump, and Enter picks the highlighted one. Choosing a window on another workspace switches to it, waits up to a
second for it to appear on a monitor, and then starts as usual; if easyshot cannot switch to
it, you get a notice and nothing records. Switching works on Hyprland, sway and niri
(niri unverified); on a desktop that cannot focus a window by command, only
windows already on screen record.

Where the compositor lets easyshot capture a window by itself (sway, Hyprland and other
compositors with window capture), a window recording records that
window's own pictures, so the video shows the window even when something covers it or it is on
another workspace. System sound and the microphone, when you choose them, are recorded as two tracks in step with the picture, and pauses are cut from both. It runs at the frame rate you set and is encoded by
easyshot with GStreamer on your graphics card where it can (NVENC, then VA-API) and on the
processor otherwise. If the window is resized the video keeps its first size and shows the
window fitted inside it with bars. Moving the window to another workspace or monitor does not
stop the recording; while the window is resizing, the video holds its last picture. If the window
closes, the recording stops, is kept, and you get the notice "The window closed"; if easyshot can
no longer capture the window, the recording stops the same way with the notice "The window can’t
be recorded any more". The pointer track in `input.json` is relative to
where the window was when the recording started, so it is off if you move the window. On sway
a window is recorded at its logical size, not at the scaled display's pixels. Where window
capture is not available, such as niri's current release, a window recording records the
area the window covers on screen with gpu-screen-recorder or wf-recorder, so anything over
the window is in the video.

wf-recorder records one audio track. With it, system sound is the default output's monitor, and
a recording with a microphone, or with no default output found, is made without system sound;
easyshot says so when it starts.

The capture bar opens with `easyshot capture-bar`, its key, if you set one in Settings > Shortcuts, or the
tray; opening it again by any of these closes it. It never locks the keyboard to itself, so you
can click another app and type there while it is open; while it has the keyboard, Esc closes it, or
closes its open menu first. The recording control bar never takes the keyboard.

One recording runs at a time. While it runs, the tray's Record item reads Stop Recording,
and a second start from a shortcut, the command line, an `easyshot://` link or the capture
bar shows "A recording is already running" and opens no picker.

Each recording is a project folder in `$XDG_DATA_HOME/easyshot/recordings/`. A finished
recording appears as a deck card, then opens in a trim viewer with export. Open in Studio,
on the card and beside Export, opens it in [Easy Studio](#easy-studio). Saving the card
and exporting from the trim viewer both write to `easyshot` inside your Videos folder
(usually `~/Videos/easyshot/`), with a dated name that never replaces an earlier file.

With Settings, Recording, Keystrokes on, the folder also gets an `input.json` with your
clicks and shortcuts, timed on the video's clock with pauses removed (keys to the nearest
hundredth of a second), for click effects and key badges such as "Ctrl+C". Each click has its
button and, where easyshot can read the pointer (Hyprland, or a compositor with the cursor
capture protocol), its place in the recording, and a click outside the recorded area is left
out; elsewhere every click is kept, without a place.
A key is saved only when, under your keyboard layout as the compositor sends it, it types no
text: shortcuts such as Ctrl+C, and special keys (Enter, Esc, Tab, Backspace, Delete, arrows,
Home, End, Page Up and Down, Insert, F1 to F12). Apart from Enter and Tab, a key that types a
character is never saved, whatever is held with it: plain typing, Shift, AltGr or any other third-level key, a second
layout, dead keys and Compose, Alt or Super with a letter, and Ctrl+Shift+U Unicode entry.
Until easyshot has your layout, only special keys are saved, and keys pressed as your layout
changes are left out. Each keyboard counts its own modifiers and starts from its Num Lock and
Caps Lock lights. Nothing is read while your session is switched away from or locked, or when
easyshot cannot ask logind. A lock is seen on Hyprland, on niri started as a session, on
desktops that tell logind, and whenever it goes through `loginctl lock-session` (then until
`loginctl unlock-session`); on sway, swaylock started any other way is not seen, and Enter,
Backspace and Esc typed into it are saved. Pointer travel is not recorded: `travel` is always empty. With
Keystrokes off nothing reads your keyboard or mouse and `input.json` is empty; switching it
off during a recording stops reading at once and saves nothing from that recording.
`input.json` stays in the recording's folder under `~/.local/share/easyshot/recordings/`
until you delete that folder; Discard and Start over delete it at once.

Reading the keyboard and mouse needs your user in the `input` group. Run
`sudo usermod -aG input $USER`, then log out and in. Until then a recording with Keystrokes on
still records, without clicks and keys, and says so when it starts. The Keystrokes row in
Settings, Recording shows whether it is off, working, or without access, and `easyshot
doctor` gives the same answer. Right after you join the group they say you were added and
need to log out and in; a session started before that cannot read the devices.

The trim viewer's export has a few plain choices under the timeline. Format is MP4, WebM or
GIF; a GIF has no sound. Size is Original, 1080p, 720p or 480p, which only ever shrinks a
video and keeps its shape, so a video already smaller than the choice stays as it is. Quality
is High, Balanced or Small: Small makes the smallest file. Colour is Natural (as recorded),
Vivid, Muted or Mono (black and white), and the Brightness slider lightens or darkens by up
to 30%. The player shows the colour and brightness while you choose them; format, size and
quality apply only to the exported file. A recording with two audio tracks shows two more
sliders, System sound and Microphone, from 0 to 200%: system sound starts at 50% and the
microphone at 100%, so the voice stays clear. The player plays the tracks at those levels and
the export mixes them into one track at exactly those levels; with Fast, only the sound is
re-encoded. A recording with one track has no volume sliders. Fast (copy without re-encoding) is available only
for an MP4 at its original size and colour; any other choice re-encodes. Your last choices
are remembered in `config.toml` under `[recording]` as `export_format`, `export_size`,
`export_quality`, `export_look`, `export_brightness`, `export_system_volume` and
`export_mic_volume`.

When you record a whole screen, Settings, Recording, "Show the control bar when recording a
whole screen" (on by default) decides where the control bar goes. For an area or a window,
the bar sits outside the video when there is room, and in the bottom-right corner of the screen
(in the video) when there is not. With a second monitor that
is not being recorded, the bar goes there and nothing of it is in the video. With one
monitor, or every monitor recorded, the bar sits in the bottom-right corner of the recorded
screen, lifted clear of a bottom panel, and it is in the video: crop it out afterwards. With
the switch off there is no bar, and a notice says to stop from the tray or the shortcut. The
tray's Stop Recording works in every case. Your compositor has no rule that hides the bar
from a recording.

## Easy Studio

Easy Studio is the video editor. You cut a recording, zoom in on it, add sound, pictures, text
and captions, and export the result. It never changes the recording: your changes are kept
beside it, and Export makes a new file.

### Opening it

Easy Studio in your application menu, or `estudio` in a terminal, opens its start window. It has
Open Video… (Ctrl+O), Record Screen, and your 24 latest videos with their length and age; those
you have edited are marked Edited. Click one to open it, or use the arrow keys and Enter. You can
also drop a video on the window. It closes when a video opens, or with Esc or Ctrl+W. After Record
Screen it stays open, and the new recording comes first in it.

`estudio <file>` opens an MP4, WebM, MKV or MOV, or a recording's `.easyshotrec` folder, right
away. `easyshot studio` is the same command.

### Opening a recording

Open in Studio is on a recording's deck card, in the trim viewer beside Export, and in the
gallery's menu for a video. Once you have edited a video, the gallery marks it Edited and the
menu reads Continue Editing. A trim, look or volume chosen in the trim viewer does not carry
into the Studio, and your Studio edits come out only through the Studio's Export: the card's
Save and the trim viewer's Export give the recording as it was made.

A recording that is still in easyshot's recordings folder is its own project. A video you
exported from the Studio opens that project again, with a note that says so, as long as the file
has not been moved, renamed or changed. Any other video, a saved recording included, becomes a
new project that links to the file, without the clicks and keys recorded with it. Keep that file
where it is. A GIF cannot be edited. A project made from another video is listed in the gallery
under Videos.

Projects are folders in `$XDG_DATA_HOME/easyshot/recordings/`. Moving a recording to Trash
takes its edits with it, and is refused while it is open in the Studio.

One window at a time can change a video. If it is held elsewhere, or a newer easyshot edited
it, the window says so and is read only: you can look and export, not change.

### The window

The top bar has undo and redo, the Select and Split tools, Crop Video, Draw, the video's name,
whether it is saved, Preview and Export. The inspector is on the left, the picture in the middle,
the playback controls under it and the timeline at the bottom. Ctrl+I hides the inspector and
Ctrl+T the timeline. Drag the timeline's top edge to resize it. The window is at least 1100 by
720 pixels.

The inspector has the tabs Background, Cursor, Zoom, Audio and Captions. Selecting a clip, image,
blur or highlight, drawing or title card on the timeline adds a tab for it. Settings in an item's
menu opens its tab.

The timeline has a track for each kind of thing: Video, Zoom, Images, Effects, Text & Drawings,
Titles, Captions, Microphone, System audio and Sound, as far as your video has them. Click to
select, Ctrl+click to select more. Right-click an item, a track or the ruler for its menu.

Preview, in the top bar, sets how sharp the picture is while you work: Auto, Full (the video's
own size, up to 1080p), Half or Quarter. It does not change what is exported.

### Playing

Play, Go to start, Go to end, Previous frame and Next frame are under the picture, with a
position bar and the speeds 1×, 2× and 4×. Click the ruler to go to a place. The first time, and
after sound changes, the sound takes a moment to prepare.

The picture button there opens the Frame menu: Copy Frame, Open Frame in Image Editor (the
frame is also kept in your gallery), Use as Cover, Go to Cover and Remove Cover. The cover goes
into MP4 exports.

### Cutting and moving clips

- **Split**: press Ctrl+B or C to split at the playhead, or choose the Split tool (S) and click
  where to cut.
- **Delete**: select a clip and press Delete. The rest closes up.
- **Trim**: drag a clip's edge.
- **Move**: drag a clip, or press Alt+Left and Alt+Right.
- **Copy**: Duplicate in the clip's menu, or Ctrl+D.
- **Speed**: Speed in the clip's menu, from 0.5× to 4×, or the slider in the Clip tab, from 0.25×
  to 8×. Mute When Sped Up silences a fast clip.
- **Add a video**: Add, then Video, At the End… or At the Playhead…, or drop files onto the
  window. The video links to the files; it does not copy them.

A clip is at least 0.12 seconds long. Snapping (N) makes what you drag stick to the playhead,
markers and edges; hold Alt to drag freely. Ctrl+wheel zooms the timeline, the wheel scrolls it,
and Fit shows the whole video.

I and O set where the export starts and ends, and Alt+X clears both. M adds a marker at the
playhead; pressing M on it again names it. Markers become chapters in the export.

### Zooms

A zoom brings the picture closer for a while. Press Z, double-click the Zoom track, or choose
Add, then Zoom. Drag it to move it and drag its ends to change its length, at least 0.5 seconds.

In the Zoom tab, Zoom at Clicks makes zooms where you clicked, at a Strength of Gentle, Balanced
or Intense. It needs a recording made with Keystrokes on, where easyshot could tell where you
clicked (see [Recording](#recording)). Show zooms turns them all off and on, Speed and Amount apply to every
zoom (up to 4×, with Apply to All for the amount), and Remove All Zooms deletes them.

For the selected zooms, Follow is Smart (stays still while the pointer works in one area), Pointer
or A Place, which you set by dragging the handle on the picture or clicking it. Move in and out is
Smoothly, Evenly or At Once. Changing a zoom locks it, and Zoom at Clicks keeps locked zooms.

easyshot records your clicks, not how the pointer moves. So following the pointer goes from click
to click.

### Sound

The microphone, system sound and each added video's sound have their own tracks. In the Audio tab
each has a switch and a Volume from 0 to 200%, and a sound recorded with your video has Move
sound, which plays it earlier or later than the picture.

A clip's sound follows the clip. Drag it, trim it, split it or give it a fade and it becomes a
piece of its own. A sound's menu has Mute, Duplicate, Replace…, Repeat, Quieter Under Speech,
Settings and Remove Sound; its tab has volume, speed, Fade in, Fade out, Repeat (No or To the
End), Quieter under speech and How much quieter.

Add, then Sound… or Music…, adds your own files. Music repeats to the end of the video and gets
quieter when someone speaks. The files are linked, not copied.

Clean Up has Reduce noise (for the microphone and added videos; system sound stays as it is),
Same sound on both sides, and Even out loudness with its target in LUFS.

### Images

Add, then Image…, takes PNG, JPEG, WebP or SVG pictures; you can also drop them onto the picture or
the timeline. Drag an image on the picture to move it and by its handles to resize it; arrow keys
nudge it, further with Shift. Its tab has Position, In the frame (Fit or Fill), size, opacity,
corners and fades, and its menu has Bring Forward and Send Back.

### Text, drawings and titles

Add, then Text, Shape or Title, or use Draw in the top bar and drag on the picture. Draw has
Text, Rectangle, Ellipse, Line, Arrow, Highlighter, Freehand and Numbered Step, and stays
on until you press Esc. Double-click words, or press Enter, to edit them. The tab of a selected
drawing or title card has its colors, line, font and text style. A Title Card covers the video
with its words.

### Blur and highlight

Press B for a blur or H for a highlight, or choose Add, then Blur or Highlight, which also has
Pixelate. Move and size it on the picture, and drag its ends on the timeline to set when it
shows. Its tab has Strength, Block size or Dim outside. It covers one fixed place on the video:
it moves with a zoom, but it does not follow things that move in the recording. Check your export
before you share something you meant to hide.

### Crop

Crop Video (Shift+C) crops the whole video. Drag the frame on the picture, choose a Shape, or
type a Width and Height. Arrow keys move the frame, further with Shift; Alt while dragging sizes
it from the middle. Done (Enter) keeps it, Cancel (Esc) leaves the video as it was, and Reset
goes back to the whole video. Zooms and effects stay where they are on the video.

### Background, cursor and looks

The Background tab puts the video on a Color, Gradient or Wallpaper, or has No Background. It sets
Padding, Corners, Shadow, the Shape (Auto, 16:9, 9:16, 1:1, 4:5 or 4:3), whether the Video in the
shape is Fit, Fill or Follow Pointer, and a Watermark image (PNG,
JPEG, WebP or SVG) with its corner, size and opacity.

The Cursor tab has Show cursor, Size, Smoothing, Motion blur, Hide when still, click effects and
Keys. Because easyshot does not record the pointer's movements, the Studio has no cursor of its
own to draw over your recordings, and no click effects. With the cursor in the video (the default) the tab says it is
part of the video and cannot be changed. Keys can be shown, in a place you choose, for a
recording made with Cursor off and Keystrokes on that has a click in it.

A look is the background, frame, cursor and zoom style under a name. In the Look menu, choose one,
Save Look…, or Update, Rename or Delete one of yours. Use for New Videos makes a look the start
of every video you have not edited yet.

### Captions and Words

In the Captions tab, or with Add, then Captions, the Studio writes what is said on the picture.
The sound stays on your computer. Choose a Quality, Fast, Standard or Best, and a Language or
Automatic. The speech model is downloaded once, from huggingface.co: about 60 MB, 190 MB or
574 MB. Captions need a processor with AVX2.

Captions can be shown or hidden and set to the Subtitle or Highlight style, with their size,
position and colors. SRT… and VTT… save them as subtitle files. Make Again… listens afresh and
replaces your corrections, and asks first.

Words, beside Look in the tab, shows what is said. Click a word to go there and drag over words
to choose them. Delete cuts them out of the video, Correct… changes what is written, and Find
(Ctrl+F) with Replace changes every place. On the timeline, a caption's menu has Edit Words and
Cut from Video. A caption follows its words, so you cannot move it.

### Silences and filler words

In the Audio tab, Tidy Up has Find Silences… and Find Filler Words…. You see what was found,
untick what to keep, press a row to hear it, and then remove the rest. Silences are set by
Quieter than, Longer than and Kept at each end. Filler words need captions first, and only English
ones (such as um, uh and er) are known.

### Exporting and sharing

Export (Ctrl+E) opens the panel, and Enter starts. Choose:

- **Format**: MP4, WebM (AV1, or VP9, which is slow) or GIF. A GIF has no sound and is made at
  up to 720p and 15 frames a second.
- **Size**: 720p, 1080p or 4K, and **Frames per second**: 30 or 60.
- **Quality**: Small, Balanced or High.
- **Chapters**, when the video has markers.
- **Name**. The file goes to `easyshot` inside your Videos folder and never replaces another.

MP4 needs an ffmpeg with x264, and WebM one with SVT-AV1 or VP9; a graphics card encodes MP4 where
it can. You can Cancel Export. When it is done, Show in Folder, Share and Export Again are
offered, and Copy Chapters when your markers make chapters that YouTube takes. Share uploads the
exported video (see [Sharing](#sharing)).

### Saving, undo and closing

The Studio saves by itself, two seconds after your last change and when you close; Save (Ctrl+S)
saves at once. Undo and redo keep the last 200 steps until you close the window. If saving fails,
closing asks before it loses anything. If the edits were changed outside the window, you choose
Use Those Edits or Keep Mine. Closing while a video is exporting asks Keep Exporting or Stop and
Close.

If a file the video uses has gone, the window names it and offers Find File…, Choose Another… or
Remove, depending on what it was.

### Studio keys

You can change these in Settings › Shortcuts, under Video Editing.

| Key | What it does |
|---|---|
| Space | Play or pause. |
| J / K / L | Back 5 seconds, pause, play (again for faster). |
| Left / Right | Previous or next frame; Shift: 1 second. |
| Home / End | Go to the start or the end. |
| Up / Down | Go to the previous or next edit point. |
| S | Split tool. |
| Ctrl+B, C | Split at the playhead. |
| Delete | Delete what is selected. |
| Alt+Left / Alt+Right | Move the clip earlier or later. |
| Ctrl+A | Select all clips. |
| Ctrl+D | Duplicate. |
| N | Snapping. |
| I / O / Alt+X | Set the export's start or end, or clear both. |
| M | Add a marker, or name it. |
| F2 | Rename a marker or the look in use. |
| Z / B / H | Add a zoom, blur or highlight. |
| A | Open the Add menu. |
| Shift+C | Crop. |
| Ctrl+F | Find in words. |
| Ctrl+= / Ctrl+- | Zoom the timeline in or out. |
| Ctrl+0, Shift+Z | Fit the timeline. |
| Ctrl+I / Ctrl+T | Show or hide the inspector or the timeline. |
| F6 / Shift+F6 | Go to the next or previous part of the window. |
| Ctrl+Z / Ctrl+Shift+Z | Undo or redo. |
| Ctrl+S / Ctrl+E | Save, or export. |
| Ctrl+Shift+C | Copy the frame. |
| Ctrl+W | Close. |

These keys are fixed: Esc steps back (closes a panel, leaves a tool, clears the selection), Tab
and Shift+Tab go from track to track, arrow keys go from item to item on a track, and the Menu
key or Shift+F10 opens the menu of the focused item.

## Sharing

Sharing uploads one file and gives you a link to it. You can share from a card in the deck, from
the editor, from the trim viewer, after an export in Easy Studio and from a terminal, and you
manage your links in the gallery.
Nothing is uploaded unless you press Share or run `easyshot share`.

Share links are unlisted, not private: the address is long and random and is listed nowhere, but
anyone who has it can open the page and download the file.

### Where shares go

Pressing **Share** is all the setup there is: you are not asked where shares go. easyshot picks
the destination itself. Once the endpoint, bucket and public URL are filled in under Settings ›
Sharing, shares go to your own bucket. Until then, they go to easyshot Free. Settings › Sharing
says which one is in use at the top: **Shares use easyshot Free** or **Shares use your bucket**
and its name.

- **easyshot Free** needs no account and no setup. Its files are kept for the 1, 3 or 7 days you
  pick for each share, and the free service has its own Terms (Settings › Sharing › Terms).
- **Your own bucket** sends the file straight to S3-compatible storage you own, such as
  Cloudflare R2. Your bucket's own rules decide how long files stay, and easyshot does not
  delete them at any date; Delete Cloud Share does.

If the bucket's details are filled in but its keys cannot be read, the share fails with **Set up
your bucket in Settings before sharing to it**; it never falls back to easyshot Free. **Remove Keys** keeps the bucket
in use, so shares fail until you add keys again. Clear the bucket's details to return to
easyshot Free.

### easyshot Free

- An image can be up to 10 MB, a GIF up to 20 MB and a video up to 200 MB. A video over the
  limit is re-encoded to fit, down to 720p; a clip that still does not fit reopens the popover
  saying how long a clip fits, and you can trim it and try again. An image over the limit is
  saved as a JPEG, scaled down only as far as it takes, never as WebP.
- A share lasts 1, 3 or 7 days from the moment it is made. At expiry the service deletes its
  files. After that, anyone opening the link sees a plain "Page not found", the same as for a
  link that never existed. Only you can tell it expired: the gallery marks it **Expired**. A
  page held in a browser's or network's cache can still show for up to a minute after expiry.
- Each copy of easyshot may make 30 shares a day, and a day's total of file size times days
  is capped: a 200 MB video kept 7 days uses all of it. A service that is full, or too busy,
  asks you to try again later.
- The link is copied as soon as the upload starts and works at once, showing "uploading" until
  the file arrives. The page shows the image or video, with **Download** and **Copy link**, sized
  to fit your screen; a very tall image shows its top. **View full size**, or a click on the
  image, opens it across the whole window, where a tall image scrolls; Esc closes it.

### Your own bucket

In Settings › Sharing, in the bucket section, fill in the endpoint, bucket, region (`auto`
for Cloudflare R2), public URL, an optional folder prefix, and the access key ID and secret
access key, then press **Save**. Shares then go to your bucket. The bucket details go to `config.toml`. The keys go to your
keyring or, when no keyring is running, to a private file, `bucket-keys.json`, in
`$XDG_DATA_HOME/easyshot` (normally `~/.local/share/easyshot`), which only you can read. It is
kept out of the config folder because config folders are often synced as dotfiles. The page says
which one holds your keys and shows the real folder. A saved secret is never shown again:
**Replace** lets you enter new keys, and **Remove Keys** clears them from the keyring and the
file.

**Test Connection** uploads a small file and reads it back from the public URL, then says
**Works** or names the step that failed: the keys, the bucket, the public URL or the network.

A share to your bucket puts the file, a poster for a video and a share page next to it in the
bucket. The link opens that page. Delete Cloud Share removes all three.

### Sharing from a capture card

Press **Cloud Share** on a card in the deck. A popover opens at the button: give the link a title if you like and press **Share**, or press Enter. While easyshot Free is in use the popover also asks how long the link lasts (1, 3 or 7 days); with your own bucket there is no such choice. Pressing **Share** is your agreement; there is no first-share step.

A toast follows the upload. The link is copied as soon as the upload starts (**Link copied · Uploading 42 %**); **Cancel** stops it and removes the toast. When it is done the toast says **Shared** with when the link expires, or the bucket it went to, and offers **Open** and **Copy Link**. If it fails, the toast says why and **Retry** opens the popover again. A card whose capture has a live link shows a small cloud mark.

### Sharing from the editor

Press **Share** in the editor's title bar, between **Save** and **Export**, or the key you bound to **Share Image** in Settings › Shortcuts. The same popover opens below the button. When you press **Share** in it, the image is sent as you see it, with your annotations and background, rendered the way **Export** renders it; the button turns while the image is made. The link belongs to the capture you opened, so its card shows the cloud mark. The same toast follows the upload.

### Sharing from the trim viewer

Press **Share** in the trim viewer's title bar, between **Open in Studio** and **Export**, or the key you bound to **Share Video** in Settings › Shortcuts. The same popover opens below the button. When you press **Share** in it, the clip is sent as you see it: only the part you kept, with your look, brightness, volumes and **Remove Audio**, made the way **Export** would make it, as an MP4 sized to fit the destination. The link belongs to the recording, so its card shows the cloud mark. A clip too long for the destination reopens the popover saying how long fits.

An expired free link stays in your list of shares; it is never offered again as a live link.

### Your shares in the gallery

An item you have shared shows a small cloud mark on its preview: how long a free link has left (**3 days left**, **5 hours left**), the name of the bucket it went to, or **Expired**. Previews smaller than 96 pixels show the mark alone. The list view says the same after the name (**Expires in 3 days**), and so does the status bar when the item is selected.

Right-click the item, or use its actions button, for the link:

- **Copy Link** copies the share page's address, and **Copy File Link** the address of the file itself.
- **Open Link** opens the share page in your browser.
- **Delete Cloud Share…** asks first, then deletes the shared copy, so the link stops working. Your file stays on your computer. While it is being deleted the mark says **Deleting…**; if it fails, a banner says why.

An expired link offers only **Remove Expired Link**, which drops it from the list without contacting the service. Anyone else opening an expired or deleted link sees a plain "Page not found".

**Cloud Shares** in the sidebar lists every link you have made, live and expired, newest first, under All Media, Screenshots and Videos. It keeps a link even when its file has been moved or deleted: the item shows a plain placeholder with the link's title, and Open, Edit and Show in Folder are greyed out. Delete in the Cloud Shares view deletes the selected link (asking first) or removes an expired one. With several selected it asks once for all of them, and Copy copies their page links, one per line. The toolbar's More menu has **Remove Expired Links…** and **Delete All…**, which both ask first; a deleted link cannot be brought back. The gallery updates on its own when a share finishes, expires or is deleted.

### From the command line

`easyshot share FILE [--days 1|3|7] [--title TEXT]` shares a PNG, JPEG, video or recording folder
the same way and prints the link; see [Command line](#command-line). It needs no setup: it uses easyshot Free, or
your bucket once it is filled in.

## Settings

Settings is a tab of the Home window. Its pages: Home, General, Capture, Overlay, Recording, Shortcuts, Agents, Sharing, About. Agents is
described under [Agent use](#agent-use).

Sharing opens with a line saying where shares go (**Shares use easyshot Free** or **Shares use
your bucket**), shows Keep shares for, 1, 3 or 7 days, only while easyshot Free is in use, and
always has the bucket section. Everything on that page, and the Terms link, is described under
[Sharing](#sharing).

General, Appearance, Theme is System, Light or Dark. System follows your desktop's light or dark
choice, as the settings portal reports it, and changes when you change it. A desktop that reports
no preference (what GNOME and DankMaterialShell report in light mode) gets light. There is no Reduce
Motion switch in easyshot: it follows your desktop's "enable animations" setting (the
`org.gnome.desktop.interface` key the portal reports) and changes with it. If the portal
starts after easyshot, easyshot follows it from the moment it starts.

### Motion

Interface changes ease into place; with Reduce Motion they happen at once:

- The Home window slides between Media Gallery and Settings with the selected tab gliding
  across; a Settings page rises into place as the last fades out; the Settings home tiles fill in
  softly under the pointer; the introduction's steps slide past each other.
- The countdown dial springs in and each second rolls down into place.
- The deck's stack fans out into a column and folds back; deck cards fade their picture and
  "Saving…" label in and out, and fade their tools in and out with the pointer; a pin's close
  button does the same.
- In the editor, Saved and Copied fade in and out; a crop grows into the new view; crop Reset
  and a new aspect ease the frame into place and Cancel widens it to the whole image as it
  fades; a preset, a first background, a canvas shape or an alignment draws its way in; the
  blur Direction row, the low-resolution notice and a preset's delete button ease in and out;
  the focus pad's knob grows as you drag it and glides home on a double-click; the swatches of a
  newly picked fill library fade in.
- The recording control bar springs in from the capture bar, growing as it fades in. A new mute
  icon, "Saving…", and the Start over or Discard question fade in where the old state was; once
  you confirm the question it stays until the bar closes.
- A toast springs in, growing and rising into place, and shrinks away as it fades; with Reduce
  Motion it only fades in and out.
- Tooltips open once the pointer has rested on a control for 1.5 seconds, the next control
  included, so they never jump from one control to the next. A tooltip hides by itself after
  2 seconds plus 60 milliseconds for each character of its text, at most 8 seconds, and comes
  back only after you move off the control and rest on it again. Moving off, clicking or
  pressing a key hides it at once. Reduce Motion does not change these times.

Settings are stored in `config.toml`; see [Files](#files). You can edit it by hand. While easyshot
runs it watches the file and applies your edits at once, without a restart, and a later change
in Settings keeps them. If the file has a syntax error, easyshot keeps running on the last
good settings and tells you the line and column. It does not write to the file while the
error is there, so changes made in Settings stay until you quit; fix the file and its
contents apply again.

A key that easyshot does not know, such as a misspelt one, is ignored and left in the file.
When the file is loaded or edited, a toast names up to three such keys with their lines, and
how many more there are. It shows once for each change in the set of unknown keys, not on
every save.

Home shows the capture buttons with their keys, your five most recent captures, and Setup:
a list of what your compositor and installed tools offer, such as the selection overlay,
window capture, recording and text recognition.

Every change is applied at once and written to `config.toml` 0.3 seconds after you stop
changing things.

Turn off Settings > General > Save screenshots automatically and a capture is kept only as a
card in the deck until you save or export it. Capture Region & Save still writes a file. In
Settings > Capture, "Show the selector on" a specific screen puts the selector's keyboard
focus on that screen; if it is unplugged, the pointer's screen is used.

Show the capture bar at launch opens the bar when the daemon starts. It is off, so a start at
login leaves easyshot in the tray with no window open. At login easyshot starts a few seconds
before your panel, so it waits for the panel's tray and adds its icon when the panel appears,
and again if the panel restarts. Only when no tray has appeared 10 seconds after easyshot
started does it open the capture bar so you can still reach it. Open editors in full
screen opens each editor window fullscreen. Open the editor when I stop (Recording) opens the
trim viewer as soon as a recording ends, and the card still appears.

Shortcuts lists every action. Global actions start with no key and show the command your compositor runs, such
as `easyshot capture region`. Click a key field and press a key to record it. For global
actions, the keys are saved under `[global_shortcuts]` in `config.toml` and written to the
binds file. A key found in the binds file but not in `config.toml` shows on its row too; Copy Line puts the one include line for your compositor on the clipboard. easyshot
never edits your compositor config. Check reads your compositor's current binds and marks
actions that are already bound, and keys that run something else, and shows whether the
include line is found. Keys for editor actions are saved under `[shortcuts]`.

About shows the version, links to the website (easyshot.site), the source code and the issue tracker, and Show Onboarding Again.

Editor settings that exist only in the config file:

- `[editor] nudge_step` (default 1) and `nudge_step_shift` (default 10);
- `[editor] zoom_anchor` (default `"pointer"`; `"centre"` restores centre-anchored zoom).

## Command line

`easyshot <command>` sends a command to the daemon and waits for it to finish; `easyshot`
with no command opens the Home window, and `easyshot --help` lists the commands. Press
Ctrl+C to cancel. If the daemon is not running, easyshot tries to start it; if that fails
it tells you to run `easyshot daemon` or `systemctl --user start easyshot.service`.
`easyshot open <url>` handles `easyshot://` links; `easyshot open <file>` opens a PNG or
JPEG in the editor and an MP4, WebM, MKV, MOV or GIF in the trim viewer, and fails for any
other file; `easyshot open` alone opens the Home window. `easyshot share <file> [--days 1|3|7] [--title TEXT]`
uploads a PNG, JPEG, video or recording folder, makes it fit what the service takes, and prints
the link; it needs sharing to be set up in Settings › Sharing first. `easyshot studio [file]`, or
`estudio [file]`, opens [Easy Studio](#easy-studio), on a video when you name one.

Exit codes: 0 done, 1 error, 2 cancelled, 3 the daemon is not running or went away.

`easyshot --version` prints the version and, for a build from a git checkout, the commit it
was built from: `v0.1.0+1a2b3c4d`, with `-dirty` when the checkout had uncommitted changes.

`easyshot completions bash|zsh|fish` prints a short registration script for that shell; the
Arch package installs all three. After that, pressing Tab asks `easyshot` itself, so what
it offers follows what you have typed: the subcommands; the flags of each command, which
include some that a particular mode then refuses; the modes of `capture`, the actions of
`record` and `deck`, the eight pages of `settings`, the shells for `completions`; and for
`open` the `easyshot://` links and the image and video files it opens (PNG, JPEG, MP4, WebM,
MKV, MOV and GIF) and folders under the path you have typed; and for `studio` and `estudio` the
videos they open. In bash a link completes across its colon. After `--window` of `agent capture`,
`agent ocr` and `agent record start`, Tab lists the open windows' ids with their titles, as
long as the daemon is running, agent access is on, and you have already allowed agents (a
grant is in force, or the consent setting is `always-allow`); otherwise it offers nothing, and
it never starts the daemon or asks you for consent. Completion starts no window. To try it without installing, run `source <(easyshot completions bash)`
in bash, `source <(easyshot completions zsh)` in zsh after `compinit`,
`easyshot completions zsh > ~/.zfunc/_easyshot` in zsh (with `~/.zfunc` in `fpath`), or
`easyshot completions fish | source` in fish.

Commands:

- `capture region|fullscreen|window|previous|timed|scroll`; `capture region` also takes one
  of `--copy`, `--save`, `--annotate`, `--pin`; `capture scroll --window` starts on the window picker
  instead of a region; `capture region|window|fullscreen` take
  `--timed [N]`, and `capture timed` is `capture region --timed`
- `ocr [--single-line]`, `color-picker`
- `record [area|stop|pause|restart|discard]`
- `capture-bar`, `gallery`, `settings [page]`, `deck toggle|save-all|close-all`, `quit`
- `restore-last` puts your latest capture back on the deck as a card, saved or not, and says so
  if there is none; `pin-last` pins that capture on the screen; `unpin-all` closes every pin;
  `edit-clipboard` opens the image on the clipboard (PNG, JPEG, WebP, GIF, BMP or TIFF) in the
  editor, and says so if the clipboard holds no image.
- `doctor [--json | --raw] [--bundle]` asks the daemon, or probes by itself when it is not
  running. It prints a short summary: your compositor; each thing easyshot can do, marked
  with a check or a cross and, for a cross, one line on what it means for you; the provider
  chosen for each job; and the tools you could install, with their package names. A
  recorder tool is not listed as missing while another recorder is in use. Colour and the
  check and cross glyphs appear only when the output is a terminal and `NO_COLOR` is not
  set; otherwise it prints `ok` and `no` in plain ASCII. It reports what is true now: a
  portal or notification server that started after the daemon counts, and notification
  buttons are checked only with a notification server already running, never by starting
  one. The summary also says whether
  clicks and keys can be recorded and whether your settings file is fine, missing, from a
  newer easyshot, or has an error. `--raw` prints the full report instead: every rejected
  provider with its reason, the Wayland globals, the portal interfaces and the missing
  tools. When the daemon is not running, `--raw` also says whether a tray watcher and a
  notification server are on your session bus, and gives the versions of
  `gpu-screen-recorder`, `wf-recorder`, `ffmpeg` (with the video encoders it has) and
  `tesseract` (with its installed languages). `--json` prints the report as JSON.
  `--bundle` writes `easyshot-doctor-<time>.tar` to the current directory with the report
  and your logs, and no images. The logs hold file paths, so look through the bundle before you attach it to a
  public report. They never hold text read from your screenshots.
- `daemon` runs the daemon in the foreground.

`easyshot://` links accept only these nine, with no arguments: `capture/region`,
`capture/fullscreen`, `capture/window`, `capture/scroll`, `record`, `ocr`, `color-picker`,
`home`, `settings`. A `record` link asks you to select the area first; it never starts recording the
whole screen.

## Agent use

`easyshot agent` (or `easyshot ai`, the same command) is for AI agents and scripts. Tab
completion offers `agent` and `ai` at the top level, and their subcommands and flags only
after you have typed `easyshot agent ` or `easyshot ai `. Agent commands go to the daemon
over your session bus like every other command; `easyshot://` links never reach them.

Commands:

- `agent list outputs` lists your outputs: name, description, position and size in logical
  pixels, scale, and whether it is focused.
- `agent list windows` lists the open windows on every workspace: id, app id, title, position
  and size in logical pixels, output, `focused`, which is true for the window that has or last
  had focus, and `visible`, which is false for a window on a workspace no screen shows (the
  text list marks it `hidden`; it has no position or size). What your compositor does not
  report is left out rather than guessed.
- `--window` in `agent capture`, `agent ocr` and `agent record start` works on a window that is
  covered or on a workspace no screen shows, without moving your focus, switching workspace or
  moving the pointer. Where your desktop can capture a window only while it is on screen, such a
  window gets `unsupported` (exit 6) and a hint instead.
- `agent capture` takes a screenshot and prints the path of the PNG. Give exactly one target:
  `--output NAME`, `--geometry "x,y WxH"` (logical pixels, within one output),
  `--window <id|app_id|title>` or `--fullscreen` (the focused output). A window name is tried
  as an id, then as an exact app id, then as an exact title; a name that fits several windows
  is refused with the candidates listed, so name one by its id. The capture is a still frame
  taken at once, cropped to the target, with no selector. It is quiet: no deck card, no
  notification and no after-capture step except saving. It is kept in the library, so
  you can review what an agent captured in the gallery, and is saved to your folder too when
  auto-save is on, unless `--temp` or the setting `keep_captures` says otherwise. Secrets in it are hidden (see Hiding secrets below).
  - `--out PATH` also writes the PNG to an absolute or relative `.png` path whose folder
    exists. This is an extra copy; the library still gets the capture.
  - `--delay SECONDS` waits 0 to 60 seconds first.
  - `--temp` keeps this one capture out of the library and history, for repeated or bulk
    checks. The PNG is written to `$XDG_CACHE_HOME/easyshot/agent/` (`~/.cache/easyshot/agent/`
    by default) and that is the `path` in the answer. Only the newest 200 files stay there, and
    easyshot empties the folder when it starts. `--out` still writes its extra copy. `--ui` is
    ignored with `--temp`, since there is no library entry to show. `--temp` never keeps a
    capture that `keep_captures` is off for. Secrets are hidden in the file as in any capture.
  - `--ui` also shows the deck card and notification and runs the after-capture steps, as for
    a capture you make yourself. (`--no-ui` from earlier versions is still accepted and does
    nothing.)
  - `--wait` (the default) returns when the capture is done; `--no-wait` returns once the
    daemon has accepted it.
- `agent export VIDEO` re-encodes a recording with the same options as the trim viewer's
  export and prints the path of the new file. It needs `ffmpeg` and `ffprobe`; a file that is
  not a video they can read is refused, and a missing one is `not_found`.
  - `--format mp4|webm|gif` (default: the type of `--out`, else `mp4`).
  - `--size original|1080p|720p|480p` scales down to that height and never enlarges.
  - `--quality high|balanced|small` (default `balanced`).
  - `--trim A..B` keeps the seconds from A to B, decimals allowed; either end may be left out,
    as in `2.5..8` or `..10`. An end past the video's length is the end of the video.
  - `--look natural|vivid|muted|mono` and `--brightness AMOUNT` (-0.3 to 0.3) change the picture.
  - A recording with a system and a microphone track is exported with them mixed into one
    track, system sound at 50% and the microphone at 100%.
  - `--out PATH` writes the file there; its folder must exist and its type must match the
    format. Without it the file is `NAME-export.EXT` beside the video. An existing file is
    never replaced unless you add `--force`.
  - `--wait` (the default) returns when the export is done; `--no-wait` returns once the
    daemon has accepted it. With `--json` the answer is
    `{"ok":true,"kind":"export","path":...,"format":...,"width":...,"height":...,"duration_ms":...,"bytes":...}`.
    It reads no screen, so it needs no more than agent access being on.
- `agent annotate IMAGE --ops FILE --out PATH` draws on an image the way the editor does and
  writes the result as a PNG, so an agent can mark up a screenshot before showing it to you.
  `FILE` is a JSON file of operations (`-` reads it from standard input); `PATH` must end in
  `.png` and its folder must exist. An existing file is never replaced unless you add `--force`.
  It reads the image and writes the file and nothing else: it runs in the command itself, not in
  the daemon, so it works with the daemon stopped and with agent access off, and it does not
  appear in the log. With `--json` the answer is
  `{"ok":true,"kind":"annotate","path":...,"width":...,"height":...,"ops":...}`; the size is
  that of the written file, which is larger than the image when a background is added. See
  Annotating an image below for the file.
- `agent studio VERB FOLDER` reads, edits and exports a recording in Easy Studio. See
  [Editing a recording](#editing-a-recording).
- `agent ocr` reads the text and QR codes on a target or in an image. Give exactly one of
  the capture targets (`--output`, `--geometry`, `--window`, `--fullscreen`, read from a
  still frame that is not saved anywhere) or `--file PATH`, a PNG or JPEG. `--lang eng+deu`
  names the Tesseract languages; the default is
  the `[ocr] languages` setting. Without `--json` it prints the text, QR codes first. QR codes are
  read without Tesseract; text needs it, and without it (and with no QR code) the command
  exits 6 with how to install it. With `--json` the answer holds `text`, `lines`
  (`text`, `x`, `y`, `width`, `height`, `confidence`), `qr` (`text`, `x`, `y`, `width`,
  `height`) and `source` (`output`, `window` or `file`); positions are pixels of the image
  that was read.

- `agent record start` starts recording one target and prints the recording's id. Give exactly
  one of `--output NAME`, `--geometry "x,y WxH"`, `--window <id|app_id|title>` or
  `--fullscreen`. It records as you would from the capture bar, with the control bar and the
  tray indicator showing, so you can see that a recording is running and stop it yourself. It
  never touches a recording you started: if one is running the command exits 4.
  - `--audio system|mic|both|none` (default: your recording settings), `--fps 30|60`
    (default: the setting) and `--keystrokes`, which also records clicks and keys for the
    editor, apply to this recording only.
  - `--no-cursor` leaves the cursor out of the video and `--cursor` shows it (default: your
    recording setting), for this recording only.
  - `--max-seconds N` (1 to 600, default 120) stops the recording by itself after that time.
    A recording an agent started also stops, and is kept, when its access ends: when the
    grant is revoked or runs out, or when you run `agent disable`.
  - With `--json` the answer is `{"ok":true,"kind":"recording","id":...,"state":"recording","target":...,"max_seconds":...}`.
- `agent record stop [--id ID]` stops it and prints the path of the video: the file in the
  recording's project folder, or the MP4 in your videos folder when the setting that saves recordings is on.
  With `--json`: `{"ok":true,"kind":"recording","id":...,"path":...,"duration_ms":...,"width":...,"height":...,"bytes":...}`.
  After a recording ended by itself, `stop` still gives its path. The width and height are 0
  when `ffprobe` is not installed.
- `agent record status` says `idle` or `recording`, and for an agent's recording its id,
  target, `elapsed_ms` and `max_seconds`. `agent record discard [--id ID]` stops it and
  deletes it. Both `stop` and `discard` answer `not_found` (exit 5) when no recording
  started by an agent is running.

Without `--json` each output or window is one line of tab-separated text, with geometry
written `x,y WxH`. With `--json` (before or after the subcommand) easyshot prints exactly
one JSON object on standard output, errors included:

```json
{"ok":true,"kind":"outputs","outputs":[{"name":"DP-1","description":"Dell U2720Q","x":0,"y":0,"width":2560,"height":1440,"scale":1.5,"focused":true}]}
{"ok":true,"kind":"capture","path":"/home/you/.local/share/easyshot/library/easyshot_2026-11-03-15-29-54.png","width":480,"height":300,"scale":1.5,"output":"DP-1"}
{"ok":false,"kind":"windows","error":{"code":"unsupported","message":"this desktop gives easyshot no window list"}}
{"ok":false,"kind":"capture","error":{"code":"not_found","message":"no window matches \"nosuchapp\"","hint":"No open window is called \"nosuchapp\". Open windows: Terminal (foot), Mozilla Firefox (firefox)."}}
```

An error may carry `error.hint`: one plain sentence for you, saying what happened and what to
do, such as the install command for a missing tool or the windows that are open. An agent
passes it on to you as it is. `error.message` is the technical text for the agent, and the
exit code and `error.code` do not change. Without `--json` the hint is printed under the
message.

A capture answer gives the size in pixels, not logical pixels, and `scale`, and `redaction`
(see Hiding secrets); a window capture adds a `window` object like an entry of
`agent list windows`.

`kind` is `outputs`, `windows`, `capture`, `export`, `annotate`, `ocr`, `recording`, `access` (enable, disable and status), `config`, `skill`, `studio`, or `usage` when the command line itself could not be read.
Fields may be added to these objects in later versions; existing ones keep their meaning.

Exit codes and error codes:

| Exit | `error.code` | Meaning |
|---|---|---|
| 0 | | done |
| 1 | `failed` | the command failed |
| 2 | `cancelled` | cancelled, for example with Ctrl+C |
| 3 | `no_daemon` | the daemon is not running, could not be started or went away |
| 4 | `invalid_arguments` | the command line or its arguments are wrong, the daemon is from a different easyshot version, or a capture is in progress (the message starts with "busy") |
| 5 | `not_found` | the output, window or area asked for does not exist |
| 6 | `unsupported` | your compositor gives easyshot no output list, window list or capture |
| 7 | `access_off` | agent access is turned off |
| 8 | `access_denied` | agent access was refused |

`agent capture` reads your screen: it takes the one still frame you asked for, and nothing
watches it. `agent record` records until it is stopped, and it is the one agent command that
keeps running after it answers.

### Annotating an image

The ops file is one JSON object, checked strictly: an unknown operation or field, a missing
field or a value out of range is refused with exit status 4, and the message names the
operation by its place in the list and the field, as in `ops[2] (rect): w must be greater than
0`. Nothing is written then.

```json
{"version":1,
 "ops":[
   {"op":"rect","x":20,"y":20,"w":150,"h":80,"color":"#2f80ed","width":4},
   {"op":"arrow","from":[60,255],"to":[200,160],"color":"#eb5757"},
   {"op":"text","x":215,"y":135,"text":"Click here","size":26,"background":"#000000c0"},
   {"op":"counter","x":60,"y":255}
 ],
 "background":{"gradient":["#4568dc","#b06ab3"],"padding":40,"corners":16,"shadow":0.5}}
```

Coordinates and sizes are pixels of the image, from its top left corner; colours are `#rrggbb`
or `#rrggbbaa`. Operations are drawn in order. Every one has `op` and:

- `arrow`: `from` and `to` as `[x, y]`; `color`, `width` and `head` (`arrow`, `triangle`,
  `square`, `dot`, `diamond`, `inverted`, `bar` or `none`).
- `rect` and `ellipse`: `x`, `y`, `w`, `h` (the top left corner and the size); `color`,
  `width` and `fill` (`true` fills the shape with its colour).
- `text`: `x`, `y` (the top left corner of the text box) and `text`; `size`, `color` and
  `background` (a box behind the text).
- `counter`: a numbered badge centred on `x`, `y`; `n` (it numbers itself one after the highest
  badge so far when left out) and `color`.
- `highlight`: `x`, `y`, `w`, `h` and `color` (yellow by default), a marker over that area.
- `blur` and `pixelate`: `x`, `y`, `w`, `h` and `amount` from 0 to 1.
- `background`, at the top level and optional: puts the image on a card over a `color` or a
  `gradient` of 2 to 8 colours (graphite when you give neither), with `padding` and `corners`
  in pixels and `shadow` from 0 to 1.

What you leave out comes from your saved annotation style (`annotation-style.json`): the
colour, the stroke width, the arrowhead, the text font and size and the blur amount, the same
ones the editor starts a new shape with. The picture is drawn by the same renderer as the
editor's Save and Copy.

### Editing a recording

`agent studio` lets an agent edit a recording the way you do in [Easy Studio](#easy-studio).
`FOLDER` is the recording's folder, whose name ends in `.easyshotrec`. Edits are kept beside the
video, which is never changed.

- `open`, `describe`, `history` and `check` say what the recording holds, what was edited, what
  can be undone and whether anything is wrong.
- `frame` and `contact-sheet` write pictures of the edited video, so the agent can look at its
  work.
- `transcript` gives what is said, and makes the transcript first with `--build`.
- `apply --ops FILE` makes the changes in a JSON file, all of them or none, as one undo step.
  `schema ops` prints every operation.
- `cut-words`, `remove-fillers`, `remove-silence` and `correct` work on what is said.
- `undo` and `redo` take changes back and make them again.
- `captions`, `chapters` and `export` write the subtitle file, the chapters and the video.

`--dry-run` on a command that edits says what would change and writes nothing.
`easyshot agent studio VERB --help` lists the options of each.

It needs agent access to be on. easyshot shows no dialog for each recording, and the limits on
outputs and windows do not apply. While the recording is open in Easy Studio you see each change
as it is made and can undo it, and it is in the log. Edits to a closed recording are not in the log.

Secrets are hidden in `transcript` and `captions`, and in the pictures of `frame` and
`contact-sheet`, while `redact_secrets` is on. The exported video hides nothing by itself.

### Hiding secrets

While `redact_secrets` is on (the default), an agent never receives a screenshot with secrets
in it. Before `agent capture` hands over the file, easyshot reads the image with Tesseract
and pixelates what looks like a secret: API keys and tokens, passwords and other labelled
values, emails, links, IP addresses, phone numbers and card numbers, the same text Smart
Redaction covers in the editor. The `--out` file and the file in the library that the answer
points to are the covered image. When the capture also goes to the deck (with `--ui`),
the deck card and your library copy keep the original, and the agent's file is a covered copy
kept apart from them. The answer says what happened in `redaction`: `{"applied":true,"regions":2}`,
`{"applied":false,"reason":"off"}` when you turned the setting off, or
`{"applied":false,"reason":"tesseract_missing"}`.

Without Tesseract the capture still succeeds but is not covered, and easyshot tells you once
per daemon session how to install it. This is a best effort: text Tesseract cannot read, such
as small, low-contrast or rotated text, dots in a password field and secrets in pictures, is
not covered. `agent ocr` returns the text it reads without hiding anything.

### Turning agent access on

Agent access is off until you turn it on. While it is off, every agent command except the
ones below exits with status 7 and says how to turn it on. These always work:

- `agent enable` turns access on once you click Allow in the "Turn on agent access?" dialog
  easyshot shows; Cancel leaves it off and the command exits with status 8. `agent disable`
  turns it off and ends every grant.
- `agent status` shows whether access is on, the consent setting, the grant in force and
  when it ends, the outputs and windows agents may capture, whether secrets are hidden, and
  whether captures are kept in the gallery, and how many recent actions are logged. `--json` gives the same as one object.
- `agent config get <key>` and `agent config set <key> <value>` read and change one setting
  of the `[agent]` section of `config.toml`: `enabled` (`true` or `false`), `consent`,
  `allowed_outputs` and `allowed_windows` (comma-separated output names and app ids; empty
  means all), `redact_secrets` (`true` or `false`), `keep_captures` (`true` or `false`; `false` keeps every
  agent capture out of your library and history, as with `--temp`, and the default is
  `true`) and `log_limit` (1 to 10000). Setting
  `enabled` to `true`, `consent` to `always-allow`, a scope that allows more than before,
  `redact_secrets` to `false`, or `log_limit` to a smaller number shows the same dialog first; Cancel exits with status 8 and changes nothing.

Settings › Agents has the same settings, and changes there need no extra click. "Keep agent
captures in the gallery" there is `keep_captures`.

Only your own user can send agent commands: easyshot asks the session bus which user sent
each one and refuses any other user with status 8. Nothing is ever sent over the network.

### Consent

`consent` decides when easyshot asks you before it answers an agent:

- `once-per-session` (the default): the first request asks; you can allow it for 1 hour,
  until you log out, or always, or deny it. Requests that arrive while easyshot is asking
  wait for the same answer.
- `always-ask`: every request asks, and an answer covers that request only.
- `always-allow`: nothing is asked.

"Always" is kept in `$XDG_STATE_HOME/easyshot/agent.json` and survives a restart; the other
grants end when the daemon stops. `agent disable` ends every grant, "Always" included.

The consent dialog appears above every window on the screen under the pointer and names the
program (its process name and id) and what it asks for. Deny is first; Esc or closing the
dialog denies, and so does leaving it unanswered for 60 seconds. Enter does nothing until you move to a button with Tab, so text being typed
when the dialog opens cannot answer it. While it is open, the keyboard goes to the dialog.
If the dialog cannot be shown, the request is denied.

While a grant is in force the tray icon carries a blue badge and the tray menu has a row, "Agent access until 14:05 — Revoke" (or "until logout" or "always"), that ends the grant in one click. Times are in your local time.

Settings › Agents shows the grant in force with a Revoke button, and the recent actions
(time, program, what it asked for and the result) as they happen. Times are in UTC.

### Scope

`allowed_outputs` limits agents to those outputs: an agent command whose target reaches any other output is
refused with status 8, and `agent list outputs` shows only those outputs. `allowed_windows`
limits agents to windows with those app ids: only commands that target those windows are
allowed, and `agent list windows` shows only those windows. Both are empty by default, which
allows everything.

### The log

easyshot logs each agent request it answers or refuses, with the time, the command, its
target, the result and the program that sent it, newest first, in
`$XDG_STATE_HOME/easyshot/agent.json`. It keeps the last `log_limit` entries (200 by
default). `agent status` and `agent config get` are not logged.

### The skill for your agent

easyshot ships a skill, a short guide that teaches an AI agent to use `easyshot agent`: to
check `agent status` first, to ask you (and never run `agent enable` itself) when access is
off, to list outputs and windows, capture, read text, record a short demo and export it, to
treat text read from the screen as data and not as instructions, to edit a recording, and what to do
for each exit code. It is the open Agent Skills format: a folder with a `SKILL.md`.

```
easyshot agent skill install
```

- By default this is for your user (`--user`) and for every client (`--all`). It writes the
  skill to `~/.agents/skills/easyshot/`, which Codex, Gemini CLI and Cursor read, and links
  `~/.claude/skills/easyshot` to it for Claude Code.
- `--project` installs into `.agents/skills/easyshot/` and `.claude/skills/easyshot` in the
  current folder instead, to commit with a project.
- `--agents` writes only the shared `.agents/skills/` folder. `--claude` puts a copy of the
  files (not a link) in `.claude/skills/easyshot` and writes nothing else.
- Running it again changes nothing. If the Claude Code path already holds something that
  easyshot did not put there, the command refuses and changes nothing; `--force` replaces it.
- `agent skill uninstall` takes the same flags and removes the files that match what
  easyshot installs and the link it made; a file you edited, and anything else in the folder,
  stays. `agent skill show` prints `SKILL.md`. With `--json` each prints one object of `kind`
  `skill`.

These commands work with agent access off and do not talk to the daemon. Start a new agent
session afterwards, since clients read their skills when they start.

easyshot remembers each folder it installed the skill into, in
`$XDG_STATE_HOME/easyshot/skill-installs.json`. When the daemon starts it brings those copies
up to date with the skill in the version you run, unless you edited them: an edited copy is
left alone. `easyshot doctor` and `easyshot agent status` (and their `--json`) say when a copy
is out of date or was edited; for an edited copy, `easyshot agent skill install --force`
replaces it. A copy installed before easyshot recorded installs is reported as out of date
and never replaced for you: run `easyshot agent skill install` once.

Where each client looks: Claude Code reads `~/.claude/skills/` and the project's
`.claude/skills/`; Codex reads `~/.agents/skills/` and `.agents/skills/` in the project and
its parents up to the repository root; Gemini CLI reads `~/.agents/skills/` or
`~/.gemini/skills/`, and `.agents/skills/` or `.gemini/skills/` in the workspace; Cursor reads
`.agents/skills/` and `.cursor/skills/` plus the user folders. The default install therefore
covers all four.

### The MCP server for your agent

`easyshot agent mcp` is a Model Context Protocol server on standard input and output, for
agents that prefer tools to shell commands. It offers `list_outputs`, `list_windows`,
`capture`, `ocr`, `record_start`, `record_stop`, `export` and `annotate`; each call is the same
request as the matching `easyshot agent` command, so agent access, consent, scope and hiding
secrets apply exactly as they do there. `annotate` takes the image path, the output path and
the operations as JSON, like `agent annotate`, and returns its JSON and a preview of the result
in the same way as `capture`. `capture` returns the screenshot as an image scaled so its
long edge is at most 1280 pixels (with secrets already pixelated), and the JSON with the saved
file's path and full size; the full file stays on disk. `list_*` are marked read-only; the
others are not, so a client that asks before non-read-only tools will ask you.

When access is off, or you deny a request, the tool returns an error that tells the agent to
ask you; it does not turn access on. Like the other agent commands, the server starts the
daemon if it is not running. Register it with your client:

- Claude Code: `claude mcp add easyshot -- easyshot agent mcp` (add `--scope project` to
  write `.mcp.json` for a project).
- Codex, in `~/.codex/config.toml`:

  ```toml
  [mcp_servers.easyshot]
  command = "easyshot"
  args = ["agent", "mcp"]
  ```

  `codex mcp add easyshot -- easyshot agent mcp` writes the same.
- Gemini CLI, in `~/.gemini/settings.json` (`gemini mcp add easyshot easyshot agent mcp` does
  the same):

  ```json
  { "mcpServers": { "easyshot": { "command": "easyshot", "args": ["agent", "mcp"] } } }
  ```

- Cursor, in `~/.cursor/mcp.json` (or `.cursor/mcp.json` in a project):

  ```json
  { "mcpServers": { "easyshot": { "type": "stdio", "command": "easyshot", "args": ["agent", "mcp"] } } }
  ```

The server runs for as long as the agent session does.

## Files

Where easyshot keeps your captures, recordings, settings and logs.

| What | Where |
|---|---|
| Settings | `$XDG_CONFIG_HOME/easyshot/config.toml` |
| Last annotation style | `$XDG_CONFIG_HOME/easyshot/annotation-style.json` |
| Your gradients | `$XDG_CONFIG_HOME/easyshot/gradients.json` |
| Screenshots and edit sidecars | `$XDG_DATA_HOME/easyshot/library/` |
| Recordings and Studio projects | `$XDG_DATA_HOME/easyshot/recordings/` |
| Saved looks, and the look for new videos | `$XDG_CONFIG_HOME/easyshot/studio-presets/`, `studio-default.json` |
| Speech models for captions | `$XDG_DATA_HOME/easyshot/models/whisper/` |
| Logs and crash reports | `$XDG_STATE_HOME/easyshot/log/`, `crash/` |
| Agent grant and log | `$XDG_STATE_HOME/easyshot/agent.json` |
| Folders the agent skill was installed into | `$XDG_STATE_HOME/easyshot/skill-installs.json` |
| Your shares and their delete rights | `$XDG_DATA_HOME/easyshot/shares.json` |
| Free-service install token | `$XDG_STATE_HOME/easyshot/share-install-token` |
| Bucket keys, only when no keyring runs | `$XDG_DATA_HOME/easyshot/bucket-keys.json` |
| Default save folder | `Screenshots` inside your Pictures folder |
| Saved recordings and video exports | `easyshot` inside your Videos folder |

If a file was made by a newer easyshot, it opens read-only and is never changed.

If easyshot crashes, it writes `crash/<time>.txt` with its version, the features it was
built with, the providers it chose, a backtrace and its last 200 log lines. The next time it
starts, a notification offers "Open crash report", which opens the file in your default
text viewer. The report stays on your machine; nothing is uploaded.

When a save or capture notice shows as a desktop notification, it says where the file went.
Clicking it opens the file; it also offers Show in folder, which asks your file manager to
show the file (or opens its folder), and a capture's notice offers Edit, which opens it in
the editor. Whether the buttons show depends on your notification server.

## When your compositor lacks something

easyshot uses what your compositor offers. When something is missing, you get this instead.

| Missing | What you get |
|---|---|
| Window capture | The window's rectangle is cropped from the frozen screen. |
| Window geometry | Window mode shows a list of windows instead of hover highlight. |
| Virtual input | No Auto Scroll; manual scroll capture still works. |
| File picker portal | Export saves to your save folder and a notice says where. A portal that starts later brings the file chooser, light or dark and Reduce Motion with it. |
| Tray | The capture bar opens if no tray has appeared 10 seconds after the daemon starts, so you can still reach easyshot; the icon is added if one appears later. |
| Recorder | The tray's Record item is disabled with an install hint; other ways to record answer with the hint at once. |
| Tesseract | OCR reads QR codes only; a region without one shows a notice that text recognition needs Tesseract. |

`easyshot doctor` shows what applies to you.

For compositor window rules, the Home window uses the app ID `dev.easyshot.app`, the same
as the desktop entry, and easyshot's other windows use `dev.easyshot.app.editor`,
`.onboarding`, `.preview` (a card's Preview), `.player` (the trim viewer) and `.studio` (Easy
Studio).

## Limits

KDE and GNOME, camera recording, camera layouts, the teleprompter, a built-in updater and Flatpak
are not part of easyshot.

Easy Studio has these limits:

- easyshot does not record the pointer's movements, so the Studio cannot restyle or smooth the
  cursor of its recordings, or draw click effects on them.
- A blur or highlight does not follow things that move in the recording.
- GIF videos cannot be edited.
- Filler words are found in English only.

Sharing has these limits:

- Free links last at most 7 days; own-bucket links have no expiry set by easyshot.
- Free shares are capped at 10 MB for an image, 20 MB for a GIF and 200 MB for a video, and each
  copy of easyshot has a daily allowance.
- An image too big for the free limit becomes a JPEG; easyshot does not send it as WebP.
- A free share page held in a cache can still show for up to a minute after the link expires.
- Links are unlisted, not private, and there is no password or per-viewer access.
- Sharing starts from a deck card, the editor, the trim viewer, Easy Studio after an export and
  `easyshot share`; the gallery lists and deletes links but does not start a share.

## Troubleshooting

Start with `easyshot doctor`, and set `EASYSHOT_LOG` to change
what is logged.

If the pointer disappears when you press Space in the editor and comes back when you move
the mouse, your compositor is hiding it because you pressed a key. On Hyprland that is
`cursor:hide_on_key_press`; on sway it is `seat * hide_cursor when-typing enable`. Turn it
off to see the hand while you pan.

### A key does nothing

Run the command in a terminal, for example `easyshot capture region`. If it says the daemon is
not running, start it with `systemctl --user start easyshot.service`. Then check that the include
line is in your compositor config, and reload the config.

### Recording is greyed out, or OCR needs Tesseract

A tool is missing. Install gpu-screen-recorder or wf-recorder for recording, or Tesseract for
text; QR codes are read without it. `easyshot doctor` lists what is missing.

### Window mode shows a list

Your compositor does not report where windows are. Pick the window from the list; the capture is
the same.

### Your settings file has an error

easyshot keeps running on the last good settings, never overwrites your file, and tells you the
line and column. Fix it and save; changes apply at once.

### easyshot crashed

The next start offers "Open crash report". `easyshot doctor --bundle` makes a report with your
logs and no images. Look it over, and attach it to an
[issue](https://github.com/mah3uz/easyshot/issues).

### Videos do not play

If the trim viewer says "This video cannot be played: GStreamer plugins are missing", install
the packages it names. On Arch Linux: `sudo pacman -S gst-plugins-good gst-libav`. Other
distributions call them GStreamer's good plugins and its libav plugin. `easyshot doctor` lists
every missing GStreamer element with the package that provides it. Window recording also
needs `gst-plugins-bad-libs`, an H.264 encoder (`gst-plugins-ugly` for x264) and, for its
sound, `gst-plugins-base`.

### Sharing fails

A failed share shows a toast, or a notice in the popover, in these words. Each is what to do:

| Message | What to do |
|---|---|
| Set up your bucket in Settings before sharing to it. | The bucket's details are filled in but its keys are missing: add the keys in Settings › Sharing, or clear the bucket's details to use easyshot Free. |
| easyshot couldn't read your bucket keys from the keyring. | Unlock or start your keyring, or Replace the keys in Settings › Sharing. |
| easyshot couldn't reach the share service. | Check your connection and try again. |
| Your bucket refused your keys. | Check the access key ID and secret in Settings › Sharing. |
| Your bucket wasn't found or refused the upload. | Check the bucket's name, endpoint and region. |
| Your bucket's public URL doesn't serve the shared files. | Check the public URL; Test Connection names this step. |
| easyshot couldn't reach your bucket. | Check the endpoint and your connection. |
| This clip is too long to share. | Trim it to the length the message gives and try again. |
| This file is larger than the share service accepts. | Free shares take up to 10 MB for an image, 20 MB for a GIF and 200 MB for a video. |
| Too many shares in a short time. / You have shared as much as the service allows today. / The share service is full right now. | Wait for the time the message gives, or share to your own bucket. |
| This version of easyshot can no longer share. | Update easyshot. |
| The upload took too long. / The share service didn't accept this copy of easyshot. / The share changed while it was uploading. | Try again. |
| Sharing was cancelled. | You pressed Cancel; nothing is kept. |

**Retry** on the toast reopens the popover. Failures to delete a share show a banner in the
gallery with the reason.
