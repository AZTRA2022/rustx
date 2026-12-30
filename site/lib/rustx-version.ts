import { readFileSync } from "node:fs"
import { join } from "node:path"

/** The root Cargo.toml. The site runs from `site/`, one directory down. */
export const RUSTX_MANIFEST = join(process.cwd(), "..", "Cargo.toml")

/**
 * rustx's version, read at build time from `[workspace.package]` in the
 * repository's root Cargo.toml: the one place it is written.
 */
export function readRustxVersion(manifestPath = RUSTX_MANIFEST): string {
  const manifest = readFileSync(manifestPath, "utf8")
  const section = manifest.split(/^\[workspace\.package\]\s*$/m)[1]
  const version = section
    ?.split(/^\[/m)[0]
    .match(/^version\s*=\s*"([^"]+)"/m)?.[1]
  if (!version) {
    throw new Error("no version in [workspace.package] of the root Cargo.toml")
  }
  return version
}

/** The whole version, e.g. `0.6.1`. */
export const RUSTX_VERSION = readRustxVersion()

/** Major and minor, e.g. `0.6`. */
export const RUSTX_MINOR = RUSTX_VERSION.split(".").slice(0, 2).join(".")

/**
 * The tokens docs pages write where the version goes. A backslash before
 * one (`\{{rustx_version}}`) keeps it as written, for a page that names it.
 */
const TOKEN = /(\\)?\{\{rustx_(version|minor)\}\}/g

/** Every token in `text` replaced by the version. */
export function withVersion(text: string): string {
  return text.replace(TOKEN, (whole, escaped, which) =>
    escaped
      ? whole.slice(1)
      : which === "version"
        ? RUSTX_VERSION
        : RUSTX_MINOR,
  )
}
