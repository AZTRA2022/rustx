import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

import { createMDX } from "fumadocs-mdx/next"

/** @type {import('next').NextConfig} */
const nextConfig = {
  devIndicators: false,
  // The repository, not site/: every docs page depends on the root
  // Cargo.toml (its version, see source.config.ts), and Turbopack refuses a
  // dependency outside its root.
  turbopack: { root: join(dirname(fileURLToPath(import.meta.url)), "..") },
  redirects() {
    return [{ source: "/documentation", destination: "/docs", permanent: true }]
  },
  // /docs/<slug>.md is the Markdown of a docs page, served by app/llms.mdx.
  rewrites() {
    return {
      beforeFiles: [
        { source: "/docs.md", destination: "/llms.mdx" },
        { source: "/docs/:path*.md", destination: "/llms.mdx/:path*" },
      ],
    }
  },
}

const withMDX = createMDX({})

export default withMDX(nextConfig)
