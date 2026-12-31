import type { MetadataRoute } from "next"

import { siteConfig } from "@/lib/config"
import { getPosts } from "@/lib/blog"
import { source } from "@/lib/source"

const staticRoutes = ["/", "/showcase", "/changelog", "/faq", "/blog"]

export default function sitemap(): MetadataRoute.Sitemap {
  // A post's date is when it was written. Pages carry no date: the build
  // checks out a shallow clone, so a date from git would be the build's, and
  // a lastmod that is always "today" teaches crawlers to ignore it.
  const posts = getPosts()
  const urls = [
    ...staticRoutes,
    ...posts.map((post) => `/blog/${post.slug}`),
    ...source.getPages().map((page) => page.url),
  ]
  const dated = new Map(posts.map((post) => [`/blog/${post.slug}`, post.date]))

  return [...new Set(urls)].map((path) => ({
    url: new URL(path, siteConfig.url).toString(),
    ...(dated.has(path) ? { lastModified: dated.get(path) } : {}),
  }))
}
