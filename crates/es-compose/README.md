# es-compose

Draws one output frame of an edited video on the GPU from a `FramePlan`.

`Compositor` owns its GPU device and works with no window. It uses Vulkan, or OpenGL only when a colour
self-test passes. `submit` takes a plan and the NV12 pictures its video layers show and returns at once;
`finish` gives the frames back in order, as BGRA or NV12 rows without padding. At most `RING` frames are in
flight. A frame that fails leaves the ring with an error. After `DeviceLost`, make a new `Compositor`.

NV12 is BT.709 with left-sited chroma: limited or full range in, limited range out.

`es-render` paints the background once per look and size, so it is the same as in a screenshot. Frames are
opaque: a transparent background shows black.

`es-render` also paints every annotation, title and caption, once per content and size, and the GPU places
and fades that sprite. A slow zoom paints an item again eight times on the way to twice the size and
resizes it in between. At most 256 MiB of sprites are kept; the one used longest ago goes first. An
annotation is cut at the edge of its video layer while that layer shows only part of its picture.

A plan that holds masks, a highlight, a cursor, a camera, shown keys or motion blur is refused with
`Unsupported`.

May depend on: es-geom, es-model, es-anno, es-text, es-render.

Must not depend on: gpui*, es-ui, any layer-3 crate.
