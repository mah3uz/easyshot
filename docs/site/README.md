# easyshot website

The marketing site and how-to guide for easyshot, in `docs/site/`. Nuxt 4 with Tailwind CSS
v4, generated as a static site and served by Cloudflare Workers static assets.

## Pages

- `/`: the home page (`app/pages/index.vue`)
- `/how-to`: the step-by-step guide (`app/pages/how-to.vue`)
- `/terms`: the Terms of Service for easyshot Free (`app/pages/terms.vue`)
- `/sitemap.xml` and `/robots.txt` are made at build time from `server/routes/`

The mock-ups (recording bar, Easy Studio) are HTML in `app/components/`, so they theme
themselves. The pages inside them are real captures; the app around them stands in for real footage, see "Media to replace" below.

The logo comes from `branding/`, the editor's background swatches from the app's own
wallpapers (`assets/wallpapers/`), and icons from its Lucide set (`assets/icons/lucide/`).

## Captures

The home page follows one story: an order in a small coffee shop lists a discount but forgets
to take it off the total. It is captured, marked, recorded, edited and shared as "Wrong total
on order #1042". Copy, captions and titles in the mock-ups keep to it.

The pictures in the mock-ups are real easyshot captures of the shop's pages, which are made up
and live in `demo/index.html` (`#orders`, `#order`, `#checkout`, `#delivery`; not deployed).
They are listed in `app/utils/shots.ts` and served from `public/img/shots/` as WebP at 400,
640, 1080, 1600 and 2200 px wide (`<name>-<width>.webp`), picked with `srcset`. Each sits on a
drawn landscape, `public/img/landscape.svg`, shown if a file fails to load.

To retake one, open the page in a 2200×1238 window, capture the window, and write the five
sizes:

```bash
chromium --window-size=2200,1238 --app="file://$PWD/demo/index.html?width=2200#order"
easyshot agent list windows --json
easyshot agent capture --window ID --json
magick CAPTURE.png -gravity north -crop 2200x1237+0+0 +repage -resize 1080x -quality 86 public/img/shots/order-1080.webp
```

Then run `npm run og`, whose picture uses the `order` capture.

## Theme

Colours are CSS tokens in `app/assets/css/main.css`, mapped to Tailwind with `@theme inline`
(`bg-bg`, `bg-surface`, `text-fg-2`, `text-accent`, `border-line`, ...). Light is the
default. Dark follows the system unless the visitor picks a theme with the toggle. Dark is
never black: a gradient of the logo's deep teals (`--page-grad`) under three slowly drifting
glows (`--blob-1` to `--blob-3`, teal, ocean blue and a little indigo), drawn by the fixed
`.page-bg` layer in `app.vue`. Each glow is a soft radial gradient, not a `filter: blur()`,
which the compositor would redo every frame. Cards and panels are translucent, so the gradient
shows through them. Only the header and panels over pictures (the hero's play
button, the recording mock's control bar) keep a backdrop blur: over the drifting glows a blur
changes nothing you can see and is redone every frame.
Looping animations move only `transform` and `opacity`. The choice is kept in `localStorage` (`es-theme`) and
applied by a small script in `<head>` before the first paint.

## Work on it

From the repository root, `just site-dev` runs the dev server (arguments go to `nuxt dev`), `just site-build` builds the static site, and `just site-deploy` builds and deploys it to Cloudflare (run `npx wrangler login` once first). Each installs the packages first if `node_modules` is missing. Or, inside `docs/site`:

```bash
cd docs/site
npm install
npm run dev
```

## Build and deploy

```bash
npm run build      # nuxt generate → .output/public
npm run preview    # serve the build with wrangler
npm run deploy     # build and deploy with wrangler
```

`wrangler.jsonc` deploys `.output/public` as static assets. Set the public URL used in
canonical links, Open Graph tags and the sitemap with `NUXT_PUBLIC_SITE_URL` at build time
(default `https://easyshot.site`):

```bash
NUXT_PUBLIC_SITE_URL=https://example.com npm run deploy
```

## Analytics

Page views and clicks on links to other sites go to the self-hosted Plausible at `https://plus.testtlc.com`, through the
`@plausible-analytics/tracker` package (`app/plugins/plausible.client.ts`). The site is
registered there under the hostname of `NUXT_PUBLIC_SITE_URL` (`easyshot.site`), and the
endpoint is `runtimeConfig.public.plausible` in `nuxt.config.ts`. Nothing is sent from
localhost. To leave your own visits out, run `localStorage.plausible_ignore = "true"` in the
browser console on the live site.

## Clips

`public/img/` has a folder for each clip (`hero`, `editor`, `redact`, `record`, `trim`,
`studio`, `share`): a silent loop as WebM (AV1) and MP4 (H.264), and its poster. `LoopClip.vue` plays a clip while it is on screen; with
`prefers-reduced-motion` the poster stays.

All show the real easyshot in a headless sway session, moved by a scripted pointer and
keyboard and filmed from that session's screen at 1.5× scale. The hero is an area capture of
`demo/hero.html`, a page that draws the desktop with the shop's order page and a terminal on
it, with a slight zoom on the card. The editor clip opens a picture of
`demo/index.html?width=1200&email#order`, and the Smart Redaction clip one of `demo/note.html`,
whose values are made up. The recording clip records `demo/index.html#checkout` as a window
over `demo/hero.html#bare`; the trim and Easy Studio clips open a recording of the same page.
In the share clip the upload goes to a stand-in service on the same computer.

## Tour video

The home page's tour is the narrated film on YouTube, id `E9iNJuJ-Q7g`. It plays inside the
hero picture (`app/components/HeroShot.vue`, `#tour`): hovering the picture shows a play
button over it (on touch screens the button is always shown), and a click on it, or on the
"Watch the intro" button under the picture, puts a `youtube-nocookie.com` player in its place. Nothing is requested from YouTube until then. The embed sets
`cc_load_policy=0`, so captions start off. The video's ID, title and length live in
`app/utils/tour.ts`, which also feeds the page's `VideoObject` data; that data's thumbnail,
the film's end card at 1920 px (`public/img/tour/poster-1920.webp`), is the only use of the
poster. The first click sends a "Tour played" event to Plausible.

## Open Graph image

`public/og.png` (1200×630) is rendered from HTML by `scripts/og.mjs` with Playwright. Run
`npm run og` after changing the logo or the headline.

## Responsive

The layout is checked from 320 px to 1920 px wide: no horizontal scrolling, and no text
pushed off the screen. The navigation folds into a menu below 1024 px.

## Media to replace

These are still drawn, or could be real pictures of easyshot:

| Slot | Component | What to record | Format |
|---|---|---|---|
| Feature grid | `FeatureBento.vue` | One 3–5 s loop or still per tile: area, window highlight, OCR copying text, colour picker, scrolling capture growing, a pin over windows, the countdown, recording, the deck. | 16:9 or 2:1, 1200 px wide, under 400 KB each |
| Keyboard | `BindSnippet.vue` | Settings › Shortcuts: Copy Snippet for Hyprland, then Check marking a key that is already bound. | still, 2× PNG or WebP |
| Open Graph | `scripts/og.mjs` | Replace the drawn window with a real editor screenshot once one exists. | 1200×630 PNG, under 300 KB |

Rules for the footage: a clean demo user and made-up data (no real e-mail addresses, tokens
or hostnames), a wallpaper from `assets/wallpapers/`, the default light and dark themes,
English locale, and the pointer visible.
