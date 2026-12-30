<script setup lang="ts">
// "Everything in one app" grid. Each tile carries a real picture of the feature, cropped from a capture of easyshot.
const tiles = [
  { icon: 'square-dashed', title: 'Capture an area', text: 'The screen freezes, you drag, you adjust. Your last area is already selected.', span: 'md:col-span-2', art: 'area' },
  { icon: 'app-window', title: 'Window capture', text: 'Hover to highlight a window, click to take it.', art: 'window' },
  { icon: 'scan-text', title: 'Text and QR (OCR)', text: 'Copy text off the screen, with or without line breaks. QR codes too.', art: 'ocr' },
  { icon: 'pipette', title: 'Colour picker', text: 'Copies the colour under the cursor as #RRGGBB.', art: 'color' },
  { icon: 'unfold-vertical', title: 'Scrolling capture', text: 'Draw a region and scroll, or let Auto Scroll do it. One tall image up to 30,000 pixels, scrollbar cut off.', art: 'scroll' },
  { icon: 'pin', title: 'Pin to screen', text: 'Keep a screenshot floating above every window while you work.', art: 'pin' },
  { icon: 'timer', title: 'Timed capture', text: 'Wait 3, 5 or 10 seconds to open that menu first.', art: 'timer' },
  { icon: 'video', title: 'Screen recording', text: 'Record an area, a display or a window, even one that is covered, with system sound and your microphone on two tracks.', span: 'md:col-span-2', art: 'rec' },
  { icon: 'images', title: 'Preview deck', text: 'Every capture lands as a card, stacked in the corner. Hover to copy, save, edit, pin or share it, or drag it into any app.', art: 'deck' },
  { icon: 'cloud-upload', title: 'Share a link', text: 'The link is copied while it uploads. Free for 1, 3 or 7 days, or kept in your own bucket.', art: 'share' },
]
</script>

<template>
  <div class="grid gap-4 sm:grid-cols-2 md:grid-cols-4">
    <article
      v-for="(t, i) in tiles"
      :key="t.title"
      v-reveal="(i % 4) * 0.07"
      class="card card-hover group relative flex min-h-[230px] flex-col justify-between overflow-hidden p-6"
      :class="t.span"
    >
      <div class="pointer-events-none relative mb-5 h-[92px]" aria-hidden="true">
        <div v-if="t.art === 'scroll'" class="absolute inset-0 overflow-hidden rounded-card-sm border border-line bg-surface-2">
          <img src="/img/tiles/scroll.webp" alt="" class="w-full transition-transform duration-[1.6s] ease-out-soft group-hover:-translate-y-[calc(100%-92px)]" loading="lazy" width="640" height="360" />
        </div>
        <img v-else :src="`/img/tiles/${t.art}.webp`" alt="" class="size-full rounded-card-sm border border-line object-cover transition-transform duration-700 ease-out-soft group-hover:scale-[1.04]" loading="lazy" />
      </div>
      <div class="grid gap-1.5">
        <h3 class="flex items-center gap-2 text-lg"><Icon :name="t.icon" :size="18" class="text-accent" />{{ t.title }}</h3>
        <p class="text-[14.5px] leading-relaxed text-fg-2">{{ t.text }}</p>
      </div>
    </article>
  </div>
</template>
