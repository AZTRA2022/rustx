"use client"

import { useRef } from "react"
import { useInView, useReducedMotion } from "motion/react"

import { cn } from "@/lib/utils"
import { AnimatedCircularProgressBar } from "@/components/magicui/animated-circular-progress-bar"
import { NumberTicker } from "@/components/magicui/number-ticker"

/**
 * A measured number that counts up when seen. The ticker is decoration:
 * the value itself is in the text for screen readers, and reduced motion
 * shows it at once.
 */
export function Measure({
  value,
  decimalPlaces = 0,
  prefix,
  unit,
  className,
}: {
  value: number
  decimalPlaces?: number
  prefix?: string
  unit: string
  className?: string
}) {
  const reduceMotion = useReducedMotion()
  const text = value.toFixed(decimalPlaces)

  return (
    <span className={cn("inline-flex items-baseline gap-1", className)}>
      <span className="sr-only">
        {prefix}
        {text} {unit}
      </span>
      <span aria-hidden="true" className="tabular-nums">
        {prefix}
        {reduceMotion ? (
          text
        ) : (
          <NumberTicker
            value={value}
            decimalPlaces={decimalPlaces}
            className="tracking-tight text-inherit dark:text-inherit"
          />
        )}
      </span>
      <span aria-hidden="true" className="text-[0.45em] font-medium text-muted-foreground">
        {unit}
      </span>
    </span>
  )
}

// The frame budget at 60 Hz, as the documentation counts it:
// content/docs/getting-started/performance.mdx ("Against a 16.6 ms frame
// budget at 60 Hz").
const FRAME_MS = 16.6

/**
 * How much of one 60 Hz frame a measured step takes. The ring fills when it
 * is seen (at once under reduced motion); the gauge shows the share in
 * percent, and the sentence for screen readers says it in milliseconds.
 */
export function FrameShare({
  ms,
  label,
  className,
}: {
  ms: number
  label: string
  className?: string
}) {
  const ref = useRef<HTMLDivElement>(null)
  const inView = useInView(ref, { once: true, amount: 0.5 })
  const reduceMotion = useReducedMotion()
  const shown = inView || reduceMotion ? ms : 0

  return (
    <figure
      ref={ref}
      className={cn("flex flex-col items-center gap-3 text-center", className)}
    >
      <div
        aria-hidden="true"
        className="relative motion-reduce:[&_circle]:transition-none"
      >
        <AnimatedCircularProgressBar
          max={FRAME_MS}
          min={0}
          value={shown}
          gaugePrimaryColor="#f97316"
          gaugeSecondaryColor="color-mix(in oklch, var(--foreground) 10%, transparent)"
          className="size-28 text-xl text-foreground"
        />
      </div>
      <figcaption className="flex flex-col gap-0.5">
        <span className="font-mono text-sm font-medium">
          {ms} ms{" "}
          <span className="text-muted-foreground">
            ({Math.round((ms / FRAME_MS) * 100)}% of a frame)
          </span>
        </span>
        <span className="text-xs text-muted-foreground">{label}</span>
      </figcaption>
    </figure>
  )
}
