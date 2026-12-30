// The id of the part being read, for a menu: the last one that starts in the top third of the window.
export function useScrollSpy(ids: string[]) {
  const current = ref<string>()
  const read = () => {
    current.value = ids.findLast((id) => (document.getElementById(id)?.getBoundingClientRect().top ?? Infinity) < innerHeight / 3)
  }
  onMounted(() => {
    read()
    addEventListener('scroll', read, { passive: true })
  })
  onBeforeUnmount(() => removeEventListener('scroll', read))
  return current
}
