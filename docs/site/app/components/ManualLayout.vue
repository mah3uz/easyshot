<script setup lang="ts">
import type { ManualSection } from '#shared/manual'

// A page of the manual: the section menu, the title, the text and the way to the next page.
const props = defineProps<{ sections: ManualSection[]; index: number }>()
const { siteUrl, repo } = useRuntimeConfig().public
const section = props.sections[props.index]!
const previous = props.sections[props.index - 1]
const next = props.sections[props.index + 1]
const part = useScrollSpy(section.parts.map((p) => p.id))

useHead({
  script: [
    {
      type: 'application/ld+json',
      innerHTML: JSON.stringify({
        '@context': 'https://schema.org',
        '@type': 'BreadcrumbList',
        itemListElement: [
          { '@type': 'ListItem', position: 1, name: 'Home', item: siteUrl },
          { '@type': 'ListItem', position: 2, name: 'Manual', item: `${siteUrl}/manual` },
          { '@type': 'ListItem', position: 3, name: section.title, item: `${siteUrl}/manual/${section.slug}` },
        ],
      }),
    },
  ],
})

// The menu can be longer than the window, so it opens at this page's place in it.
const menu = ref<HTMLElement | null>(null)
onMounted(() => {
  const here = menu.value?.querySelector<HTMLElement>('[aria-current]')
  if (menu.value && here) menu.value.scrollTop = here.offsetTop - 80
})
</script>

<template>
  <div class="container-x grid grid-cols-[minmax(0,1fr)] gap-8 pt-[100px] pb-28 lg:grid-cols-[230px_minmax(0,1fr)] lg:gap-16 lg:pt-[120px]">
    <aside class="hidden lg:block">
      <nav ref="menu" class="sticky top-24 max-h-[calc(100dvh-7rem)] overflow-y-auto overscroll-contain pr-2 pb-4 [scrollbar-width:thin]" aria-label="Manual">
        <NuxtLink to="/manual" class="mb-2 block px-2 text-xs font-semibold tracking-wider text-fg-3 uppercase hover-motion hover:text-accent">Manual</NuxtLink>
        <ManualNav :sections="sections" :index="index" :part="part" />
      </nav>
    </aside>

    <details class="group rounded-card-sm border border-line bg-surface lg:hidden">
      <summary class="flex cursor-pointer list-none items-center justify-between px-4 py-3 text-[14.5px] font-medium [&::-webkit-details-marker]:hidden">
        Manual sections
        <Icon name="chevron-right" :size="16" class="text-fg-3 transition-transform duration-300 group-open:rotate-90" />
      </summary>
      <nav class="border-t border-line p-2" aria-label="Manual"><ManualNav :sections="sections" :index="index" :part="part" /></nav>
    </details>

    <article class="grid max-w-[780px] min-w-0 grid-cols-[minmax(0,1fr)] content-start gap-8">
      <header class="grid gap-3">
        <nav aria-label="Breadcrumb" class="flex flex-wrap gap-2 text-[13px] text-fg-3">
          <NuxtLink to="/" class="hover-motion hover:text-accent">Home</NuxtLink>
          <span>/</span>
          <NuxtLink to="/manual" class="hover-motion hover:text-accent">Manual</NuxtLink>
          <span>/</span>
          <span class="text-fg-2">{{ section.title }}</span>
        </nav>
        <h1 class="text-[clamp(32px,4.6vw,48px)] leading-[1.08]">{{ section.title }}</h1>
      </header>

      <slot />

      <nav class="mt-8 grid gap-4 border-t border-line pt-8 sm:grid-cols-2" aria-label="Previous and next">
        <NuxtLink v-if="previous" :to="`/manual/${previous.slug}`" class="card card-hover grid gap-1 p-5" rel="prev">
          <span class="text-[13px] text-fg-3">Previous</span>
          <span class="font-semibold">{{ previous.title }}</span>
        </NuxtLink>
        <NuxtLink v-if="next" :to="`/manual/${next.slug}`" class="card card-hover grid gap-1 p-5 sm:col-start-2 sm:text-right" rel="next">
          <span class="text-[13px] text-fg-3">Next</span>
          <span class="font-semibold">{{ next.title }}</span>
        </NuxtLink>
      </nav>
      <p class="text-[14.5px] text-fg-2">
        Still stuck? <a :href="`${repo}/issues`" rel="noopener" class="text-accent underline underline-offset-4">Open an issue</a>.
      </p>
    </article>
  </div>
</template>
