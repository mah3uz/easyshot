// Pages of the made-up shop in demo/index.html, captured with easyshot and served from
// public/img/shots as WebP at 400, 640, 1080, 1600 and 2200 px wide.
// Each sits on /img/landscape.svg, so a file that fails to load leaves a drawn landscape.
export const shots = {
  orders: { url: 'kettleandfern.example/admin/orders', alt: 'A coffee shop’s list of orders, with order #1042 at $64.00', action: 'Send email' },
  order: { url: 'kettleandfern.example/admin/orders/1042', alt: 'Order #1042: a $6.00 discount is listed, but the total is still $64.00', action: 'Send email' },
  checkout: { url: 'kettleandfern.example/checkout', alt: 'The shop’s checkout, where the same order costs $58.00', action: 'Sign out' },
  delivery: { url: 'kettleandfern.example/track/1042', alt: 'The delivery page of order #1042, arriving Friday, with a map', action: 'Sign out' },
} as const

export type ShotKey = keyof typeof shots

const widths = [400, 640, 1080, 1600, 2200] as const

export function shotUrl(key: ShotKey, width = 1600) {
  const w = widths.find((x) => x >= width) ?? 2200
  return `/img/shots/${key}-${w}.webp`
}

export function shotSrcset(key: ShotKey) {
  return widths.map((w) => `${shotUrl(key, w)} ${w}w`).join(', ')
}
