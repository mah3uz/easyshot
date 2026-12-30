<script setup lang="ts">
const slug = useRoute().params.slug as string
const { sections, index, blocks } = await useManual(slug)
const section = sections[index]!

usePageSeo({ title: `easyshot manual: ${section.title}`, description: section.summary, path: `/manual/${slug}` })
</script>

<template>
  <ManualLayout :sections="sections" :index="index">
    <ManualText :blocks="blocks" />
  </ManualLayout>
</template>
