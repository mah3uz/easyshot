<script setup lang="ts">
import type { ManualSection } from '#shared/manual'

defineProps<{ sections: ManualSection[]; index: number; part?: string }>()
</script>

<template>
  <ul class="grid gap-0.5 text-[14px]">
    <li v-for="(s, i) in sections" :key="s.slug">
      <NuxtLink
        :to="`/manual/${s.slug}`"
        class="block rounded-lg px-2 py-1.5 hover-motion"
        :class="i === index ? 'bg-accent-soft font-medium text-accent' : 'text-fg-2 hover:text-fg'"
        :aria-current="i === index ? 'page' : undefined"
      >
        {{ s.title }}
      </NuxtLink>
      <ul v-if="i === index && s.parts.length" class="my-1 ml-2 grid gap-0.5 border-l border-line pl-2">
        <li v-for="p in s.parts" :key="p.id">
          <a :href="`#${p.id}`" class="block rounded-lg px-2 py-1 text-[13px] hover-motion" :class="p.id === part ? 'text-accent' : 'text-fg-3 hover:text-fg'">{{ p.title }}</a>
        </li>
      </ul>
    </li>
  </ul>
</template>
