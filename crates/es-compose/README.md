# es-compose

Draws one output frame of an edited video on the GPU from a `FramePlan`.

`Compositor` owns its GPU device and works with no window. It uses Vulkan, or OpenGL only when a colour
self-test passes. `submit` takes a plan and the NV12 pictures its video layers show, and returns at once;
`finish` gives the frames back in order, as BGRA or NV12 rows without padding. At most `RING` frames are in
flight. A frame that fails leaves the ring with an error. After `DeviceLost`, make a new `Compositor`.

NV12 is BT.709 with left-sited chroma: limited or full range in, limited range out.

`es-render` paints the background once per look and size, so it is the same as in a screenshot. Frames are
opaque: a transparent background shows black.

`es-render` also paints every annotation, title and caption, once per content and size, and the GPU places
and fades that sprite. A slow zoom paints an item again eight times on the way to twice the size and
resizes it in between. At most 256 MiB of sprites are kept; the one used longest ago goes first. An
annotation is cut at the edge of its video layer while that layer shows only part of its picture.

Images lie over the camera and under the key chips. An image and the watermark are read by `es-render`'s
`picture` and painted once at the size they are shown at, an image only where it lies in the frame, on whole
pixels. The images of one frame take at most 192 MiB of graphics memory: past that, all of them are painted
smaller and enlarged. Up to four files, or 192 MiB of them, stay decoded in main memory. A file changed on
disk is seen once its image is painted again. One that cannot be used ends the frame with an error that names
it; a compositor made with `leaving_out_pictures` draws the frame without it and lists it in `left_out`.

A mask changes the picture drawn so far, so each one splits the drawing into another pass; a plan with no
masks is drawn in one. A blur mask's `radius` is the deviation of its Gaussian. Blur and blocks are never
finer than the image editor's redaction allows for a box of that height. A mask hides every pixel it
touches, grows by the motion blur under it, and stays on its video card, as does the highlight.

`submit` also takes the cursor pictures a plan may name by source and shape. A picture's whole height is
drawn as high as the plan says, so the pictures of one theme are given uncropped. A shape with no picture
gets a built-in arrow, or a hand for `pointer`; these are outlines, sharp at every size.

Key chips stand in one row. When it is wider than the frame, the keys pressed first leave it.

Motion blur averages 16 to 64 samples along the way, half of it ahead and half behind, inside the crop. With
none, the pixels are those of a plan that has no such field.

A mask or highlight given as an annotation, and more than 64 highlighted boxes, are refused with
`Unsupported`.

May depend on: es-geom, es-model, es-anno, es-text, es-render.

Must not depend on: gpui*, es-ui, any layer-3 crate.
