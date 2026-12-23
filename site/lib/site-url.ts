/** The canonical origin, when nothing in the environment names another. */
export const CANONICAL_ORIGIN = "https://rustx.dev"

/**
 * The site's origin, with no trailing slash. In order:
 * `NEXT_PUBLIC_SITE_URL`, `NEXT_PUBLIC_APP_URL` (what `siteConfig.url` reads),
 * Vercel's `VERCEL_PROJECT_PRODUCTION_URL` (a bare host, so `https://` is
 * added), then rustx.dev. Read at build time: feeds and metadata are static.
 */
export function resolveSiteUrl(env: Record<string, string | undefined> = process.env): string {
  const vercel = env.VERCEL_PROJECT_PRODUCTION_URL
  const url =
    env.NEXT_PUBLIC_SITE_URL ||
    env.NEXT_PUBLIC_APP_URL ||
    (vercel ? (/^https?:\/\//.test(vercel) ? vercel : `https://${vercel}`) : "") ||
    CANONICAL_ORIGIN
  return url.replace(/\/+$/, "")
}

export const SITE_URL = resolveSiteUrl()

/** An absolute URL on the site: `siteUrl("/blog")`. */
export function siteUrl(path = "/"): string {
  return `${SITE_URL}${path.startsWith("/") ? path : `/${path}`}`
}
