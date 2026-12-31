/**
 * The canonical origin, when nothing in the environment names another: the
 * host Vercel serves. rustx.dev answers with a 308 to www, so a canonical URL
 * on rustx.dev pointed search engines at a redirect.
 */
export const CANONICAL_ORIGIN = "https://www.rustx.dev"

/**
 * The site's origin, with no trailing slash. In order:
 * `NEXT_PUBLIC_SITE_URL`, `NEXT_PUBLIC_APP_URL` (what `siteConfig.url` reads),
 * then www.rustx.dev. Read at build time: feeds and metadata are static.
 * Vercel's `VERCEL_PROJECT_PRODUCTION_URL` is not read: it names the shortest
 * production domain, rustx.dev, which is the one that redirects.
 */
export function resolveSiteUrl(env: Record<string, string | undefined> = process.env): string {
  const url = env.NEXT_PUBLIC_SITE_URL || env.NEXT_PUBLIC_APP_URL || CANONICAL_ORIGIN
  return url.replace(/\/+$/, "")
}

export const SITE_URL = resolveSiteUrl()

/** An absolute URL on the site: `siteUrl("/blog")`. */
export function siteUrl(path = "/"): string {
  return `${SITE_URL}${path.startsWith("/") ? path : `/${path}`}`
}
