import type { ManualPage } from '#shared/manual'

// One page of docs/MANUAL.md, rendered while the site is built.
export async function useManual(slug?: string) {
  const { data, error } = await useAsyncData(`manual-${slug ?? 'contents'}`, () => $fetch<ManualPage>('/api/manual', { query: { slug } }))
  if (error.value || !data.value) throw createError({ statusCode: error.value?.statusCode ?? 404, statusMessage: 'Page not found', fatal: true })
  return data.value
}
