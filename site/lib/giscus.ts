/**
 * Where the site's comments and reactions live: GitHub Discussions on the
 * repository, through giscus. One place for the ids, read by
 * components/comments.tsx.
 *
 * The category is "Announcements": only maintainers and the giscus app can
 * open a discussion there, so every thread is one giscus made for a page.
 * NEXT_PUBLIC_GISCUS_CATEGORY_ID overrides the category id, if it is set.
 */
export const GISCUS = {
  repo: "AZTRA2022/rustx",
  repoId: "R_kgDOVaSx6w",
  category: "Announcements",
  categoryId:
    process.env.NEXT_PUBLIC_GISCUS_CATEGORY_ID || "DIC_kwDOVaSx684DOOFG",
} as const

export const GITHUB_REPO_URL = `https://github.com/${GISCUS.repo}`

/** The Discussions category a "No" on "Was this page helpful?" opens in. */
export const FEEDBACK_CATEGORY = "ideas"

/** The issue form a showcase submission starts from. */
export const SHOWCASE_SUBMIT_URL = `${GITHUB_REPO_URL}/issues/new?template=showcase.yml`

/** The GitHub editor for a docs page, from its path under content/docs. */
export function docsEditUrl(path: string): string {
  return `${GITHUB_REPO_URL}/edit/main/site/content/docs/${path}`
}

/** A new feedback discussion about a docs page, title and body filled in. */
export function docsFeedbackUrl(title: string, url: string): string {
  const params = new URLSearchParams({
    category: FEEDBACK_CATEGORY,
    title: `Docs feedback: ${title}`,
    body: `Page: ${url}\n\nWhat was missing or wrong?`,
  })
  return `${GITHUB_REPO_URL}/discussions/new?${params.toString()}`
}
