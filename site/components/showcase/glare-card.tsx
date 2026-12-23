"use client"

import type { CSSProperties, ReactNode } from "react"

import { GlareHover } from "@/components/magicui/glare-hover"
import { cn } from "@/lib/utils"

/**
 * A glare that sweeps across a card when the pointer enters it. Its colour
 * comes from the theme's primary token, so light and dark both hold; with
 * reduced motion there is no glare.
 */
export function GlareCard({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <GlareHover
      width="100%"
      height="100%"
      background="transparent"
      angle={-35}
      size={300}
      duration={800}
      className={cn(
        "cursor-auto place-items-stretch motion-reduce:before:hidden",
        className
      )}
      style={
        {
          "--gh-rgba":
            "color-mix(in oklab, var(--color-primary) 16%, transparent)",
        } as CSSProperties
      }
    >
      {children}
    </GlareHover>
  )
}
