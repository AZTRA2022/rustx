import { readFileSync } from "node:fs"
import { join } from "node:path"

export type Item = { text: string; href?: string }
export type Group = { title: string; items: Item[] }
export type Release = {
  version: string
  date: string
  summary: string
  groups: Group[]
}

/**
 * The releases of the repository's CHANGELOG.md, newest first: one per
 * `## x.y.z` heading (an `## Unreleased` section is not a release), its
 * `### ` groups and their `- ` items. A parenthesis after the version is
 * the date (`## 0.5.2 (2026-11-22)`); a paragraph before the first group
 * is the summary. Read at build time, so the page cannot fall behind.
 */
export function parseChangelog(markdown: string): Release[] {
  const releases: Release[] = []
  let release: Release | undefined
  let group: Group | undefined
  let item: Item | undefined
  let summary: string[] = []

  const closeSummary = () => {
    if (release && summary.length) {
      release.summary = summary.join(" ")
    }
    summary = []
  }

  for (const line of markdown.split(/\r?\n/)) {
    const heading = line.match(/^## (\d+\.\d+\.\d+)\s*(?:\(([^)]*)\))?\s*$/)
    if (heading) {
      closeSummary()
      release = { version: heading[1], date: heading[2] ?? "", summary: "", groups: [] }
      releases.push(release)
      group = item = undefined
      continue
    }
    if (/^## /.test(line)) {
      closeSummary()
      release = group = item = undefined
      continue
    }
    if (!release) continue
    const title = line.match(/^### (.+)$/)
    if (title) {
      closeSummary()
      group = { title: title[1].trim(), items: [] }
      release.groups.push(group)
      item = undefined
      continue
    }
    const bullet = line.match(/^- (.*)$/)
    if (bullet && group) {
      item = { text: bullet[1].trim() }
      group.items.push(item)
      continue
    }
    if (!line.trim()) {
      if (!group) closeSummary()
      item = undefined
      continue
    }
    if (item) {
      item.text += " " + line.trim()
    } else if (!group) {
      summary.push(line.trim())
    }
  }
  closeSummary()
  return releases
}

/** CHANGELOG.md at the root of the repository, one directory above the site. */
export function readChangelog(root = join(process.cwd(), "..")): Release[] {
  return parseChangelog(readFileSync(join(root, "CHANGELOG.md"), "utf8"))
}
