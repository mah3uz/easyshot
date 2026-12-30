<script setup lang="ts">
const { siteUrl } = useRuntimeConfig().public
const { sections, blocks } = await useManual()

usePageSeo({
  title: 'easyshot manual',
  description: 'Everything easyshot does: capturing, the editor, recording, Easy Studio, sharing, settings, the command line, agent use and troubleshooting.',
  path: '/manual',
})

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
        ],
      }),
    },
  ],
})
</script>

<template>
  <div>
    <section class="relative overflow-hidden pt-[130px] pb-14 sm:pt-[150px]">
      <div class="container-x grid justify-items-center gap-6 text-center">
        <nav aria-label="Breadcrumb" class="rise text-[13px] text-fg-3">
          <NuxtLink to="/" class="hover-motion hover:text-accent">Home</NuxtLink> <span class="mx-1.5">/</span> <span class="text-fg-2">Manual</span>
        </nav>
        <h1 class="rise max-w-[820px] text-[clamp(38px,6.4vw,68px)] leading-[1.04]" style="--d: 0.08s">
          The easyshot <span class="grad-text">manual</span>
        </h1>
        <ManualText :blocks="blocks" class="rise max-w-[640px]" style="--d: 0.16s" />
      </div>
    </section>

    <nav class="container-x grid gap-4 pb-28 sm:grid-cols-2 lg:grid-cols-3" aria-label="Manual sections">
      <NuxtLink v-for="s in sections" :key="s.slug" :to="`/manual/${s.slug}`" class="card card-hover grid content-start gap-2 p-6 first:border-accent sm:first:col-span-2 lg:first:col-span-3">
        <h2 class="text-lg">{{ s.title }}</h2>
        <p class="line-clamp-3 text-[14.5px] leading-relaxed text-fg-2">{{ s.summary }}</p>
      </NuxtLink>
    </nav>
  </div>
</template>
