export default defineEventHandler(async (event) => {
  const page = await manualPage(getQuery(event).slug?.toString())
  if (!page) throw createError({ statusCode: 404, statusMessage: 'Page not found' })
  return page
})
