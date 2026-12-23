import {
  defineCollections,
  defineConfig,
  defineDocs,
  frontmatterSchema,
} from "fumadocs-mdx/config"
import rehypePrettyCode from "rehype-pretty-code"
import { z } from "zod"

import { transformers } from "@/lib/highlight-code"
import { withVersion } from "@/lib/rustx-version"

type MdNode = { type: string; value?: unknown; children?: MdNode[] }

/**
 * `{{rustx_version}}` (and `{{rustx_minor}}`) in a docs page become the
 * version of the root Cargo.toml, so no page writes it out. Only in code,
 * fenced or inline: in MDX prose, braces open an expression.
 */
function remarkRustxVersion() {
  const walk = (node: MdNode) => {
    if (
      (node.type === "code" || node.type === "inlineCode" || node.type === "text") &&
      typeof node.value === "string"
    ) {
      node.value = withVersion(node.value)
    }
    node.children?.forEach(walk)
  }
  return (tree: MdNode) => walk(tree)
}

export default defineConfig({
  mdxOptions: {
    remarkPlugins: (plugins) => [...plugins, remarkRustxVersion],
    rehypePlugins: (plugins) => {
      plugins.shift()
      plugins.push([
        rehypePrettyCode,
        {
          theme: {
            dark: "vesper",
            light: "github-light-default",
          },
          transformers,
        },
      ])

      return plugins
    },
  },
})

export const docs = defineDocs({
  dir: "content/docs",
})

// One MDX file per post. The date is the frontmatter's `date`, as YYYY-MM-DD.
export const blog = defineCollections({
  type: "doc",
  dir: "content/blog",
  schema: frontmatterSchema.extend({
    date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/),
  }),
})
