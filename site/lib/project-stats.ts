/**
 * Live numbers about the project, from GitHub and crates.io.
 *
 * Server only: import it from Server Components, never from a
 * "use client" file (it reads `GITHUB_TOKEN` when there is one).
 *
 * Every request goes through Next's Data Cache with `revalidate: 3600`:
 * the pages that use it stay prerendered (ISR) and are regenerated in
 * the background at most once an hour on Vercel, without a rebuild.
 * Only 200 responses are cached, and identical requests are shared
 * between pages, so one revalidation costs at most five requests
 * (see `getJson` for how a build shares them).
 *
 * Every function fails soft: any error, timeout, rate limit or
 * unexpected payload gives `null`, and the caller renders nothing.
 * The build never fails because GitHub or crates.io is down.
 */
import { cache } from "react"

export const GITHUB_REPO = "AZTRA2022/rustx"
export const CRATES = ["rustx-app", "rustx-cli"] as const

const REVALIDATE = 60 * 60
const TIMEOUT = 8_000
const USER_AGENT = "rustx-site (https://github.com/AZTRA2022/rustx)"

// Pages are prerendered many at a time, and each one asks for the same
// few URLs. Until the first answer is in the Data Cache, every page would
// send its own request, and a burst of identical anonymous requests is
// what GitHub rate-limits. So the first page to ask for a URL goes alone;
// the others in the same process wait for it, then make their own call,
// which the Data Cache now answers without the network. Each page still
// calls fetch itself, so each one records the one-hour revalidation.
const GATE_FOR = 60_000
const firstCall = new Map<string, { at: number; done: Promise<unknown> }>()

async function getJson<T>(
  url: string,
  headers: Record<string, string>
): Promise<T | null> {
  const gate = firstCall.get(url)
  if (gate && Date.now() - gate.at < GATE_FOR) {
    await gate.done
    return fetchJson<T>(url, headers)
  }
  const result = fetchJson<T>(url, headers)
  firstCall.set(url, { at: Date.now(), done: result })
  return result
}

async function fetchJson<T>(
  url: string,
  headers: Record<string, string>
): Promise<T | null> {
  try {
    const res = await fetch(url, {
      headers: { "User-Agent": USER_AGENT, ...headers },
      next: { revalidate: REVALIDATE, tags: ["project-stats"] },
      signal: AbortSignal.timeout(TIMEOUT),
    })
    if (!res.ok) return null
    return (await res.json()) as T
  } catch {
    return null
  }
}

function github<T>(path: string) {
  const token = process.env.GITHUB_TOKEN
  return getJson<T>(`https://api.github.com/repos/${GITHUB_REPO}${path}`, {
    Accept: "application/vnd.github+json",
    "X-GitHub-Api-Version": "2022-11-28",
    ...(token ? { Authorization: `Bearer ${token}` } : {}),
  })
}

const num = (v: unknown) =>
  typeof v === "number" && Number.isFinite(v) ? v : null
const str = (v: unknown) => (typeof v === "string" && v ? v : null)

export type RepoStats = {
  url: string
  stars: number
  forks: number
  openIssues: number
  pushedAt: string
}

export const getRepoStats = cache(async (): Promise<RepoStats | null> => {
  const data = await github<Record<string, unknown>>("")
  if (!data) return null
  const url = str(data.html_url)
  const stars = num(data.stargazers_count)
  const forks = num(data.forks_count)
  const openIssues = num(data.open_issues_count)
  const pushedAt = str(data.pushed_at)
  if (!url || stars === null || forks === null || openIssues === null || !pushedAt)
    return null
  return { url, stars, forks, openIssues, pushedAt }
})

export type LatestRelease = {
  tag: string
  name: string | null
  date: string
  url: string
}

/** `null` too while the repository has no GitHub release. */
export const getLatestRelease = cache(
  async (): Promise<LatestRelease | null> => {
    const data = await github<Record<string, unknown>>("/releases/latest")
    if (!data) return null
    const tag = str(data.tag_name)
    const date = str(data.published_at) ?? str(data.created_at)
    const url = str(data.html_url)
    if (!tag || !date || !url) return null
    return { tag, name: str(data.name), date, url }
  }
)

export type Contributor = {
  login: string
  avatarUrl: string
  url: string
  contributions: number
}

/** The top ten human contributors, by commits. */
export const getContributors = cache(
  async (): Promise<Contributor[] | null> => {
    const data = await github<unknown>("/contributors?per_page=30")
    if (!Array.isArray(data)) return null
    const people = data
      .filter(
        (c): c is Record<string, unknown> =>
          !!c &&
          typeof c === "object" &&
          (c as Record<string, unknown>).type !== "Bot" &&
          !String((c as Record<string, unknown>).login ?? "").endsWith("[bot]")
      )
      .map((c) => ({
        login: str(c.login),
        avatarUrl: str(c.avatar_url),
        url: str(c.html_url),
        contributions: num(c.contributions) ?? 0,
      }))
      .filter((c): c is Contributor => !!(c.login && c.avatarUrl && c.url))
      .sort((a, b) => b.contributions - a.contributions)
      .slice(0, 10)
    return people.length ? people : null
  }
)

export type CrateStats = {
  name: string
  url: string
  downloads: number
  recentDownloads: number | null
  maxVersion: string
  /** When `maxVersion` was published. */
  maxVersionDate: string | null
}

export const getCrateStats = cache(
  async (name: string): Promise<CrateStats | null> => {
    const data = await getJson<{
      crate?: Record<string, unknown>
      versions?: Record<string, unknown>[]
    }>(`https://crates.io/api/v1/crates/${encodeURIComponent(name)}`, {
      Accept: "application/json",
    })
    const crate = data?.crate
    if (!crate) return null
    const downloads = num(crate.downloads)
    const maxVersion = str(crate.max_version)
    if (downloads === null || !maxVersion) return null
    const version = Array.isArray(data.versions)
      ? data.versions.find((v) => v?.num === maxVersion)
      : undefined
    return {
      name,
      url: `https://crates.io/crates/${name}`,
      downloads,
      recentDownloads: num(crate.recent_downloads),
      maxVersion,
      maxVersionDate: str(version?.created_at),
    }
  }
)

/** Every crate that answered; `null` when none did. */
export async function getAllCrateStats(): Promise<CrateStats[] | null> {
  const all = await Promise.all(CRATES.map((name) => getCrateStats(name)))
  const ok = all.filter((c): c is CrateStats => c !== null)
  return ok.length ? ok : null
}

export function formatCompact(n: number) {
  return new Intl.NumberFormat("en-US", {
    notation: "compact",
    maximumFractionDigits: 1,
  }).format(n)
}

export function formatDate(iso: string) {
  return new Intl.DateTimeFormat("en-US", {
    dateStyle: "medium",
    timeZone: "UTC",
  }).format(new Date(iso))
}
