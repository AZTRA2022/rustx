"use client"

import dynamic from "next/dynamic"

import { GridPattern } from "@/components/magicui/grid-pattern"

const AnimatedGridPattern = dynamic(
  () =>
    import("@/components/magicui/animated-grid-pattern").then(
      (m) => m.AnimatedGridPattern
    ),
  { ssr: false }
)

/** Fades the grid out toward the edges, so the cards stay the subject. */
const MASK =
  "mask-[radial-gradient(ellipse_at_top,white,transparent_70%)] stroke-border fill-muted-foreground/15"

/**
 * Behind the questions: grid squares that light and fade. With reduced
 * motion, the same grid at rest.
 */
export function FaqBackdrop() {
  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-x-0 top-0 h-[40rem] overflow-hidden"
    >
      <AnimatedGridPattern
        numSquares={24}
        maxOpacity={0.35}
        duration={4}
        repeatDelay={1}
        className={`motion-reduce:hidden ${MASK} text-muted-foreground/30`}
      />
      <GridPattern className={`hidden motion-reduce:block ${MASK}`} />
    </div>
  )
}
