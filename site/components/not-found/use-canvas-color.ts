"use client"

import { useEffect, useState } from "react"
import { useTheme } from "next-themes"

/**
 * A theme token (`--muted-foreground`) as `#rrggbb`, for the canvas effects,
 * which cannot read CSS variables (and some only take hex). Read again when
 * the theme changes, so light and dark both hold.
 */
export function useCanvasColor(token: string, fallback: string): string {
  const { resolvedTheme } = useTheme()
  const [hex, setHex] = useState(fallback)

  useEffect(() => {
    const value = getComputedStyle(document.documentElement)
      .getPropertyValue(token)
      .trim()
    if (!value) return
    const probe = document.createElement("canvas")
    probe.width = probe.height = 1
    const ctx = probe.getContext("2d")
    if (!ctx) return
    // An unsupported colour leaves the fallback in place, not black.
    ctx.fillStyle = fallback
    ctx.fillStyle = value
    ctx.fillRect(0, 0, 1, 1)
    const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data
    setHex(
      "#" + [r, g, b].map((n) => n.toString(16).padStart(2, "0")).join("")
    )
  }, [token, fallback, resolvedTheme])

  return hex
}
