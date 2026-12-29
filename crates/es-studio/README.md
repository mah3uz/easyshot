# es-studio

Video editing without IO: which source moment each output frame shows, the changes an edit document accepts, the zooms, camera, cursor and key chips of each frame, the whole frame plan (masks, annotations, images, captions, title cards, watermark), captions from a transcript, also as SRT and VTT text, and the timeline's sound, cut and sped up with its pitch kept.

May depend on: es-geom, es-model, es-render (the frame shadow and blur size).

Must not depend on: gpui*, es-ui, tokio, zbus, wayland-client, ashpd, any layer 2-3 crate.
