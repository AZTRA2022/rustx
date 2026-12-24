"use client"

import * as React from "react"

import { cn } from "@/lib/utils"
import { observeInView } from "@/components/magicui/in-view"

interface ShineBorderProps extends React.HTMLAttributes<HTMLDivElement> {
  /**
   * Width of the border in pixels
   * @default 1
   */
  borderWidth?: number
  /**
   * Duration of the animation in seconds
   * @default 14
   */
  duration?: number
  /**
   * Color of the border, can be a single color or an array of colors
   * @default "#000000"
   */
  shineColor?: string | string[]
}

/**
 * Shine Border
 *
 * An animated background border effect component with configurable properties.
 */
export function ShineBorder({
  borderWidth = 1,
  duration = 14,
  shineColor = "#000000",
  className,
  style,
  ...props
}: ShineBorderProps) {
  const ref = React.useRef<HTMLDivElement>(null)

  // The shine runs only while the border is on screen (a page may hold many
  // callouts). Set on the element directly, so scrolling never re-renders.
  React.useEffect(() => {
    const element = ref.current
    if (!element) return
    element.style.setProperty("--shine-state", "paused")
    return observeInView(element, (inView) => {
      element.style.setProperty("--shine-state", inView ? "running" : "paused")
    })
  }, [])

  // The border is a mask over a gradient three times its size. Magic UI
  // moved the gradient with background-position, which repaints the whole
  // box every frame (on the changelog, a card 900px square). Here the
  // gradient is drawn once and slides with a transform, on the compositor;
  // the path is the same (0% -> 100% -> 0% of the free space, both axes).
  return (
    <div
      ref={ref}
      style={
        {
          "--border-width": `${borderWidth}px`,
          "--duration": `${duration}s`,
          mask: `linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)`,
          WebkitMask: `linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)`,
          WebkitMaskComposite: "xor",
          maskComposite: "exclude",
          padding: "var(--border-width)",
          ...style,
        } as React.CSSProperties
      }
      className={cn(
        "pointer-events-none absolute inset-0 size-full overflow-hidden rounded-[inherit]",
        className
      )}
      {...props}
    >
      <div
        className="absolute top-0 left-0 h-[300%] w-[300%] [animation-play-state:var(--shine-state,running)] motion-safe:animate-[shine-slide_var(--duration)_linear_infinite]"
        style={{
          backgroundImage: `radial-gradient(transparent,transparent, ${
            Array.isArray(shineColor) ? shineColor.join(",") : shineColor
          },transparent,transparent)`,
        }}
      />
    </div>
  )
}
