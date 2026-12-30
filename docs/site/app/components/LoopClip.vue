<script setup lang="ts">
// A silent looping clip from public/img/<name>/. It plays while it is on screen; with reduced motion the poster stays.
defineProps<{ name: string; label: string; width: number; height: number }>()
const clip = ref<HTMLVideoElement | null>(null)
let seen: IntersectionObserver | undefined

onMounted(() => {
  const el = clip.value
  if (!el || matchMedia('(prefers-reduced-motion: reduce)').matches) return
  // The server leaves out the muted attribute, and an unmuted video may not start by itself.
  el.muted = true
  seen = new IntersectionObserver(([entry]) => {
    if (entry?.isIntersecting) el.play().catch(() => {})
    else el.pause()
  })
  seen.observe(el)
})
onBeforeUnmount(() => seen?.disconnect())
</script>

<template>
  <video ref="clip" :width="width" :height="height" :poster="`/img/${name}/poster.webp`" preload="none" muted loop playsinline disablepictureinpicture :aria-label="label">
    <source :src="`/img/${name}/${name}.webm`" type="video/webm" />
    <source :src="`/img/${name}/${name}.mp4`" type="video/mp4" />
  </video>
</template>
