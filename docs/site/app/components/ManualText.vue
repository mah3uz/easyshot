<script setup lang="ts">
import type { ManualBlock } from '#shared/manual'

defineProps<{ blocks: ManualBlock[] }>()
</script>

<template>
  <div class="manual grid grid-cols-[minmax(0,1fr)] gap-5 text-[16px] leading-relaxed text-fg-2">
    <template v-for="(b, i) in blocks" :key="i">
      <CodeBlock v-if="b.code !== undefined" :code="b.code" />
      <div v-else class="grid grid-cols-[minmax(0,1fr)] gap-5" v-html="b.html" />
    </template>
  </div>
</template>

<style scoped>
.manual :deep(h2) {
  margin-top: 28px;
  font-size: clamp(22px, 2.6vw, 28px);
  color: var(--fg);
}
.manual :deep(h2 a:hover) {
  color: var(--accent);
}
.manual :deep(ul),
.manual :deep(ol) {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
  padding-left: 20px;
  list-style: disc;
}
.manual :deep(ol) {
  list-style: decimal;
}
.manual :deep(li::marker) {
  color: var(--accent);
}
.manual :deep(li > :is(ul, ol, p + p, pre)) {
  margin-top: 10px;
}
.manual :deep(strong) {
  color: var(--fg);
  font-weight: 600;
}
.manual :deep(:is(p, li, td) a) {
  color: var(--accent);
  text-decoration: underline;
  text-underline-offset: 4px;
}
.manual :deep(:not(pre) > code) {
  border-radius: 6px;
  background: var(--surface-2);
  border: 1px solid var(--line);
  padding: 1px 6px;
  font-size: 0.88em;
  color: var(--fg);
  overflow-wrap: anywhere;
}
.manual :deep(.table) {
  overflow-x: auto;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: var(--surface);
}
.manual :deep(table) {
  width: 100%;
  text-align: left;
  font-size: 14.5px;
}
.manual :deep(th) {
  padding: 12px 16px;
  background: var(--surface-2);
  font-size: 12px;
  font-weight: 600;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--fg-3);
}
.manual :deep(td) {
  padding: 11px 16px;
  border-top: 1px solid var(--line);
  vertical-align: top;
}
.manual :deep(.keys td:first-child) {
  font-family: var(--font-mono);
  font-size: 13px;
  color: var(--fg);
}
</style>
