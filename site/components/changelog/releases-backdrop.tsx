"use client"

import dynamic from "next/dynamic"
import { useReducedMotion } from "motion/react"

import { useCanvasColor } from "@/components/not-found/use-canvas-color"

const FlickeringGrid = dynamic(
  () =>
    import("@/components/magicui/flickering-grid").then(
      (m) => m.FlickeringGrid
    ),
  { ssr: false }
)

/**
 * Behind the releases: a field of dots that flicker, in the muted text
 * colour of the theme, over the top of the list only (the canvas draws
 * every dot each frame). With reduced motion the dots hold still.
 */
export function ReleasesBackdrop() {
  const color = useCanvasColor("--muted-foreground", "#737373")
  const reduced = useReducedMotion()

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-x-0 top-0 -z-10 h-[32rem] overflow-hidden mask-[linear-gradient(to_bottom,white,transparent)]"
    >
      <FlickeringGrid
        squareSize={3}
        gridGap={8}
        color={color}
        maxOpacity={0.25}
        flickerChance={reduced ? 0 : 0.15}
        className="absolute inset-0"
      />
    </div>
  )
}
