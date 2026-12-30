export interface ManualSection {
  slug: string
  title: string
  summary: string
  parts: { id: string; title: string }[]
}

export type ManualBlock = { html: string; code?: undefined } | { code: string; html?: undefined }

export interface ManualPage {
  sections: ManualSection[]
  /** The place of this page's section in `sections`; -1 for the contents page. */
  index: number
  blocks: ManualBlock[]
}

/** The manual's first page. Its text is app/pages/manual/get-started.vue; the rest comes from docs/MANUAL.md. */
export const guide: ManualSection = {
  slug: 'get-started',
  title: 'Get started',
  summary: 'Install easyshot, bind your keys, and take, annotate, record, edit and share your first capture, step by step.',
  parts: [
    { id: 'requirements', title: 'Check what you need' },
    { id: 'install', title: 'Install easyshot' },
    { id: 'start', title: 'Start the service' },
    { id: 'shortcuts', title: 'Bind your keys' },
    { id: 'capture', title: 'Take a screenshot' },
    { id: 'annotate', title: 'Annotate and export' },
    { id: 'record', title: 'Record your screen' },
    { id: 'studio', title: 'Edit a video' },
    { id: 'share', title: 'Share a link' },
    { id: 'settings', title: 'Settings and files' },
    { id: 'agents', title: 'Use it from an AI agent' },
  ],
}
