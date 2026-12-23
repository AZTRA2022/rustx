"use client"

// The docs' heavy client components, each in its own chunk: a page loads
// the code of a diagram or a tweet only when it shows one. Imported from
// mdx-components (a server module), whose own imports are not split.
import dynamic from "next/dynamic"

export const Mermaid = dynamic(() => import("@/components/mermaid").then((m) => m.Mermaid))
export const BeamFlow = dynamic(() => import("@/components/beam-flow").then((m) => m.BeamFlow))
export const ClientTweetCard = dynamic(() =>
  import("@/components/magicui/client-tweet-card").then((m) => m.ClientTweetCard)
)
