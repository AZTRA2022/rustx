/**
 * RSS 2.0 and Atom documents from plain entries. No Next or fumadocs import,
 * so the blog feeds and the changelog feed share it and it runs under plain
 * node for a check.
 */

export type FeedEntry = {
  title: string
  /** Absolute URL of the entry. */
  link: string
  /** Stable id; the link when omitted. */
  guid?: string
  /** YYYY-MM-DD; entries without one have no date. */
  date?: string
  /** Plain text or HTML (escaped on output). */
  description?: string
}

export type Feed = {
  title: string
  description: string
  /** Absolute URL of the HTML page the feed follows. */
  link: string
  /** Absolute URL of the feed itself. */
  self: string
  entries: FeedEntry[]
}

export function escapeXml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;")
}

function toDate(date?: string): Date | undefined {
  if (!date || !/^\d{4}-\d{2}-\d{2}$/.test(date)) return undefined
  const value = new Date(`${date}T00:00:00Z`)
  return Number.isNaN(value.getTime()) ? undefined : value
}

/** The newest dated entry, or the epoch, so the output is the same each build. */
function lastUpdated(entries: FeedEntry[]): Date {
  const times = entries.map((e) => toDate(e.date)?.getTime() ?? 0)
  return new Date(Math.max(0, ...times))
}

export function renderRss(feed: Feed): string {
  const items = feed.entries.map((entry) => {
    const date = toDate(entry.date)
    return [
      "    <item>",
      `      <title>${escapeXml(entry.title)}</title>`,
      `      <link>${escapeXml(entry.link)}</link>`,
      `      <guid isPermaLink="${entry.guid ? "false" : "true"}">${escapeXml(entry.guid ?? entry.link)}</guid>`,
      date ? `      <pubDate>${date.toUTCString()}</pubDate>` : "",
      entry.description ? `      <description>${escapeXml(entry.description)}</description>` : "",
      "    </item>",
    ]
      .filter(Boolean)
      .join("\n")
  })
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">',
    "  <channel>",
    `    <title>${escapeXml(feed.title)}</title>`,
    `    <link>${escapeXml(feed.link)}</link>`,
    `    <description>${escapeXml(feed.description)}</description>`,
    "    <language>en</language>",
    `    <lastBuildDate>${lastUpdated(feed.entries).toUTCString()}</lastBuildDate>`,
    `    <atom:link href="${escapeXml(feed.self)}" rel="self" type="application/rss+xml"/>`,
    ...items,
    "  </channel>",
    "</rss>",
    "",
  ].join("\n")
}

export function renderAtom(feed: Feed): string {
  const updated = lastUpdated(feed.entries).toISOString()
  const entries = feed.entries.map((entry) => {
    const date = toDate(entry.date)?.toISOString() ?? updated
    return [
      "  <entry>",
      `    <title>${escapeXml(entry.title)}</title>`,
      `    <link href="${escapeXml(entry.link)}"/>`,
      `    <id>${escapeXml(entry.guid ?? entry.link)}</id>`,
      `    <updated>${date}</updated>`,
      entry.description ? `    <summary type="html">${escapeXml(entry.description)}</summary>` : "",
      "  </entry>",
    ]
      .filter(Boolean)
      .join("\n")
  })
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<feed xmlns="http://www.w3.org/2005/Atom">',
    `  <title>${escapeXml(feed.title)}</title>`,
    `  <subtitle>${escapeXml(feed.description)}</subtitle>`,
    `  <link href="${escapeXml(feed.link)}"/>`,
    `  <link href="${escapeXml(feed.self)}" rel="self" type="application/atom+xml"/>`,
    `  <id>${escapeXml(feed.link)}</id>`,
    `  <updated>${updated}</updated>`,
    ...entries,
    "</feed>",
    "",
  ].join("\n")
}

/**
 * Inline Markdown of a changelog line to HTML: code, bold, emphasis, links.
 * A link that starts with `/` gets `origin` in front, so a reader resolves it.
 */
export function inlineMarkdown(text: string, origin = ""): string {
  return escapeXml(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/\*([^*]+)\*/g, "<em>$1</em>")
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label: string, href: string) =>
      `<a href="${href.startsWith("/") ? origin + href : href}">${label}</a>`
    )
}

export function xmlResponse(body: string, type: "rss" | "atom"): Response {
  return new Response(body, {
    headers: {
      "Content-Type": `application/${type}+xml; charset=utf-8`,
    },
  })
}
