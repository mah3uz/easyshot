<script setup lang="ts">
// A working model of the Easy Studio window: the picture, the words and the timeline follow one playhead.
const length = 20
const clips = [
  { shot: 'checkout', from: 0, to: 9.6 },
  { shot: 'order', from: 9.6, to: 16.6 },
  { shot: 'delivery', from: 16.6, to: 20 },
] as const
const captions = [
  { from: 0.5, to: 3.4, text: 'This is order 1042, at checkout.' },
  { from: 3.7, to: 6.6, text: 'With the discount, it is $58.' },
  { from: 6.8, to: 9.2, text: 'So that is what Jane pays.' },
  { from: 10, to: 12.8, text: 'But our order page says $64,' },
  { from: 13, to: 16.2, text: 'and I keep her email out of the video.' },
  { from: 17, to: 19.4, text: 'The coffee still arrives on Friday.' },
]
const arrow = { from: 5.2, to: 8.4, text: 'Arrow' }
const zoom = { from: 4.2, to: 9.2, text: '1.8×' }
const pixelate = { from: 12.8, to: 16.6, text: 'Pixelate' }

const items = [
  { icon: 'captions', label: 'Captions', items: captions },
  { icon: 'type', label: 'Text & Drawings', items: [arrow] },
  { icon: 'zoom-in', label: 'Zoom', items: [zoom], selected: true },
  { icon: 'droplet', label: 'Effects', items: [pixelate] },
]
const tabs = [
  ['palette', 'Background'],
  ['mouse-pointer-2', 'Cursor'],
  ['zoom-in', 'Zoom'],
  ['audio-lines', 'Audio'],
  ['captions', 'Captions'],
] as const

const words = captions.map((c) => {
  const parts = c.text.split(' ')
  const each = (c.to - c.from) / parts.length
  return parts.map((text, i) => ({ text, from: c.from + i * each, to: c.from + (i + 1) * each }))
})
const paragraphs = [
  { at: captions[0]!.from, words: words.slice(0, 3).flat() },
  { at: captions[3]!.from, words: words.slice(3, 5).flat() },
  { at: captions[5]!.from, words: words.slice(5).flat() },
]

const speaking = (s: number) => captions.some((c) => s >= c.from && s < c.to)
const bars = (height: (s: number, i: number) => number) =>
  Array.from({ length: 250 }, (_, i) => {
    const h = height((i / 250) * length, i)
    return `M${i + 0.5} ${(50 - h).toFixed(1)}v${(h * 2).toFixed(1)}`
  }).join('')
const sounds = [
  { icon: 'mic', label: 'Microphone', path: bars((s, i) => (speaking(s) ? 12 + 30 * Math.abs(Math.sin(i * 0.9) * Math.cos(i * 0.37)) : 3)) },
  { icon: 'audio-lines', label: 'Sound', path: bars((s, i) => (speaking(s) ? 0.4 : 1) * (22 + 16 * Math.abs(Math.sin(i * 0.5)))) },
]

const pct = (s: number) => `${(s / length) * 100}%`
const span = (i: { from: number; to: number }) => ({ left: pct(i.from), width: pct(i.to - i.from) })
const clock = (s: number) => `00:${s.toFixed(2).padStart(5, '0')}`

const time = ref(6)
const playing = ref(false)
const within = (i: { from: number; to: number }) => time.value >= i.from && time.value < i.to
const clip = computed(() => clips.find(within)?.shot)
const caption = computed(() => captions.find(within)?.text)
const zoomed = computed(() => within(zoom))

const thumb = useTemplateRef<HTMLElement>('thumb')
const playhead = useTemplateRef<HTMLElement>('playhead')
const fill = useTemplateRef<HTMLElement>('fill')
let runs: Animation[] = []
let timer: ReturnType<typeof setInterval> | undefined

function seek(s: number) {
  time.value = Math.min(Math.max(s, 0), length - 0.05)
  for (const r of runs) r.currentTime = time.value * 1000
}
function toggle(on = !playing.value) {
  playing.value = on
  for (const r of runs) on ? r.play() : r.pause()
}
function step(s: number) {
  toggle(false)
  seek(s)
}
const steps = [
  { icon: 'skip-back', label: 'Go to start', go: () => step(0) },
  { icon: 'chevron-left', label: 'Previous frame', go: () => step(time.value - 1 / 30) },
  { icon: 'chevron-right', label: 'Next frame', go: () => step(time.value + 1 / 30) },
  { icon: 'skip-forward', label: 'Go to end', go: () => step(length) },
]

const area = useTemplateRef<HTMLElement>('area')
function drag(e: PointerEvent) {
  if (!area.value || !(e.buttons & 1)) return
  const box = area.value.getBoundingClientRect()
  seek(((e.clientX - box.left) / box.width) * length)
}

onMounted(() => {
  // Web Animations, so the reduced-motion rule for CSS animations does not stop a visitor who presses Play.
  const timing = { duration: length * 1000, iterations: Infinity }
  runs = [thumb, playhead].map((el) => el.value!.animate({ transform: ['translateX(0)', 'translateX(100%)'] }, timing))
  runs.push(fill.value!.animate({ transform: ['scaleX(0)', 'scaleX(1)'] }, timing))
  toggle(!matchMedia('(prefers-reduced-motion: reduce)').matches)
  seek(time.value)
  timer = setInterval(() => {
    if (playing.value) time.value = (Number(runs[0]?.currentTime ?? 0) / 1000) % length
  }, 100)
})
onBeforeUnmount(() => {
  clearInterval(timer)
  for (const r of runs) r.cancel()
})
</script>

<template>
  <div class="overflow-hidden rounded-card border border-line-strong bg-surface shadow-float" role="group" aria-label="A model of the Easy Studio window">
    <!-- Top bar -->
    <div class="flex h-11 items-center gap-1 border-b border-line px-2 text-fg-2 sm:px-3" aria-hidden="true">
      <span class="grid size-7 shrink-0 place-items-center rounded-[6px] max-md:hidden"><Icon name="panel-left" :size="16" /></span>
      <span class="grid size-7 shrink-0 place-items-center rounded-[6px]"><Icon name="undo-2" :size="16" /></span>
      <span class="grid size-7 shrink-0 place-items-center rounded-[6px] opacity-50"><Icon name="redo-2" :size="16" /></span>
      <span class="mx-1 flex rounded-card-sm bg-surface-2 p-0.5">
        <span class="grid size-7 shrink-0 place-items-center rounded-[6px] bg-accent-soft text-accent"><Icon name="mouse-pointer-2" :size="15" /></span>
        <span class="grid size-7 shrink-0 place-items-center rounded-[6px]"><Icon name="scissors" :size="15" /></span>
      </span>
      <span class="grid size-7 shrink-0 place-items-center rounded-[6px] max-sm:hidden"><Icon name="crop" :size="16" /></span>
      <span class="grid size-7 shrink-0 place-items-center rounded-[6px] max-sm:hidden"><Icon name="pencil-line" :size="16" /></span>
      <span class="flex min-w-0 flex-1 items-center justify-center gap-3 px-2 text-[13px]">
        <b class="truncate font-semibold text-fg">Wrong total on order #1042</b>
        <span class="flex items-center gap-1.5 text-fg-3 max-sm:hidden"><Icon name="check" :size="14" />Saved</span>
      </span>
      <span class="flex shrink-0 items-center gap-1.5 rounded-card-sm bg-accent px-3 py-1.5 text-xs font-semibold text-[#032830]"><Icon name="circle-arrow-down" :size="14" />Export</span>
    </div>

    <div class="grid md:grid-cols-[270px_minmax(0,1fr)]">
      <!-- Inspector: the Captions tab's Words. The position slider reaches the same places from the keyboard. -->
      <div class="grid content-start border-r border-line bg-surface-2/60 max-md:hidden" aria-hidden="true">
        <div class="flex justify-between border-b border-line px-3 py-2.5 text-[11px] text-fg-2">
          <span v-for="[icon, label] in tabs" :key="label" class="grid justify-items-center gap-1" :class="label === 'Captions' && 'font-medium text-accent'"><Icon :name="icon" :size="16" />{{ label }}</span>
        </div>
        <div class="grid gap-4 p-4">
          <div class="grid grid-cols-2 rounded-card-sm bg-surface-2 p-0.5 text-center text-xs font-medium text-fg-2 ring-1 ring-line">
            <span class="py-1.5">Look</span><span class="rounded-[6px] bg-accent-soft py-1.5 text-accent">Words</span>
          </div>
          <div v-for="p in paragraphs" :key="p.at" class="grid gap-1">
            <span class="font-mono text-[11px] text-fg-3">{{ clock(p.at) }}</span>
            <p class="text-[14px] leading-[1.75]">
              <template v-for="w in p.words" :key="w.from"><span class="-mx-0.5 cursor-pointer rounded-[4px] px-0.5 py-0.5" :class="within(w) ? 'bg-accent text-[#032830]' : 'hover:bg-accent-soft'" @click="seek(w.from)">{{ w.text }}</span>{{ ' ' }}</template>
            </p>
          </div>
        </div>
      </div>

      <!-- Picture -->
      <div class="studio-stage grid place-items-center p-3 sm:p-5" aria-hidden="true">
        <div class="@container relative w-full max-w-[600px] overflow-hidden bg-[url(/img/wall-5.webp)] bg-cover p-[6%]">
          <div class="relative overflow-hidden rounded-[6px] shadow-[0_30px_60px_-20px_rgba(3,30,40,.55),0_8px_20px_-8px_rgba(3,30,40,.35)]">
            <div class="relative origin-bottom-right transition-transform duration-700 ease-[cubic-bezier(0.65,0,0.35,1)]" :class="zoomed && 'scale-[1.8]'">
              <ShotWindow v-for="(c, i) in clips" :key="c.shot" :shot="c.shot" :redact="within(pixelate)" radius="0" :class="[i && 'absolute inset-0', clip !== c.shot && 'invisible']" />
              <svg v-show="within(arrow)" class="absolute inset-0 size-full" viewBox="0 0 1000 716" fill="none" stroke="#ff4f6d" stroke-width="7" stroke-linecap="round" stroke-linejoin="round">
                <path d="M720 600 872 498M872 498l-42 6M872 498l-20 38" />
              </svg>
              <span class="absolute transition-[left,top] duration-1000 ease-out-soft" :style="time < 3 || time > 9.6 ? { left: '46%', top: '58%' } : { left: '96%', top: '69%' }">
                <svg viewBox="0 0 24 24" class="w-[2.6cqw]" fill="#0a2631" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"><path d="M4 2v17l4.6-4.2 2.9 6.6 3-1.3-2.9-6.5H18z" /></svg>
              </span>
            </div>
          </div>
          <span v-if="caption" class="absolute bottom-[2.5%] left-1/2 w-max max-w-[88%] -translate-x-1/2 rounded-[1.2cqw] bg-black/75 px-[2.2cqw] py-[1cqw] text-center text-[clamp(12px,3.4cqw,20px)] leading-snug font-semibold text-white">{{ caption }}</span>
        </div>
      </div>
    </div>

    <!-- Controls -->
    <div class="grid gap-1 border-t border-line px-3 pt-2 pb-1.5 sm:px-4">
      <div class="grid grid-cols-[1fr_auto_1fr] items-center text-fg-2">
        <span class="font-mono text-[12px] whitespace-nowrap tabular-nums" aria-hidden="true"><b class="font-medium text-fg">{{ clock(time) }}</b><span class="max-sm:hidden"> / {{ clock(length) }}</span></span>
        <div class="flex items-center gap-0.5 sm:gap-1.5">
          <button v-for="s in steps.slice(0, 2)" :key="s.label" type="button" class="studio-button hover-motion size-9" :aria-label="s.label" @click="s.go"><Icon :name="s.icon" :size="18" /></button>
          <button type="button" class="studio-button hover-motion size-11 text-fg" :aria-label="playing ? 'Pause' : 'Play'" @click="toggle()"><Icon :name="playing ? 'circle-pause' : 'circle-play'" :size="28" /></button>
          <button v-for="s in steps.slice(2)" :key="s.label" type="button" class="studio-button hover-motion size-9" :aria-label="s.label" @click="s.go"><Icon :name="s.icon" :size="18" /></button>
        </div>
        <span class="flex justify-self-end rounded-card-sm bg-surface-2 p-0.5 text-xs font-medium ring-1 ring-line max-sm:hidden" aria-hidden="true">
          <span class="rounded-[6px] bg-accent-soft px-2.5 py-1 text-accent">1×</span><span class="px-2.5 py-1">2×</span><span class="px-2.5 py-1">4×</span>
        </span>
      </div>
      <div class="relative h-6">
        <input
          type="range"
          min="0"
          :max="length"
          step="0.1"
          :value="time"
          class="peer absolute inset-0 z-10 size-full cursor-pointer opacity-0"
          aria-label="Position"
          :aria-valuetext="`${Math.floor(time)} of ${length} seconds`"
          @input="seek(Number(($event.target as HTMLInputElement).value))"
        />
        <span class="absolute inset-x-0 top-1/2 h-1 -translate-y-1/2 overflow-hidden rounded-full bg-line-strong"><span ref="fill" class="block h-full origin-left bg-accent" :style="{ transform: `scaleX(${6 / length})` }" /></span>
        <span class="pointer-events-none absolute inset-0 peer-focus-visible:[&_i]:outline-2 peer-focus-visible:[&_i]:outline-offset-3">
          <span ref="thumb" class="absolute inset-0 block" :style="{ transform: `translateX(${pct(6)})` }"><i class="absolute top-1/2 left-0 size-3.5 -translate-1/2 rounded-full bg-accent outline-accent" /></span>
        </span>
      </div>
    </div>

    <!-- Timeline -->
    <div class="grid grid-cols-[38px_minmax(0,1fr)] border-t border-line text-[12px] text-fg-2 select-none md:grid-cols-[150px_minmax(0,1fr)]" aria-hidden="true">
      <div class="grid content-start gap-1.5 border-r border-line pb-3">
        <span class="flex h-9 items-center gap-2 border-b border-line font-medium text-fg max-md:justify-center md:px-3.5"><Icon name="plus" :size="16" /><span class="max-md:hidden">Add</span></span>
        <span v-for="t in items" :key="t.label" class="studio-label h-[26px]"><Icon :name="t.icon" :size="15" /><span class="truncate max-md:hidden">{{ t.label }}</span></span>
        <span class="studio-label h-14"><Icon name="film" :size="15" /><span class="max-md:hidden">Video</span></span>
        <span v-for="s in sounds" :key="s.label" class="studio-label h-9"><Icon :name="s.icon" :size="15" /><span class="max-md:hidden">{{ s.label }}</span></span>
      </div>
      <div class="cursor-pointer touch-pan-y overflow-hidden px-3" @pointerdown="drag" @pointermove="drag">
        <div ref="area" class="relative grid content-start gap-1.5 pb-3">
          <div class="studio-ruler relative -mx-3 h-9 border-b border-line">
            <div class="absolute inset-x-3 inset-y-0 font-mono text-[10.5px] text-fg-3">
              <span v-for="n in 10" :key="n" class="absolute top-1.5 pl-1.5" :class="n % 2 === 0 && 'max-md:hidden'" :style="{ left: pct((n - 1) * 2) }">{{ clock((n - 1) * 2).slice(0, 5) }}</span>
            </div>
          </div>
          <div v-for="t in items" :key="t.label" class="relative h-[26px]">
            <span v-for="i in t.items" :key="i.from" class="absolute inset-y-0 flex items-center overflow-hidden rounded-[6px]" :class="t.selected ? 'studio-selected text-fg' : 'bg-line-strong text-fg'" :style="span(i)"><span class="truncate px-2">{{ i.text }}</span></span>
          </div>
          <div class="relative h-14">
            <span v-for="c in clips" :key="c.shot" class="absolute inset-y-0 rounded-[6px] border-r-2 border-transparent bg-[length:auto_100%] bg-clip-padding" :style="{ ...span(c), backgroundImage: `url(${shotUrl(c.shot, 400)}), url(/img/landscape.svg)` }" />
          </div>
          <div v-for="s in sounds" :key="s.label" class="h-9 rounded-[6px] bg-surface-2 text-fg-3 ring-1 ring-line ring-inset">
            <svg viewBox="0 0 250 100" preserveAspectRatio="none" class="size-full"><path :d="s.path" stroke="currentColor" stroke-width="0.55" /></svg>
          </div>
          <span ref="playhead" class="pointer-events-none absolute inset-0 block" :style="{ transform: `translateX(${pct(6)})` }"><i class="studio-playhead" /></span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.studio-button {
  display: grid;
  cursor: pointer;
  place-items: center;
  border-radius: 999px;
}
.studio-button:hover {
  background: var(--accent-soft);
  color: var(--accent);
}
.studio-label {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
}
@media (min-width: 768px) {
  .studio-ruler {
    --major: 10%;
  }
  .studio-label {
    justify-content: flex-start;
    padding-inline: 14px;
  }
}
.studio-stage {
  background: radial-gradient(var(--line-strong) 1px, transparent 1.2px) center / 16px 16px;
}
.studio-ruler::before {
  content: '';
  position: absolute;
  inset: 0 12px;
  background:
    repeating-linear-gradient(90deg, var(--line-strong) 0 1px, transparent 1px var(--major, 20%)) bottom / 100% 100% no-repeat,
    repeating-linear-gradient(90deg, var(--line-strong) 0 1px, transparent 1px 2%) bottom / 100% 22% no-repeat;
}
.studio-selected {
  border: solid var(--accent);
  border-width: 2px 7px;
  background: var(--accent-soft);
}
.studio-playhead {
  position: absolute;
  inset-block: 14px 0;
  left: -1px;
  width: 2px;
  background: var(--accent);
}
.studio-playhead::before {
  content: '';
  position: absolute;
  top: 0;
  left: 50%;
  width: 12px;
  height: 14px;
  background: inherit;
  clip-path: polygon(0 0, 100% 0, 100% 60%, 50% 100%, 0 60%);
  transform: translateX(-50%);
}
</style>
