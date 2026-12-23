"use client"

import { useRef } from "react"
import { useInView, useReducedMotion } from "motion/react"

import { cn } from "@/lib/utils"
import { AnimatedList } from "@/components/magicui/animated-list"

// The steps of one frame of the native engine, in order, and what keeps each
// on time. Source: content/docs/getting-started/performance.mdx (the frame
// drawn under "What was found on the way", and "Three more things keep a
// frame on time"); the idle line is its "Idle" note.
const STEPS = [
  {
    step: "events, timers, page scripts",
    note: "due timers stop after 8 ms in a frame",
  },
  {
    step: "style (Stylo)",
    note: "computed in parallel on more than two cores",
  },
  { step: "layout (Taffy)", note: "a colour-only restyle is not laid out again" },
  { step: "raster (Vello CPU)", note: "a scroll shifts the buffer, paints the strip" },
  { step: "present", note: "nothing changed? no frame, no timer" },
]

function Step({ step, note, index }: { step: string; note: string; index: number }) {
  return (
    <div className="flex w-full items-center gap-3 rounded-xl border border-border bg-background/80 px-3 py-2 shadow-sm backdrop-blur-sm">
      <span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-orange-500/15 font-mono text-[0.7rem] font-medium text-orange-700 dark:text-orange-300">
        {index + 1}
      </span>
      <div className="flex min-w-0 flex-col">
        <span className="truncate font-mono text-xs font-medium text-foreground">
          {step}
        </span>
        <span className="truncate text-xs text-muted-foreground">{note}</span>
      </div>
    </div>
  )
}

/**
 * One frame, step after step, as a feed: the newest step on top. Starts when
 * it is seen; under reduced motion the steps are simply listed in order.
 */
export function FrameList({ className }: { className?: string }) {
  const ref = useRef<HTMLDivElement>(null)
  const inView = useInView(ref, { once: true, amount: 0.4 })
  const reduceMotion = useReducedMotion()

  return (
    <div ref={ref} className={cn("w-full", className)}>
      <ol className="sr-only">
        {STEPS.map(({ step, note }) => (
          <li key={step}>
            {step}: {note}
          </li>
        ))}
      </ol>
      <div aria-hidden="true">
        {reduceMotion ? (
          <div className="flex flex-col gap-2">
            {STEPS.map((s, i) => (
              <Step key={s.step} {...s} index={i} />
            ))}
          </div>
        ) : inView ? (
          <AnimatedList delay={900} className="gap-2">
            {STEPS.map((s, i) => (
              <Step key={s.step} {...s} index={i} />
            ))}
          </AnimatedList>
        ) : null}
      </div>
    </div>
  )
}
