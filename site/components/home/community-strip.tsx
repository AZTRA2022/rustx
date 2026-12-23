import { DownloadIcon, StarIcon, TagIcon, UsersIcon } from "lucide-react"

import {
  formatDate,
  getAllCrateStats,
  getContributors,
  getLatestRelease,
  getRepoStats,
} from "@/lib/project-stats"
import { AvatarCircles } from "@/components/magicui/avatar-circles"
import { FadeIn } from "@/components/home/fade-in"
import { StatTicker } from "@/components/home/stat-ticker"

function Stat({
  icon: Icon,
  label,
  children,
}: {
  icon: React.ComponentType<{ className?: string }>
  label: string
  children: React.ReactNode
}) {
  return (
    <div className="flex min-w-0 flex-col gap-2 rounded-xl border border-border bg-background/60 p-4">
      <dt className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
        <Icon className="size-3.5" aria-hidden="true" />
        {label}
      </dt>
      <dd className="flex min-w-0 flex-col gap-1">{children}</dd>
    </div>
  )
}

/**
 * Live numbers from GitHub and crates.io, cached an hour (see
 * lib/project-stats.ts). Each piece is shown only when it was fetched;
 * when nothing was, the whole section is left out.
 */
export async function CommunityStrip() {
  const [repo, release, contributors, crates] = await Promise.all([
    getRepoStats(),
    getLatestRelease(),
    getContributors(),
    getAllCrateStats(),
  ])

  const downloads = crates?.reduce((sum, c) => sum + c.downloads, 0) ?? null
  const recent = crates?.every((c) => c.recentDownloads !== null)
    ? crates.reduce((sum, c) => sum + (c.recentDownloads ?? 0), 0)
    : null
  // No GitHub release yet: the newest version on crates.io stands in.
  const app = crates?.find((c) => c.name === "rustx-app") ?? crates?.[0]
  const latest = release
    ? { label: release.name || release.tag, date: release.date, url: release.url }
    : app && app.maxVersionDate
      ? {
          label: `${app.name} ${app.maxVersion}`,
          date: app.maxVersionDate,
          url: `${app.url}/${app.maxVersion}`,
        }
      : null

  if (!repo && downloads === null && !contributors && !latest) return null

  return (
    <section
      aria-labelledby="community-heading"
      className="border-t border-grid px-6 py-12 lg:py-16"
    >
      <FadeIn className="mx-auto flex max-w-5xl flex-col gap-6">
        <div className="flex flex-col gap-1">
          <h2
            id="community-heading"
            className="text-xl font-semibold tracking-tight"
          >
            Built in the open
          </h2>
          <p className="text-sm text-muted-foreground">
            Live from GitHub and crates.io, refreshed every hour.
          </p>
        </div>
        <dl className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
          {repo && (
            <Stat icon={StarIcon} label="GitHub stars">
              <a
                href={repo.url}
                target="_blank"
                rel="noreferrer"
                className="w-fit text-3xl font-semibold underline-offset-4 hover:underline"
              >
                <StatTicker value={repo.stars} />
              </a>
              <span className="text-xs text-muted-foreground">
                {repo.forks} {repo.forks === 1 ? "fork" : "forks"} ·{" "}
                {repo.openIssues} open{" "}
                {repo.openIssues === 1 ? "issue" : "issues"}
              </span>
            </Stat>
          )}
          {crates && downloads !== null && (
            <Stat icon={DownloadIcon} label="crates.io downloads">
              <span className="text-3xl font-semibold">
                <StatTicker value={downloads} />
              </span>
              <span className="text-xs text-muted-foreground">
                {crates.map((c, i) => (
                  <span key={c.name}>
                    {i > 0 && " · "}
                    <a
                      href={c.url}
                      target="_blank"
                      rel="noreferrer"
                      className="font-mono underline-offset-4 hover:text-foreground hover:underline"
                    >
                      {c.name}
                    </a>{" "}
                    {new Intl.NumberFormat("en-US").format(c.downloads)}
                  </span>
                ))}
                {recent !== null && recent !== downloads && (
                  <> · {new Intl.NumberFormat("en-US").format(recent)} in 90 days</>
                )}
              </span>
            </Stat>
          )}
          {contributors && (
            <Stat icon={UsersIcon} label="Contributors">
              <AvatarCircles
                className="z-0 py-1"
                avatarUrls={contributors.map((c) => ({
                  imageUrl: `${c.avatarUrl}${c.avatarUrl.includes("?") ? "&" : "?"}s=80`,
                  profileUrl: c.url,
                  alt: `${c.login} on GitHub`,
                }))}
              />
              <span className="text-xs text-muted-foreground">
                {contributors.length === 1
                  ? `${contributors[0].login}, ${contributors[0].contributions} commits`
                  : `the ${contributors.length} most active, by commits`}
              </span>
            </Stat>
          )}
          {latest && (
            <Stat icon={TagIcon} label="Latest release">
              <a
                href={latest.url}
                target="_blank"
                rel="noreferrer"
                className="w-fit truncate font-mono text-lg font-semibold underline-offset-4 hover:underline"
              >
                {latest.label}
              </a>
              <time
                dateTime={latest.date}
                className="text-xs text-muted-foreground"
              >
                {formatDate(latest.date)}
              </time>
            </Stat>
          )}
        </dl>
      </FadeIn>
    </section>
  )
}
