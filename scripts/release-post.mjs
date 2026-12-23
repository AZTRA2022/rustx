#!/usr/bin/env node
// Writes the blog post of a release from its section of CHANGELOG.md, and
// optionally the release notes for `gh release`. No dependencies.
//
//   node scripts/release-post.mjs 0.7.1
//   node scripts/release-post.mjs v0.7.1 --changelog CHANGELOG.md \
//     --notes /tmp/notes.md --date 2026-12-23
//   node scripts/release-post.mjs --self-test
//
// The post is site/content/blog/rustx-X-Y-Z.mdx (the slug the first post
// uses). Run twice, it writes nothing the second time: an existing post keeps
// its date, so the file only changes when the changelog section does.
// Prints `written <path>` or `unchanged <path>`.

import assert from "node:assert/strict"
import { existsSync, readFileSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..")
const BLOG = join(ROOT, "site", "content", "blog")

/** `v0.7.1` or `0.7.1` to `0.7.1`; anything else throws. */
export function parseVersion(input) {
  const match = /^v?(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)$/.exec(String(input ?? "").trim())
  if (!match) throw new Error(`not a version: ${input}`)
  return match[1]
}

/**
 * The section of `## <version>` (an optional `(date)` after it), up to the
 * next `## ` heading. Returns the date in the parenthesis, when it is one,
 * and the body, trimmed.
 */
export function extractSection(changelog, version) {
  const lines = changelog.split(/\r?\n/)
  const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
  const heading = new RegExp(`^## \\[?v?${escaped}\\]?\\s*(?:\\(([^)]*)\\))?\\s*$`)
  const start = lines.findIndex((line) => heading.test(line))
  if (start < 0) throw new Error(`no "## ${version}" section in the changelog`)
  const paren = heading.exec(lines[start])[1]?.trim()
  let end = lines.findIndex((line, i) => i > start && /^## /.test(line))
  if (end < 0) end = lines.length
  const body = lines.slice(start + 1, end).join("\n").trim()
  if (!body) throw new Error(`the "## ${version}" section is empty`)
  return { date: /^\d{4}-\d{2}-\d{2}$/.test(paren ?? "") ? paren : undefined, body }
}

/** Inline Markdown marks removed: for the description, which is plain text. */
export function plainText(markdown) {
  return markdown
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/`([^`]*)`/g, "$1")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/\*([^*]+)\*/g, "$1")
    .replace(/\s+/g, " ")
    .trim()
}

/** The first bullet's bold text, else the first line of text. */
export function describe(body) {
  const lines = body.split("\n").map((line) => line.trim())
  const bullet = lines.find((line) => /^[-*] /.test(line))
  const bold = bullet && /\*\*(.+?)\*\*/.exec(bullet)
  if (bold) return plainText(bold[1]).replace(/[:.,;]+$/, "")
  const first = lines.find((line) => line && !line.startsWith("#"))
  return plainText((first ?? "").replace(/^[-*] /, "")).replace(/[:,;]+$/, "")
}

/**
 * Markdown to MDX-safe text: outside code spans and fences, `{` and `<` would
 * open an expression or a tag, so they are escaped. Groups (`###`) become
 * `##`, the post's own section level.
 */
export function toMdx(body) {
  let fenced = false
  return body
    .split("\n")
    .map((line) => {
      if (/^\s*(```|~~~)/.test(line)) {
        fenced = !fenced
        return line
      }
      if (fenced) return line
      const heading = line.replace(/^### /, "## ")
      return heading
        .split(/(`[^`]*`)/)
        .map((part, i) => (i % 2 ? part : part.replace(/[{}]/g, "\\$&").replace(/</g, "&lt;")))
        .join("")
    })
    .join("\n")
}

/** A YAML double-quoted string. */
function yamlString(text) {
  return `"${text.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`
}

export function renderPost({ version, date, body }) {
  return [
    "---",
    `title: ${yamlString(`rustx ${version}`)}`,
    `description: ${yamlString(describe(body))}`,
    `date: ${yamlString(date)}`,
    "---",
    "",
    `What changed in rustx ${version}. The [changelog](/changelog#${version}) lists every release.`,
    "",
    toMdx(body),
    "",
  ].join("\n")
}

export function postPath(version, dir = BLOG) {
  return join(dir, `rustx-${version.replace(/\./g, "-")}.mdx`)
}

/** The `date:` of an existing post, so a rerun keeps it. */
function existingDate(path) {
  if (!existsSync(path)) return undefined
  return /^date:\s*"?(\d{4}-\d{2}-\d{2})"?\s*$/m.exec(readFileSync(path, "utf8"))?.[1]
}

export function writePost({ version, changelog, date, dir = BLOG, notes }) {
  const section = extractSection(changelog, version)
  const path = postPath(version, dir)
  const postDate = existingDate(path) ?? section.date ?? date ?? new Date().toISOString().slice(0, 10)
  const content = renderPost({ version, date: postDate, body: section.body })
  if (notes) writeFileSync(notes, `${section.body}\n`)
  if (existsSync(path) && readFileSync(path, "utf8") === content) {
    return { path, changed: false }
  }
  writeFileSync(path, content)
  return { path, changed: true }
}

function selfTest() {
  const sample = [
    "# Changelog",
    "",
    "## 1.2.3",
    "",
    "### Changed",
    "",
    "- **The `x` thing is faster:** by a lot, <b> {not} `{code}`.",
    "- Second.",
    "",
    "## 1.2.2 (2026-01-02)",
    "",
    "Intro line, with [a link](/docs).",
    "",
    "### Added",
    "",
    "- plain item",
    "",
  ].join("\n")

  assert.equal(parseVersion("v1.2.3"), "1.2.3")
  assert.equal(parseVersion("1.2.3"), "1.2.3")
  assert.throws(() => parseVersion("main"))

  const a = extractSection(sample, "1.2.3")
  assert.equal(a.date, undefined)
  assert.ok(a.body.startsWith("### Changed"))
  assert.ok(!a.body.includes("1.2.2"))
  assert.equal(describe(a.body), "The x thing is faster")

  const b = extractSection(sample, "1.2.2")
  assert.equal(b.date, "2026-01-02")
  assert.equal(describe(b.body), "Intro line, with a link.")
  assert.throws(() => extractSection(sample, "9.9.9"))

  const mdx = toMdx(a.body)
  assert.ok(mdx.startsWith("## Changed"))
  assert.ok(mdx.includes("&lt;b> \\{not\\} `{code}`"), mdx)

  const post = renderPost({ version: "1.2.3", date: "2026-12-23", body: a.body })
  assert.ok(post.startsWith('---\ntitle: "rustx 1.2.3"\ndescription: "The x thing is faster"\ndate: "2026-12-23"\n---\n'))
  assert.equal(postPath("1.2.3", "/b"), join("/b", "rustx-1-2-3.mdx"))

  // The real changelog: the newest release must parse and describe itself.
  const changelog = readFileSync(join(ROOT, "CHANGELOG.md"), "utf8")
  const newest = /^## (\d+\.\d+\.\d+)/m.exec(changelog)[1]
  const real = extractSection(changelog, newest)
  const description = describe(real.body)
  assert.ok(description.length > 0)
  if (newest === "0.7.1") {
    assert.equal(description, "The first build runs npm install")
  }
  console.log(`self-test ok (newest ${newest}: "${description}")`)
}

function main(argv) {
  if (argv.includes("--self-test")) return selfTest()
  const option = (name) => {
    const i = argv.indexOf(name)
    return i >= 0 ? argv[i + 1] : undefined
  }
  const positional = argv.filter((arg, i) => !arg.startsWith("--") && !argv[i - 1]?.startsWith("--"))
  const version = parseVersion(positional[0])
  const changelogPath = option("--changelog") ?? join(ROOT, "CHANGELOG.md")
  const date = option("--date")
  if (date && !/^\d{4}-\d{2}-\d{2}$/.test(date)) throw new Error(`--date is YYYY-MM-DD: ${date}`)
  const { path, changed } = writePost({
    version,
    changelog: readFileSync(changelogPath, "utf8"),
    date,
    dir: option("--dir") ?? BLOG,
    notes: option("--notes"),
  })
  console.log(`${changed ? "written" : "unchanged"} ${path}`)
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  try {
    main(process.argv.slice(2))
  } catch (error) {
    console.error(`release-post: ${error.message}`)
    process.exit(1)
  }
}
