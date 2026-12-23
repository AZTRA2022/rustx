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

  // The shine moves a background, which repaints every frame: it runs only
  // while the border is on screen (a page may hold many callouts). Set on the
  // element directly, so scrolling never re-renders.
  React.useEffect(() => {
    const element = ref.current
    if (!element) return
    element.style.animationPlayState = "paused"
    return observeInView(element, (inView) => {
      element.style.animationPlayState = inView ? "running" : "paused"
    })
  }, [])

  return (
    <div
      ref={ref}
      style={
        {
          "--border-width": `${borderWidth}px`,
          "--duration": `${duration}s`,
          backgroundImage: `radial-gradient(transparent,transparent, ${
            Array.isArray(shineColor) ? shineColor.join(",") : shineColor
          },transparent,transparent)`,
          backgroundSize: "300% 300%",
          mask: `linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)`,
          WebkitMask: `linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)`,
          WebkitMaskComposite: "xor",
          maskComposite: "exclude",
          padding: "var(--border-width)",
          ...style,
        } as React.CSSProperties
      }
      className={cn(
        "motion-safe:animate-shine pointer-events-none absolute inset-0 size-full rounded-[inherit]",
        className
      )}
      {...props}
    />
  )
}
