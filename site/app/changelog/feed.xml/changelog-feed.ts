import { inlineMarkdown, type Feed } from "@/app/blog/feed"
import type { Release } from "@/lib/changelog"
import { SITE_URL } from "@/lib/site-url"

/**
 * One entry per release, linked to its anchor on /changelog. The
 * description is the release's summary and groups, as HTML.
 */
export function changelogFeed(releases: Release[], origin = SITE_URL): Feed {
  return {
    title: "rustx changelog",
    description: "What changed in each rustx release, newest first.",
    link: `${origin}/changelog`,
    self: `${origin}/changelog/feed.xml`,
    entries: releases.map((release) => ({
      title: `rustx ${release.version}`,
      link: `${origin}/changelog#${release.version}`,
      date: release.date,
      description: [
        release.summary ? `<p>${inlineMarkdown(release.summary, origin)}</p>` : "",
        ...release.groups.map(
          (group) =>
            `<h3>${inlineMarkdown(group.title, origin)}</h3><ul>${group.items
              .map((item) => `<li>${inlineMarkdown(item.text, origin)}</li>`)
              .join("")}</ul>`
        ),
      ].join(""),
    })),
  }
}
