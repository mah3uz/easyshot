# es-render

tiny-skia DrawList painter, effects, beautify composer, pixel image ops, encode/decode, export cache. `picture` reads a PNG, JPEG, WebP or SVG file, told by its content, turned as its Exif data says and at most 8192 pixels on a side; it refuses what would need over 1 GiB, before decoding it.

May depend on: es-geom, es-model, es-anno, es-text.

Must not depend on: gpui*, es-ui, tokio, zbus, wayland-client, ashpd, any layer 2-3 crate.
