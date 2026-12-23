import Link from "next/link"

import { siteConfig } from "@/lib/config"
import { formatCompact, getRepoStats } from "@/lib/project-stats"
import { Icons } from "@/components/icons"
import { RainbowButton } from "@/components/magicui/rainbow-button"

function GitHubMark(props: React.ComponentProps<"svg">) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
      <path d="M12 .3a12 12 0 0 0-3.8 23.38c.6.12.83-.26.83-.57L9 21.07c-3.34.72-4.04-1.61-4.04-1.61-.55-1.39-1.34-1.76-1.34-1.76-1.08-.74.09-.73.09-.73 1.2.09 1.83 1.24 1.83 1.24 1.07 1.83 2.81 1.3 3.5 1 .1-.78.42-1.31.76-1.61-2.67-.3-5.47-1.33-5.47-5.93 0-1.31.47-2.38 1.24-3.22-.14-.3-.54-1.52.1-3.18 0 0 1-.32 3.3 1.23a11.5 11.5 0 0 1 6 0c2.28-1.55 3.29-1.23 3.29-1.23.64 1.66.24 2.88.12 3.18a4.65 4.65 0 0 1 1.23 3.22c0 4.61-2.8 5.63-5.48 5.92.42.36.81 1.1.81 2.22l-.01 3.29c0 .31.2.69.82.57A12 12 0 0 0 12 .3" />
    </svg>
  )
}

/**
 * The link to the code, with the GitHub star count beside it.
 *
 * The numbers come from `getRepoStats` (cached an hour, see
 * lib/project-stats.ts) and are part of the prerendered HTML, so the
 * button never changes width after load. If GitHub does not answer, the
 * link falls back to `siteConfig.links.repository` (the packages) and
 * shows no count.
 */
export async function GitHubLink() {
  const repo = await getRepoStats()

  if (!repo) {
    return (
      <RainbowButton
        asChild
        size="sm"
        variant="outline"
        className="h-8 shadow-none"
      >
        <Link href={siteConfig.links.repository} target="_blank" rel="noreferrer">
          <Icons.repository className="size-4" />
          <span className="text-xs text-muted-foreground">the packages</span>
        </Link>
      </RainbowButton>
    )
  }

  const stars = formatCompact(repo.stars)
  return (
    <RainbowButton
      asChild
      size="sm"
      variant="outline"
      className="h-8 shadow-none"
    >
      <Link
        href={repo.url}
        target="_blank"
        rel="noreferrer"
        aria-label={`rustx on GitHub, ${repo.stars} ${repo.stars === 1 ? "star" : "stars"}`}
      >
        <GitHubMark className="size-4" />
        <span className="min-w-[3ch] text-left text-xs text-muted-foreground tabular-nums">
          {stars}
        </span>
      </Link>
    </RainbowButton>
  )
}
