import { Marked, Renderer, type Token, type Tokens } from 'marked'
import { guide, type ManualBlock, type ManualPage, type ManualSection } from '#shared/manual'

interface Section extends ManualSection {
  tokens: Token[]
}

// GitHub's rule for heading anchors, so a link in the file works there and here.
const anchor = (title: string) => title.toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, '').replace(/\s/g, '-')

const plain = (tokens: Token[] = []): string => tokens.map((t) => ('tokens' in t && t.tokens ? plain(t.tokens) : 'text' in t ? t.text : ' ')).join('')

function summary(tokens: Token[]) {
  const first = tokens.find((t) => t.type === 'paragraph' || t.type === 'list')
  const text = (first?.type === 'list' ? plain(first.items[0].tokens) : plain(first?.tokens)).replace(/\s+/g, ' ').trim()
  if (text.length <= 155) return text
  const sentences = text.slice(0, 155).match(/^.{60,}[.!?](?=\s)/)
  return sentences ? sentences[0] : `${text.slice(0, 150).replace(/[\s,;:(]*\S*$/, '')}…`
}

function split(markdown: string) {
  const intro: Token[] = []
  const sections: Section[] = [{ ...guide, tokens: [] }]
  for (const token of new Marked().lexer(markdown)) {
    if (token.type === 'heading' && token.depth === 1) continue
    if (token.type === 'heading' && token.depth === 2) {
      const title = plain(token.tokens)
      sections.push({ slug: anchor(title), title, summary: '', parts: [], tokens: [] })
      continue
    }
    const section = sections.length > 1 ? sections.at(-1) : undefined
    if (token.type === 'heading') section?.parts.push({ id: anchor(plain(token.tokens)), title: plain(token.tokens) })
    ;(section?.tokens ?? intro).push(token)
  }
  for (const s of sections.slice(1)) s.summary = summary(s.tokens)
  return { intro, sections }
}

function pathOf(id: string, sections: Section[]) {
  if (sections.some((s) => s.slug === id)) return `/manual/${id}`
  const home = sections.find((s) => s.parts.some((p) => p.id === id))
  if (!home) throw new Error(`docs/MANUAL.md links to #${id}, which is not a heading in it`)
  return `/manual/${home.slug}#${id}`
}

function render(tokens: Token[], sections: Section[]): ManualBlock[] {
  class ManualRenderer extends Renderer {
    override heading({ tokens, depth }: Tokens.Heading) {
      const id = anchor(plain(tokens))
      return `<h${depth - 1} id="${id}"><a href="#${id}">${this.parser.parseInline(tokens)}</a></h${depth - 1}>`
    }
    override codespan(code: Tokens.Codespan) {
      const html = super.codespan(code)
      return code.text.length > 28 ? html : html.replace('<code>', '<code class="whitespace-nowrap">')
    }
    override link(link: Tokens.Link) {
      return super.link(link.href.startsWith('#') ? { ...link, href: pathOf(link.href.slice(1), sections) } : link)
    }
    override table(table: Tokens.Table) {
      const kind = table.header[0]?.text === 'Key' ? ' keys' : ''
      return `<div class="table${kind}" tabindex="0" role="region" aria-label="Table">${super.table(table)}</div>`
    }
    override code({ text }: Tokens.Code) {
      return `<pre class="code-block">${super.code({ type: 'code', raw: text, text }).replace(/^<pre>|<\/pre>\n?$/g, '')}</pre>`
    }
  }
  const marked = new Marked()
  const renderer = new ManualRenderer()
  const blocks: ManualBlock[] = []
  let run: Token[] = []
  const flush = () => {
    if (run.length) blocks.push({ html: marked.parser(run, { renderer }) })
    run = []
  }
  for (const token of tokens) {
    if (token.type === 'code') {
      flush()
      blocks.push({ code: token.text })
    } else run.push(token)
  }
  flush()
  return blocks
}

export async function readManual() {
  const markdown = await useStorage('assets:docs').getItem<string>('MANUAL.md')
  if (!markdown) throw new Error('docs/MANUAL.md was not found')
  return split(String(markdown))
}

export async function manualPage(slug?: string): Promise<ManualPage | undefined> {
  const { intro, sections } = await readManual()
  const i = sections.findIndex((s) => s.slug === slug)
  if (slug && i < 0) return undefined
  return {
    sections: sections.map(({ tokens, ...s }) => s),
    index: i,
    blocks: render(slug ? sections[i]!.tokens : intro, sections),
  }
}
