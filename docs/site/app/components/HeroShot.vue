<script setup lang="ts">
// The hero picture: a real recording of an area capture, made with easyshot, on a silent loop.
// It is also the tour's poster: nothing is requested from YouTube until it is clicked.
const { playing, play } = useTour()
const frame = ref<HTMLIFrameElement | null>(null)
const clip = ref<HTMLVideoElement | null>(null)

onMounted(() => {
  const el = clip.value
  if (!el || matchMedia('(prefers-reduced-motion: reduce)').matches) return
  // The server leaves out the muted attribute, and an unmuted video may not start by itself.
  el.muted = true
  el.play().catch(() => {})
})

watch(playing, async () => {
  await nextTick()
  frame.value?.focus({ preventScroll: true })
})
</script>

<template>
  <div id="tour" class="relative mx-auto w-full max-w-[1080px] [perspective:2000px]">
    <div class="pointer-events-none absolute -inset-x-10 -top-10 bottom-0 -z-10 rounded-[60px] bg-[radial-gradient(ellipse_at_center,var(--glow),transparent_65%)] blur-2xl" />
    <div class="hero-tilt relative aspect-video overflow-hidden rounded-card border border-line-strong bg-teal-ink shadow-float has-focus-visible:outline-2 has-focus-visible:outline-offset-3 has-focus-visible:outline-accent">
      <iframe
        v-if="playing"
        ref="frame"
        :src="`${tourEmbed}?autoplay=1&rel=0&cc_load_policy=0`"
        :title="tour.title"
        allow="autoplay; encrypted-media; picture-in-picture; fullscreen"
        allowfullscreen
        class="absolute inset-0 size-full border-0"
      />
      <template v-else>
        <video
          ref="clip"
          class="absolute inset-0 size-full object-cover"
          width="1600"
          height="900"
          poster="/img/hero/poster.webp"
          preload="none"
          muted
          loop
          playsinline
          disablepictureinpicture
          aria-label="Capturing an area with easyshot: the screen freezes, a selection is drawn over an order page and adjusted, and the capture lands as a card with Copy"
        >
          <source src="/img/hero/hero.webm" type="video/webm" />
          <source src="/img/hero/hero.mp4" type="video/mp4" />
        </video>

        <button type="button" class="group absolute inset-0 grid cursor-pointer place-items-center hover-motion hover:bg-black/10 focus-visible:bg-black/10 focus-visible:outline-none" aria-label="Play the easyshot tour" @click="play">
          <span class="grid size-14 scale-90 place-items-center rounded-full border border-line-strong bg-surface/70 text-fg opacity-0 shadow-card backdrop-blur-xl hover-motion group-hover:scale-100 group-hover:opacity-100 group-focus-visible:scale-100 group-focus-visible:opacity-100 sm:size-20 [@media(hover:none)]:scale-100 [@media(hover:none)]:opacity-100">
            <svg viewBox="0 0 24 24" class="size-[44%]" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M7.3 6v12l11-6Z" /></svg>
          </span>
        </button>
      </template>
    </div>
  </div>
</template>

<style scoped>
.hero-tilt {
  transform: rotateX(10deg) scale(0.97);
  transform-origin: center top;
  animation: untilt 1.6s cubic-bezier(0.22, 1, 0.36, 1) 0.35s forwards;
}
@keyframes untilt {
  to {
    transform: none;
  }
}
@media (prefers-reduced-motion: reduce) {
  .hero-tilt {
    transform: none;
  }
}
</style>
