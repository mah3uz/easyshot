# easyshot — architecture

Companion to `MANUAL.md` (what it does), `DESIGN.md` (why it behaves so), `DECISIONS.md`
(each choice) and `PRIOR-ART.md` (sources).

easyshot is a screenshot, annotation and screen-recording app for Linux/Wayland.
Rust, GPUI for the interface, tiny-skia for rendering. Hyprland, sway and
niri are the v1 compositors.

## 1. What has been run where

The libraries, overlays, editor, shell windows, CLI and daemon are built, and the app runs
end to end. Only what the table lists has been observed; everything else in this document is
design that has not been run on that compositor. Rows name the compositor and date.

| What | Where it ran | Date |
|---|---|---|
| GPUI layer-surface margin, custom cursors at scale 1 and 1.5, drag icon (`es-ui` cursors example) | headless sway 1.12 | 2026-11-01 |
| Wayland probe, output capture at scale 1 and 1.5 (ext-image-copy-capture and wlr-screencopy give identical pixels), output hot-plug events, window capture (`es-wayland`) | headless sway 1.12 | 2026-11-02 |
| Window list with open, focus and close events; clipboard serving PNG, text and uri-list over ext and wlr data-control (read back with `wl-paste`); virtual-pointer scroll; cursor session positions (`es-wayland`) | headless sway 1.12 | 2026-11-02 |
| Backend detection picks ext-image-copy-capture; sway window rects from `GET_TREE` match the captured window size; the editor `for_window` rule floats the window (`es-backend`) | headless sway 1.12 | 2026-11-02 |
| Layer-shell surfaces (overlay, toast, pin) on the right output at scale 1.5, scale gate, pin moved by margins, no decoration padding after GPUI patch P7 (`es-app` platform_ui) | headless sway 1.12 | 2026-11-02 |
| Region selector on a frozen output at scale 1.5: a drag returns an edge-rounded crop of the exact physical size (`es-overlays` capture) | headless sway 1.12 | 2026-11-02 |
| Window mode over a floating window at scale 1.5 returns its 1200×900 frame; the colour picker returns the pixel under the pointer, matching a grim sample (`es-overlays` capture) | headless sway 1.12 | 2026-11-02 |
| Scrolling capture of a terminal scrolled by wheel input: the stitched 948×4230 image holds each visible line once, in order (`es-overlays` scroll, `es-scroll`) | headless sway 1.12 | 2026-11-02 |
| Automatic scrolling of a terminal pager on an output at 2883,182: one click is measured at 60 px, then three clicks per step, and the 800×30000 image holds each line once, in order (`es-overlays` scroll) | headless sway 1.12 | 2026-11-04 |
| Deck of three cards at scale 1.5 with hover tools painted, timers paused while hovered and resumed when the pointer leaves for a pin; a pin opens centred, resizes from its held top-left corner and follows a 150×100 drag exactly, with rounded corners (`es-overlays` deck, pin) | headless sway 1.12 | 2026-11-02 |
| Recording control bar with a fake recorder at scale 1.5 is placed below the recorded area, or above it when there is no room below (`es-overlays` record) | headless sway 1.12 | 2026-11-02 |
| The daemon in test mode at scale 1.5: `capture/region` sent over a private bus, a 304×151 drag, and the 456×227 PNG lands in the save folder with one deck card shown; the card's Edit opens an editor window (`easyshot` daemon, `es-app` pipeline) | headless sway 1.12 | 2026-11-02 |
| The daemon in test mode with a fake recorder at scale 1.5: `record/area`, a dragged area, the control bar placed outside it, `record/stop`, then a video card and a project folder (`easyshot` daemon recording) | headless sway 1.12 | 2026-11-02 |
| The daemon in test mode at scale 1.5: a window shot of a floating terminal, then `capture/previous` after the terminal moved saves the same 900×600 window again; after the terminal closed, `capture/previous` shows the toast and saves nothing (`easyshot` daemon capture) | headless sway 1.12 | 2026-11-03 |
| Headless GPUI windows (hello, component gallery) | no compositor (GPUI headless renderer) | 2026-11-02 |
| First run in a real session: the daemon started by its systemd user unit, the tray icon registered, a region capture, the editor and Settings. Found and since fixed: editor keys unbound, theme setting ignored, tray icon invisible on Qt bars, stuck Space pan, pointer hiding and cursor flicker. Later rounds ran builds with these fixes | Hyprland (first run, partial) | 2026-11-03 |
| Second run in a real session, one monitor at 2883,182 and scale 1. Found and since fixed: scrolling capture stuck on its first frame, area recording failing on the offset monitor, the bar in the frozen frame, a capture started during another hanging the overlay. Later rounds ran builds with these fixes | Hyprland (second run, partial) | 2026-11-04 |
| The daemon in test mode at scale 1.5: scrolling capture of a page that scrolls under an animation stitches past 1200 px; after the capture bar closes, the settle wait reads the layer fade from the compositor (270 ms) and the frozen frame holds none of the bar (`easyshot` platform_scroll, platform_settle) | Hyprland headless output | 2026-11-04 |
| A window on a hidden workspace recorded for 2 s through `WindowRecorder` and `ToplevelStream` gives a playable `screen.mkv` of 61 changing frames; backend detection sets `Caps::RECORD_WINDOW` (`es-backend`) | headless sway 1.12 | 2026-11-10 |
| The daemon at scale 1.5: `agent capture --window` of a shown window, the same window covered by a floating window, and on a hidden workspace each give that window's own pixels at 1920×1080, the size of a crop, with no workspace switch; sway window ids are foreign-toplevel identifiers (`easyshot` platform_agent, platform_previous) | headless sway 1.12 | 2026-11-14 |
| `ToplevelStream` of a window on the test output (`tests/harness/hypr-stream-probe.sh`) keeps about 60 changing frames a second while the window is visible, on a hidden workspace, covered by a fullscreen window, tiled beside another window, moved to a busy hidden workspace and back; each resize fails a few hundred frames with new constraints, none of which end the stream | Hyprland 0.57.2, headless output | 2026-11-11 |
| `agent list windows`, `agent capture --window` and `agent ocr --window` on a window of a workspace no output shows (listed `visible: false`, captured alone at its size × 1.5, solid colour) and on a window covered by a fullscreen window (the capture shows the covered window only); the active workspaces, the focused window and the pointer off the test output are unchanged after each call. The capture reply says `scale` 1.5 on the 1.5 output. Three windows each captured as soon as they opened and moved to a hidden workspace, while Hyprland still failed frames with new constraints: each capture retried until it held the window, at scale 1.5. `agent record start --window` on the hidden window, through the window recorder without sound in test mode, left a video with frames (`easyshot` platform_agent_hidden) | Hyprland 0.57.2, headless output | 2026-11-14 |
| The platform harness starts niri nested on the Hyprland test output and stops it cleanly; the platform tests start and every one skips, so the niri module has not run | niri, nested | 2026-11-04 |
| Third run in a real session, build 7bdf99a: login with the tray only and its return after a panel restart; the short `doctor` summary; Settings Shortcuts without conflicts; videos in the gallery, Home Open and drag-and-drop of images and videos; switching a region pick to a window pick on the same frozen screen; a second capture refused with "A capture is in progress"; Card Actions and the Preview quick look; editor cursors, fonts, backgrounds and your own gradients; area recording, mic and system sound mixed into one track, the draggable control bar; `agent record start --fullscreen`; redaction through `agent capture` | Hyprland (third run) | 2026-11-10 |
| Fourth run in a real session, build 101184a: the file dialogs for Export and Open, the tray menu gone from a frozen capture, Shortcuts read from the binds file, stacked cards that fan out and hide by themselves, a scrolling capture of a page with a sticky header and of VS Code without a repeated minimap, a font size typed in, Bengali text, the control bar placed outside the recorded area | Hyprland (fourth run) | 2026-11-10 |
| Fifth run in a real session, build 6f1d87e: microphone and system sound mixed, muted and exported; error toasts that wait under the pointer; tooltips after 1.5 s; the recording bar's Mute, Stop and Discard fades; a card's Preview window rule written to the binds file | Hyprland (fifth run) | 2026-11-11 |
| Window recording through easyshot's window recorder on the maintainer's desktop: a covered window, a window on another workspace, a resize letterboxed into the first size, system sound and microphone in step with the picture, the window closing (file kept, notice), the pointer | Hyprland (live) | 2026-11-11 |
| Scrolling capture of a long web page in Chromium on the maintainer's desktop: manual wheel scrolling and Auto Scroll, region and window modes, the right-edge scrollbar cut off the saved image, the pointer parked on the capture bar between Auto Scroll steps (build 2893cf1) | Hyprland (live) | 2026-11-11 |
| Sharing a capture from its deck card to easyshot Free, end to end against the deployed share service (`share.easyshot.site`, bucket `easyshot-shares`, media on `m.easyshot.site`; a Cloudflare Worker with the Durable Object ledger): the link copied, the page opened | Hyprland (live) | 2026-11-12 |
| The gallery's date groups, wrapped names and previews of a library of 109 items; a delete to the Trash and its message with Undo, then still shown at the top of the screen (build 4f538b5) | Hyprland (live) | 2026-12-26 |
| A binds file in the form easyshot writes for sway, missing when sway starts: after the file is written and `swaymsg reload` runs, Super+Shift+S and Print start their commands (a stand-in `easyshot`, keys from a virtual keyboard) | headless sway 1.12 | 2026-12-26 |
| The gallery's file management tried by the maintainer, who found it working; which of dragging out, pasting copied files and Save to Folder were tried was not recorded | Hyprland (live) | 2026-12-26 |

Not run live: sharing to your own bucket against a real S3 or R2 bucket; the Secret Service
keyring path for bucket keys; sharing from the editor, the trim viewer and the CLI; the
gallery's share actions; Copy on a recording card;
the share page's full-size view outside headless Chromium (Firefox and Safari have not been
checked).

Not run: the niri module on niri (it is tested only against recorded replies and fake
sockets), any other compositor, the packages installed from the AUR; rotated outputs; 10-bit
formats; wlr-screencopy older than version 3.

## 2. Design rules

easyshot avoids duplicated stores, god files and singletons, and is built to grow across compositors, desktops and distros:

1. Layered crates, with dependency direction enforced in CI.
2. One owner per concern: one writer per file format, one renderer, one shortcut
   catalogue, one route vocabulary.
3. Capability providers, not compositor branches.
4. Small entities and typed events in the UI. No god models and no service singletons.
5. Every persisted format is versioned and migratable, writes are atomic, and the user's
   hand edits are respected.
6. Every user-visible string comes from a catalogue, and every control is accessible.

## 3. Process model

One binary, `easyshot`.

- `easyshot daemon` is a long-running GPUI application (`QuitMode::Explicit`). It owns the
  tray, the D-Bus name `dev.easyshot.app` (the single-instance lock), every window and
  overlay, the capture and recording engines and the clipboard sources. A systemd user unit
  (`easyshot.service`) or XDG autostart starts it. At start it opens and closes a 1x1
  transparent layer surface so the first real overlay avoids the cold `open_window` cost.
- `easyshot <command>` is a thin CLI with no GPUI init. It calls
  `dev.easyshot.app.Command(route, args)` on the session bus. If the name is not
  owned it starts the daemon (D-Bus activation, or a spawn fallback), waits up to 3 s, then
  calls.
- `easyshot open <url>` handles `easyshot://`.
- Global shortcuts on Hyprland and wlroots are the user's own compositor binds calling the
  CLI.
- Sharing talks to the share service in `services/share/`, a Cloudflare Worker with a Durable
  Object ledger and an R2 bucket, through `es-share`. The daemon's share job is the only caller;
  the wire contract is `services/share/PROTOCOL.md`, and how to test and deploy the service is
  `services/share/README.md`.

`Command` returns a `job_id` at once. The CLI waits on `JobFinished(job_id, status,
result)` with no timeout; Ctrl+C calls `Cancel(job_id)`. `JobFinished` is sent only to the
connection that issued the command, and only that connection may cancel the job. Routes are
parsed off the bus executor; `open` reads the file through a non-blocking, no-follow handle
that must be a regular file. If the daemon disappears the CLI exits with code 3. The bus is the session bus only; directories are created 0700 and files
0600.

Routes are one closed vocabulary (`es-protocol::Route`) shared by the CLI, URLs, tray,
D-Bus, shortcuts and notifications. The URL scheme accepts exactly nine routes with no
arguments (`capture/region`, `capture/fullscreen`, `capture/window`, `capture/scroll`,
`record`, `ocr`, `color-picker`, `home`, `settings`). `home`, `gallery` and `settings`
open the one Home window (`es-shell::home`) on its tab. D-Bus `Command` rejects anything outside the
closed `Route`; `open <path>` canonicalises the path and requires a regular image or video file of an accepted type. `share <path>` takes the same checks (or a `.easyshotrec` folder holding its video) and is not in the URL allowlist; the daemon prepares the file off the GPUI thread (`es-app::share::prepare`: an image over the target's cap is re-encoded once as JPEG through `es-render`, a video by `share_plan` and `export_share`) and answers the job with the page link.
`studio` opens the Studio's start window (`es-shell::studio_start`); `studio <path>` opens the
Studio on a video, or on a `.easyshotrec` folder holding a `capture.json`. It is not in the URL
allowlist, and a build without the `studio` feature answers it as unsupported. The binary started
under the name `estudio` is `easyshot studio`: every word after it is that command's.

Every recorder helper runs in its own process group beside a `/bin/sh` watcher in that
group. The watcher reads a pipe only the daemon writes: a newline after the helper is reaped
ends it; end of file means the daemon died, so it sends SIGINT to the group and SIGKILL ten
seconds later. A parent-death signal is not used because the kernel drops it on exec of a
binary with file capabilities, as gpu-screen-recorder often is. gpu-screen-recorder's IPC
socket lives in a fresh 0700 folder.

## 4. Crate graph

Arrows point only downward. `just layers` enforces it.

```
Layer 0  pure data — no IO, no GPUI, no tokio/zbus/wayland
  es-geom      Point/Size/Rect/Affine (kurbo), Rgba, BezPath; geometry, paths, dash, freehand, arrows
  es-model     serde schemas for every persisted format with version envelopes and migrations;
               pure policies after_capture_plan() and resolve_new_capture_look()        → es-geom
  es-protocol  Route + RouteArgs, SettingsPage, JobStatus, URL allowlist parser, D-Bus names,
               the shortcut catalogue
Layer 1  pure compute
  es-text      bundled and installed fonts by family name, cosmic-text layout, outlines  → es-geom
  es-anno      editor engine: state machine, undo, hit-test, crop, DrawList build        → es-geom, es-model, es-text
  es-render    tiny-skia DrawList painter, effects, beautify composer, image ops, export → es-geom, es-model, es-anno, es-text
  es-scroll    scroll stitching on plain BGRA frames                                     → es-geom
  es-ocr       tesseract runner, QR (rxing), smart-redaction rules                       → es-geom
  es-studio    video editing without IO: the source moment each output frame shows, edits, motion → es-geom, es-model, es-render
Layer 2  IO and system mechanisms — no GPUI
  es-store     the only writer of every file: atomic writes, config (toml_edit), state,
               history index, deck staging, presets, sidecar, retention, naming,
               a recording folder's JSON files                                           → es-model
  es-share     the share service client (ureq, rustls), proof-of-work, share page filler  → es-model
  es-wayland   our own wayland-client connection: registry probe, outputs, capture
               protocols, foreign-toplevel, data-control clipboard, virtual pointer       → es-geom, es-model
  es-desktop   freedesktop over D-Bus: Command service/client, tray, notifications,
               portals, trash, autostart, sound (feature)                                → es-protocol
  es-record    recorder providers, the window recorder (GStreamer), audio devices, input streams, project folder, clip export        → es-store, es-model, es-protocol, es-geom
  es-compose   draws one frame of an edited video from a FramePlan, with wgpu            → es-geom, es-model, es-anno, es-text, es-render
  es-media     decoding, exact seeking and facts about a video file (GStreamer)          → es-model
  es-whisper   speech to text with whisper.cpp in a child process: engine, worker, client, model downloads → es-model, es-store
  es-project   opening, locking and saving one video project: a recording folder, its edits and its transcript → es-model, es-store, es-studio, es-media, es-whisper, es-engine, es-render
  es-engine    turns an edited video's document into its sound and its frames            → es-model, es-studio, es-media, es-compose
  es-backend   capability traits, Caps, the provider registry, compositor modules,
               test-mode decorators, doctor report                                       → es-wayland, es-desktop, es-record, es-protocol, es-geom, es-model
Layer 3  GPUI
  es-ui        tokens, theme, components, motion, icons, strings, a11y helpers           → es-anno, es-geom, es-model, es-protocol, es-text, gpui-component
  es-app       Services global, PlatformEvent pump, RouteDispatcher, Jobs, Windows,
               CaptureCoordinator, platform_ui seams, toasts, errors::present            → layers 0–2, es-ui
  es-editor    EditorSession entities, canvas, toolbar, inspector, footer                → es-app, es-ui, es-anno, es-render, es-text, es-store, es-ocr
  es-studio-ui StudioSession: one open video project's edits, undo, selection and saving;
               StudioWindow: canvas, toolbar, playing, closing                           → es-app, es-ui, es-engine, es-project, es-studio, es-whisper, es-media, es-store, es-protocol
  es-overlays  selector, window mode, loupe, countdown, scroll UI, deck, pins, bars,
               recording UI, trim player                                                 → es-app, es-ui, es-render, es-scroll, es-store
  es-shell     settings, gallery, onboarding, tray model, the Studio's start window      → es-app, es-ui
  easyshot     bin: clap → cli::run (no GPUI) | daemon::run                              → all of layer 3
  es-testkit   dev-only: shared headless-window test helper; never a normal dependency  → gpui, es-geom
```

The app uses es-studio-ui only when built with its `studio` feature, which releases have on.
The `easyshot agent studio` command is in every build. It reads `[agent] enabled` itself and
refuses while it is off, as the daemon's gate does. It needs no daemon, except while
a window has the project open: then the window's document is read and edited over D-Bus
(`agent/studio-*`), since the window holds the project's lock. The command uses es-project,
es-studio, es-media, es-engine, es-compose and es-whisper. es-project makes a project's
transcript, which `easyshot agent studio transcript --build` starts, with the hidden
`easyshot transcribe-worker` as its child process: it answers one request on its standard
input and output, before anything that opens a display, a bus or a log.

Layer-3 crates may depend on any layer 0–2 crate; the arrows list only the layer-3 edges.

Enforcement:

- `just layers` reads `cargo metadata` and fails if a layer 0, 1 or 2 crate depends, even
  transitively, on `gpui*`, `es-ui` or a layer-3 crate, or if a layer 0 or 1 crate depends
  on `tokio`, `zbus`, `wayland-client` or `ashpd`.
- `just grep-guard` fails if `hyprctl`, `HYPRLAND_INSTANCE_SIGNATURE`, `.socket2.sock`,
  `SWAYSOCK` or `NIRI_SOCKET` appear in `crates/` outside
  `crates/es-backend/src/{hyprland,wlroots,niri}/` (`tests/harness/` and `docs/` exempt).
  It also fails if the word `unsafe` or `unsafe_code` appears in a `.rs` file or
  `Cargo.toml` under `crates/` outside `crates/es-wayland/`, so no crate can allow it, and
  if an atomic file write (`.persist(`, `tempfile_in(`, `.easyshot-tmp-`) or pretty JSON
  output (`serde_json::to_vec_pretty`, `serde_json::to_writer`) appears outside
  `crates/es-store/src/` (test folders exempt).
- `just gpui-guard` fails if a second gpui, zbus or wgpu copy appears (`cargo tree -d`).

Cargo features cover only what changes system dependencies or must never ship: `hyprland`,
`wlroots`, `niri` (default on); `player`, `sound`, `evdev-input`, `studio` (on in releases); `test-hooks` (never in release builds);
`dev-inspector`. Everything else is runtime detection.

## 5. Threads and async

- GPUI main thread: UI, windows and every entity.
- Platform runtime: one tokio multi-thread runtime for zbus, ashpd, ksni, notify-rust and
  GStreamer bus watches. Inbound, one `async_channel<PlatformEvent>` pump into GPUI;
  outbound, typed handles that send over channels and never block the UI.
- Wayland worker (`es-wayland`) has its own connection: capture, window lists, output
  hot-plug, the clipboard server, virtual pointer and cursor session. Frames return as
  `Arc<Frame>`.
- Compositor IPC lives inside each `es-backend/src/<compositor>/`: short-lived socket
  requests with a 50 ms timeout plus one event-reader thread. Only pointer queries may run
  on the GPUI thread.
- CPU work (effects, export, thumbnails, OCR, stitching) runs on GPUI's background
  executor with `rayon` for pixel loops, each job under `catch_unwind`.

## 6. Providers

Capability traits are defined in the lowest crate that implements them: `Shortcuts`,
`Tray`, `Notifier`, `FilePicker`, `Appearance` in es-desktop; `Recorder` in es-record;
`CursorSource` in `es-model::platform`; the rest (`Capture`, `WindowList`, `PointerQuery`,
`BindHelper`, `Clipboard`, `VirtualInput`, `ScreenLock`) in es-backend. Each is
independent and optional.

Each capability has an ordered list of providers. `Backend::detect(probe)` picks the
highest-priority provider whose `probe()` returns `Some` and whose `build()` succeeds, and
records the chosen and rejected providers (with the reason) for logs and `easyshot doctor`.
`EASYSHOT_PROVIDER_<CAP>=<name>` forces a choice. `Caps` is derived from the chosen
providers and the probed tools, never set by hand. `Caps::FOCUS_WINDOW` comes from the
window list provider, which can also list every window on every workspace; recording a
window on a workspace no output shows focuses it first and waits up to a second for an output
to show it. Agent requests never focus: they capture and record such a window alone, with
`Caps::CAPTURE_WINDOW` and `Caps::RECORD_WINDOW`, or answer `unsupported`.

The recorder providers are gpu-screen-recorder, then wf-recorder. Separately,
`Backend::window_recorder` is es-record's `WindowRecorder` fed by `es-wayland`'s
`ToplevelStream` through a small adapter in `es-backend/src/wayland/window_record.rs`. It exists,
and `Caps::RECORD_WINDOW` is set, only when ext-image-copy-capture was chosen, the compositor
has the ext toplevel capture source and GStreamer has an H.264 encoder. The daemon uses it for
a `RecordSource::Window` and the chosen recorder provider for everything else, so a window
recording on niri 26.04 or an older compositor records the window's rectangle as before.

The window recorder has three threads per recording. The capture thread (`es-wayland`, its
own Wayland connection) requests a frame of the toplevel at most as often as the target frame
rate and posts it to a one-slot mailbox, where a newer frame replaces an untaken one. The
pacer thread (`es-window-pacer`) wakes on the GStreamer pipeline clock, takes the newest frame
or repeats the last one, letterboxes it into the first frame's size and pushes it into an
`appsrc`. GStreamer encodes (nvh264enc, vah264enc, then x264enc, each pre-rolled on the first
frame before the clock starts) and muxes into `screen.mkv` from its own streaming threads. The
GPUI thread only holds the handle. es-record therefore depends on GStreamer; the other
recorders still run as child processes.

Startup never calls a method on a name that might only be activatable: the probe lists names
and asks who owns them, introspects the portal through its owner's unique name, and
`DesktopNotifier::connect` sends nothing to `org.freedesktop.Notifications` unless it already
has an owner. Capabilities, and so whether actions are offered, are read when the name gains an
owner or at the first notification. `ActionInvoked` is matched on the interface, so it
survives a change of server.

`Backend::caps()` is read live, not fixed at startup: `NOTIFY_ACTIONS` is what the notifier
knows now, and `FILE_PICKER`, `APPEARANCE` and `PORTAL_SHORTCUTS` follow the portal. The daemon
calls `Backend::follow_portal`, one thread that watches `NameOwnerChanged` for
`org.freedesktop.portal.Desktop`; when the owner's interfaces change it re-runs selection for
files, appearance and shortcuts with the same probe and registry, swaps them, updates the
report and sends one message on `portal_changes()`. The daemon's one listener re-subscribes to
shortcut and appearance events and replays the current appearance. Losing the owner removes
the three. Test mode never follows the portal. Doctor's report from the daemon is built per
request.

The `wayland::*` providers are chosen by protocol globals, not compositor name. Any
compositor with layer-shell and a capture protocol works without new code. Compositor
modules add only what protocols cannot give: `hyprland/` (window rects and z-order, cursor
position, bind check), `wlroots/` for sway (tree rects, focused output,
bind snippet) and `niri/` (derived window rects with no z-order, focused output,
bind snippet; capture uses wlr-screencopy).

Degradation, each reported by doctor:

| Missing | Behaviour |
|---|---|
| window capture source | crop the window rectangle from the frozen frame |
| window geometry | window mode becomes a picker list; with no toplevel list, Window items are disabled with a tooltip |
| pointer query | last surface with pointer focus, then the focused output, then the first output |
| virtual input | Auto Scroll hidden; manual scroll capture remains |
| file picker portal | Export writes to the save folder, with a toast and a doctor hint |
| appearance portal | theme "system" means dark; Reduce Motion off |
| tray watcher | the tray waits for one and registers when it appears or restarts; capture bar shown if none appeared 10 s after the daemon started |
| recorder | tray Record disabled with an install hint; other starts answer with it at once |
| tesseract | OCR returns QR codes only; no codes gives a notice that Tesseract is needed |
| cursor source | clicks in `input.json` have no position |
| screen lock report | a lock is seen only through logind: `LockedHint`, or a Lock signal until an Unlock |
| `input` group | `input.json` is empty; a toast at start and a doctor hint give the fix |

## 7. Storage

`es-store` is the only writer of every file easyshot keeps, a recording folder's
`capture.json`, `input.json` and `project.json` included (`es_store::recording`, which
es-record calls). Videos, posters and exports are written by GStreamer and ffmpeg.

| What | Path |
|---|---|
| Config | `$XDG_CONFIG_HOME/easyshot/config.toml` |
| Editor style preset | `$XDG_CONFIG_HOME/easyshot/annotation-style.json` |
| Background presets | `$XDG_CONFIG_HOME/easyshot/background-presets.json` |
| Video style and export presets, format `easyshot.studio-preset` (`es_store::studio_presets`, one file each; a newer or damaged one is listed as unusable and not written), and the preset new recordings start with, `easyshot.studio-default`; the Studio's side panel writes the looks and that choice, and `es_project::open_with_default_look` reads them for the Studio and `agent studio`; nothing reads or writes the export presets | `$XDG_CONFIG_HOME/easyshot/studio-presets/<uuid>.json`, `studio-default.json` |
| User gradients | `$XDG_CONFIG_HOME/easyshot/gradients.json` |
| Skill installs, the folders `agent skill install` wrote and a hash of what it wrote; the daemon refreshes unedited copies at start | `$XDG_STATE_HOME/easyshot/skill-installs.json` |
| Shares | `$XDG_DATA_HOME/easyshot/shares.json`, the links easyshot made with their delete rights; 0600 |
| Share install token | `$XDG_STATE_HOME/easyshot/share-install-token`, plain text, 0600 |
| Bucket keys, the file fallback when no keyring is available | `$XDG_DATA_HOME/easyshot/bucket-keys.json`, 0600 (not in config, which is often synced as dotfiles) |
| Library | `$XDG_DATA_HOME/easyshot/library/` (`<name>.png`, `.png.easyshot` sidecar, `.base.png`) |
| History index | `library/index.json`, a cache rebuilt by scanning `library/` |
| Deck staging | `$XDG_DATA_HOME/easyshot/deck/<uuid>/` |
| Recordings | `$XDG_DATA_HOME/easyshot/recordings/<name>.easyshotrec/` (`screen.mkv`, `poster.jpg`, `input.json`, `project.json`, then `capture.json` last, when the recording is finished) |
| Video edit document, format `easyshot.edit`; no part of the app reads or writes it | `edit.json` in the recording's folder |
| Speech models (`es_store::models`, checked by hash before they get their name; the Studio downloads one when captions are made) | `$XDG_DATA_HOME/easyshot/models/whisper/`, a download under way as `.part` |
| Recording data streams, formats `easyshot.pointer`, `.clicks`, `.keys`, `.focus` and `.markers` (`es_store::streams`, which can also make the first three from `input.json`); no part of the app reads or writes them | `pointer.jsonl`, `clicks.jsonl`, `keys.jsonl`, `focus.jsonl`, `markers.jsonl` in the recording's folder |
| Video edits, format `easyshot.edit` (`es_store::edit`, written only while holding the lock; opened through es-project) | `edit.json` and the lock `edit.lock` in the recording's folder |
| Undo and redo steps of `agent studio`, format `easyshot.edit-history` (`es_store::edit_history`, written only while holding the same lock, after `edit.json`; a link is not followed). They count only while the document they belong to is the one in `edit.json`; at most 50 undo steps and 8 MB. The window neither reads nor writes it | `edit-history.json` in the recording's folder |
| The videos exported from a project, format `easyshot.exports` (`es_store::exports`, written when an export ends, from the window or `agent studio export`, with no lock; the last 50). Opening one of them in the Studio, while its size and time of change are as noted, opens that project | `exports.json` in the recording's folder |
| What was said in a project's videos, format `easyshot.transcript` (`es_store::transcript`, written only while holding the same lock; made through es-project) | `transcript.json` in the recording's folder |
| Sound on its way to a transcript | `cache/transcribe/` in the recording's folder, 0700, locked by the run that uses it and removed at its end; the next run removes what a killed one left |
| Outside videos copied into a project (`es_store::sources`) | `sources/` in the project's folder; a linked one stays where it is |
| Recovery journal | `$XDG_STATE_HOME/easyshot/recovery/<session>.json`, edited base `<session>.base-<uuid>.png` |
| State | `$XDG_STATE_HOME/easyshot/state.json` |
| Logs, crash reports | `$XDG_STATE_HOME/easyshot/{log,crash}/` |
| Thumbnails | `$XDG_CACHE_HOME/easyshot/thumbs/` |
| Built-in wallpapers, written on first use | `$XDG_DATA_HOME/easyshot/wallpapers/wall-<n>.jpg` |
| Temp | `$XDG_CACHE_HOME/easyshot/{clipboard,drag,unstaged,share,video-copies}/`; sockets in `$XDG_RUNTIME_DIR/easyshot/` |

Format rules:

- Every JSON file is `{ "format": "easyshot.<kind>", "version": N, ... }`.
- A `.jsonl` stream has that object as its first line and one record on each later line. It
  is appended to, not replaced: a last line cut off by a crash is left out when reading and
  removed before the next append; any other line that does not read is an error.
- `es-model` has `migrate(kind, version, value)`, with a fixture for every shipped version
  under `tests/fixtures/formats/<kind>/v<N>.json` (`.jsonl` for a stream), tested forever.
- A file with a newer version opens read-only, is never written, and shows "Created by a
  newer easyshot".
- Every write but an append to a stream is temp file, fsync, rename.
- If `config.toml` fails to parse, keep running on the last good config, never overwrite
  it, and notify with line and column. Unknown keys are logged and kept.
- The config file is watched; edits are reloaded, validated and applied live.

The keys and defaults of `config.toml` are the `es_model::Config` type.

A wallpaper path in a document opened from disk is kept only when it names a file in the
wallpapers folder or one the user picked (the recent list in `state.json`); otherwise it opens
as a missing wallpaper. `es_store::wallpapers::read` reads only a regular file of at most
64 MiB through a non-blocking, no-follow handle. Images from disk decode through
`es_store::decode` (32768 px a side, 256 MiB per decode).

## 8. App structure (es-app)

- The `Services` GPUI global holds handles, not state. `daemon::start` initialises them in
  a fixed order. No service lives in a `static`, and no code reaches stores directly.
- One pump task reads `PlatformEvent` (command, tray, shortcut, notification action,
  appearance, outputs, windows, config file change, recorder, and `TestInject` under
  `test-hooks`) and dispatches typed handlers.
- `RouteDispatcher::dispatch(route, origin, cx) -> JobId`: capture and record routes go to
  the `CaptureCoordinator`, the single owner of what is being captured. It is a state
  machine, Idle, Picking (the selector is open on frozen frames) or Committed (countdown,
  running scroll capture, saving and processing), and nothing is queued. A request while
  Picking takes the pick over through `SelectionFlow::switch` on the same frames (a new
  mode switches the view, fullscreen takes the frozen output, previous closes the picker
  and grabs afresh); a request for the mode the flow shows now (`SelectionFlow::showing`)
  closes it. The replaced job is answered Cancelled at takeover (`Jobs::answer`), and its
  cancel no longer reaches the work; the replacing job is told the outcome. A request
  while Committed is refused with the "A capture is in progress" toast, except a second
  scroll trigger, which stops the scroll. The capture bar's recording-area pick is an
  ordinary pick of kind `Area`, handed back to the bar unless another request takes it
  over. A capture that closed the bar, a Previous takeover that closed the picker, a
  countdown that ended and a scroll capture that closed the picker wait with
  `capture_coordinator::settle` before freezing or grabbing: a compositor can keep drawing a
  closed layer surface while it animates it away (on Hyprland its layer fade, measured at
  about 250 ms on a 270 ms `fadeLayersOut`). The wait is what the `fade` provider
  (`LayerFade`, Hyprland only: `animations:enabled` and the longer of `layersOut` and
  `fadeLayersOut`, read when the wait starts) reports plus `REPAINT_MARGIN` (50 ms), or
  `UNMAP_SETTLE` (150 ms) without one. A capture routed from the tray (`Origin::Tray`, so a
  click in the host's menu) waits `TRAY_MENU_CLOSE` (230 ms) plus `REPAINT_MARGIN` before
  freezing, overlapping any settle: the click reaches us before the host hides its menu, and
  DankMaterialShell hides it 80 ms after the click and fades it for 150 ms. Agent captures and agent recording
  starts take a `Claim`, which refuses while anything runs; agents get
  `invalid_arguments` "busy". A recording holds the coordinator through its start delay
  and releases it once the recorder runs, so screenshots run during a recording, and
  `Recordings::admit` still refuses a second start. Window
  routes go to the `Windows` registry, which focuses an existing settings, gallery,
  editor or Studio start window instead of opening a second; `Jobs` owns `job_id -> (Task, cancel)`.
- es-app defines the seam traits and registries. Higher crates register implementations at
  daemon start.
- After capture, `es_model::after_capture_plan(variant, &Config) -> Vec<Step>` is pure;
  `pipeline.rs` only executes the steps.
- `SettingsModel::update` emits `SettingsChanged(SectionMask)`; a 300 ms debounced writer
  goes through `es-store`.
- The gallery watches the library and video folders (`es_store::watch`) and rescans the
  history when they change. Its messages go through `Gallery::tell`: a `ToastHost` inside the
  window while the gallery is on screen, else the toast router's desktop surface.
- The `Shares` entity (in `Services`) is the share engine. `start` runs the upload on its
  own std thread, where the target is built (the free service, or the user's bucket with
  keys from the Secret Service keyring, falling back to `es-store`'s key file), and sends
  the target's events over a channel to the GPUI thread. There they are emitted as
  `ShareJobEvent`: `Reserved` (the link is copied), `Progress`, then `Done` once the record
  is saved to `easyshot.shares` and the capture's history entry carries the link, or
  `Failed` with a closed `ShareFailure` the app words itself. `cancel` emits `Cancelled` at
  once and only sets the thread's flag; nothing more is emitted for that job, and an upload
  that finishes anyway is deleted. `delete` runs on a thread and forgets the record when the
  share is deleted or already gone; at most four run at once and the rest wait in `Shares`,
  so a bulk delete goes on after the gallery closes. Expired free records are dropped at
  load and hourly.
- The editor is an `EditorSession` of small entities (doc, viewport, look, crop, io). The
  toolbar, inspector and footer observe only their own entities, so a stroke never rebuilds
  the inspector.

## 9. Errors, logging and crash safety

- Each library crate has `pub enum Error` (thiserror, `#[non_exhaustive]`) and its own
  `Result`. `anyhow` only in layer 3 and the binary. `clippy::unwrap_used` is denied in
  non-test library code.
- One presenter, `es_app::errors::present`, turns an error into a toast, notification,
  inline message or nothing. D-Bus maps Cancelled to `"cancelled"` and every other error to
  `"error"`.
- Logging is `tracing` to stderr plus daily rotation keeping 7 files; filter with
  `EASYSHOT_LOG`. Window titles, clipboard contents, OCR text and paths under `$HOME` are
  logged only at `debug`.
- Recovery journal: after each committed undo entry or background change, debounced 2 s, the
  editor writes `recovery/<session>.json` atomically (sidecar document, base image path and
  revision), deleted on save or discard. At startup each journal reopens in the editor with
  the background it holds, never the look for new captures.
  When crop, rotate or flip has changed the base, the journal also references
  `<session>.base-<uuid>.png` with those pixels. It is encoded off the main thread only when
  the base revision changed, written under a new name before the journal that references it,
  and the older one is deleted only after that journal is on disk, so a crash at any point
  leaves a journal whose files match. One lock per session orders the writes; a write that a
  newer one or a removal overtook is dropped. A missing or unreadable staged base reopens the
  original base with a warning. A journal that does not parse or migrate is logged and removed
  with its staged bases at startup; the editor opens normally.
- A panic hook writes `crash/<ts>.txt` (version, features, chosen providers, backtrace, last
  200 log lines, kept in an in-memory tracing layer); the next start offers "Open crash
  report" and renames the file to `<ts>.reported.txt` so it is offered once. Nothing is
  uploaded. CPU jobs run under `catch_unwind`.

## 10. Hotkey to deck card

1. The user's compositor bind runs `easyshot capture/region`. The CLI calls `Command` on
   the session bus (starting the daemon if needed) and gets a `job_id`.
2. The daemon's pump turns the call into `PlatformEvent::Command`; `RouteDispatcher`
   submits it to the `CaptureCoordinator`, which starts it, folds it into the running pick
   or refuses it.
3. The coordinator asks the `Capture` provider for a frame of the output under the pointer
   and opens the selector through `Surfaces` and `SelectionFlow`. The frame is frozen.
4. The user selects a region. The frame is cropped (`es-render`).
5. `after_capture_plan` returns the steps for the variant and config; `pipeline.rs`
   executes them. The frame is first turned upright by its output transform. When the
   new-capture look (`resolve_new_capture_look`) draws anything, `es-render` composes the
   image inside it; the card, the clipboard and the save folder get that image and the raw
   pixels are kept beside it.
6. The library is written only through `es_store::commit` / `commit_new`: the image, its
   `.base.png` raw pixels and the sidecar holding the look, so the editor reopens it with the
   look editable. The pipeline (`pipeline.rs`) and a deck card's Save (`deck_save.rs`) both
   use it; a capture without a look is a plain image. The deck stages a capture only to show
   a card that is not yet in the library. A capture that is only pinned or opened in the
   editor lives in `$XDG_CACHE_HOME/easyshot/unstaged/` instead, as do the copies a card
   hands to the editor or a pin, so nothing unsaved returns as a card after a restart.
   The daemon purges that directory of files a day old at start.
7. The deck shows a card.
8. `JobFinished` returns to the waiting CLI.

Run through the daemon in headless sway and, in part, on Hyprland (see section 1).

## 11. Build and test

Rust 1.98.1, pinned in `rust-toolchain.toml`. `[profile.dev.package."*"] opt-level = 2`,
because GPUI is too slow unoptimised. `[profile.dev]` keeps line tables only for workspace
crates, no debug info for dependencies and no incremental output; `[profile.dbg]` is dev with
full debug info. `[profile.release]` uses thin LTO, one codegen unit
and stripped symbols; `[profile.fast]` is release without LTO for local installs and bench
iterations; it builds the pixel crates (tiny-skia, png, image, libblur, es-render and the
others listed in `Cargo.toml`) with one codegen unit, so its timings match a shipped build.

The install files (desktop entry, `easyshot://` handler, systemd user unit, D-Bus activation
file, AppStream metainfo) are templates in `packaging/data/`; `packaging/stage.sh` fills in the
app ID from `scripts/app-id.sh` and the PKGBUILD installs them. The packages
are checked only by the desktop-file, AppStream and systemd validators and have not been
installed. The Arch
packages' install script enables `easyshot.service` for all users (`systemctl --global`),
starts it for each logged-in user on install, and restarts it where it is running on upgrade.
The unit carries `ConditionUser=!@system`, so a display manager's greeter session (sddm,
gdm), which runs as a system user, never starts it.

Decoded wallpapers live in one `WallpaperCache` (4 images, 192 MB), and the pictures the
editor shows count against one 256 MB `ImageBudget` (LRU); both are shared by every window
through the `ImageStores` global. An evicted picture is dropped by its window on its next
frame and built again when needed; a picture held again before that frame stays.

Test environments are described in `CONTRIBUTING.md`: unit tests per crate, headless GPUI
windows (through the dev-only `es-testkit`), a Hyprland headless output, headless sway and
niri.

| Check | Harness |
|---|---|
| Geometry, engine, store, OCR, render, export | unit |
| Editor, settings, gallery, player UI; canvas performance | headless windows |
| Scrolling capture, the settle wait after a surface closes; fractional scale | Hyprland headless output |
| Generic providers, sway module, input-region pass-through, Auto Scroll | headless sway |
| wlr-screencopy-only capture, niri module | nested niri (harness only; every platform test skips) |
| IME, drag-out, real clipboard paste, GSR recordings with KMS, binds, Orca | manual with the maintainer |

Lints are in `[workspace.lints]`. `dead_code` warnings are fatal in the gate. `just file-size` fails on
any `.rs` file over 600 lines outside `vendor/`.

## 12. Strings and accessibility

Strings use `i18n-embed` and `i18n-embed-fl` (Fluent), with `i18n/en-US/<crate>.ftl` per
layer-3 crate and `fl!("id")` checked at compile time; `just i18n-check` asserts every
required string id exists and no id or icon goes unreferenced unless `scripts/unused-ids.allow` keeps it. v1 ships English. GPUI's AccessKit support over AT-SPI is used:
every `es-ui` component sets role, label and value, and the canvas exposes zoom and the
selection count.
