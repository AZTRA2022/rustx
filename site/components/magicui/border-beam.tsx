"use client"

import type { Transition } from "motion/react"

import { cn } from "@/lib/utils"

interface BorderBeamProps {
  /**
   * The size of the border beam.
   */
  size?: number
  /**
   * The duration of the border beam.
   */
  duration?: number
  /**
   * The delay of the border beam.
   */
  delay?: number
  /**
   * The color of the border beam from.
   */
  colorFrom?: string
  /**
   * The color of the border beam to.
   */
  colorTo?: string
  /**
   * The motion transition of the border beam.
   */
  transition?: Transition
  /**
   * The class name of the border beam.
   */
  className?: string
  /**
   * The style of the border beam.
   */
  style?: React.CSSProperties
  /**
   * Whether to reverse the animation direction.
   */
  reverse?: boolean
  /**
   * The initial offset position (0-100).
   */
  initialOffset?: number
  /**
   * The border width of the beam.
   */
  borderWidth?: number
}

export const BorderBeam = ({
  className,
  size = 50,
  delay = 0,
  duration = 6,
  colorFrom = "#ffaa40",
  colorTo = "#9c40ff",
  transition,
  style,
  reverse = false,
  initialOffset = 0,
  borderWidth = 1,
}: BorderBeamProps) => {
  return (
    <div
      className="pointer-events-none absolute inset-0 rounded-[inherit] border-(length:--border-beam-width) border-transparent mask-[linear-gradient(transparent,transparent),linear-gradient(#000,#000)] mask-intersect [mask-clip:padding-box,border-box]"
      style={
        {
          "--border-beam-width": `${borderWidth}px`,
        } as React.CSSProperties
      }
    >
      {/* A CSS animation rather than motion's: offset-distance cannot run
          on the compositor, and motion drove it from a JavaScript frame loop
          that never stopped. In CSS it costs no script, and it holds still
          off screen (components/motion-governor). The `transition` prop is
          read for its duration and delay only. */}
      <div
        className={cn(
          "absolute aspect-square animate-[border-beam_var(--beam-duration)_linear_var(--beam-delay)_infinite] motion-reduce:hidden",
          "bg-linear-to-l from-(--color-from) via-(--color-to) to-transparent",
          className
        )}
        style={
          {
            width: size,
            offsetPath: `rect(0 auto auto 0 round ${size}px)`,
            "--color-from": colorFrom,
            "--color-to": colorTo,
            "--beam-from": reverse ? `${100 - initialOffset}%` : `${initialOffset}%`,
            "--beam-to": reverse ? `${-initialOffset}%` : `${100 + initialOffset}%`,
            "--beam-duration": `${transition?.duration ?? duration}s`,
            "--beam-delay": `${-(transition?.delay ?? delay)}s`,
            ...style,
          } as React.CSSProperties
        }
      />
    </div>
  )
}
