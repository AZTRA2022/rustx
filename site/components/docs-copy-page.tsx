"use client"

import * as React from "react"
import { IconCheck, IconCopy } from "@tabler/icons-react"
import { useTheme } from "next-themes"

import { cn } from "@/lib/utils"
import { useCopyToClipboard } from "@/hooks/use-copy-to-clipboard"
import { CopyParticles } from "@/components/copy-particles"
import { RippleButtonShader } from "@/components/magicui/ripple-button-shader"
import { buttonVariants } from "@/components/ui/button"

/** The button's background, as sRGB channels from 0 to 1, read from the page. */
function readBackground(): [number, number, number] | null {
  const probe = document.createElement("span")
  probe.className = "bg-secondary"
  probe.style.display = "none"
  document.body.appendChild(probe)
  const color = getComputedStyle(probe).backgroundColor
  probe.remove()

  // The canvas turns any CSS color (oklch included) into sRGB bytes.
  const canvas = document.createElement("canvas")
  canvas.width = canvas.height = 1
  const context = canvas.getContext("2d")
  if (!context) {
    return null
  }
  context.fillStyle = color
  context.fillRect(0, 0, 1, 1)
  const [r, g, b] = context.getImageData(0, 0, 1, 1).data
  return [r / 255, g / 255, b / 255]
}

/**
 * The surface the shader paints: the secondary color at rest, and a wave
 * from the press, lighter on a dark button and darker on a light one.
 */
function surfaceFor([r, g, b]: [number, number, number]) {
  const light = 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.5
  const tint = light ? "-0.10" : "0.16"
  return `
vec3 surface(vec2 p) {
  vec3 base = vec3(${r.toFixed(4)}, ${g.toFixed(4)}, ${b.toFixed(4)});
  return base + vec3(${tint}) * ring(p, 10.) + vec3(${light ? "0.025" : "0.04"}) * wave(p, 24.);
}`
}

const FALLBACK_SURFACE = surfaceFor([0.9606, 0.9606, 0.9606])

/**
 * “Copy page”.
 *
 * shadcn opens a menu here to v0, ChatGPT and Claude; we keep the
 * only thing that belongs to no one: the text of the page, as
 * it is written.
 *
 * A press sends a wave across the button (Magic UI's
 * RippleButtonShader, with a CSS ripple where WebGL is missing) and a
 * few particles (CoolMode); both stay still with reduced motion.
 */
export function DocsCopyPage({ page }: { page: string; url?: string }) {
  const { copyToClipboard, isCopied } = useCopyToClipboard()
  const { resolvedTheme } = useTheme()
  const [shader, setShader] = React.useState<string | null>(null)

  React.useEffect(() => {
    // After next-themes has swapped the class on <html>.
    const frame = requestAnimationFrame(() => {
      const background = readBackground()
      setShader(background ? surfaceFor(background) : null)
    })
    return () => cancelAnimationFrame(frame)
  }, [resolvedTheme])

  return (
    <CopyParticles>
      <RippleButtonShader
        // Until the color is read, the light theme's secondary (oklch 0.97).
        shader={shader ?? FALLBACK_SURFACE}
        rippleColor="var(--muted-foreground)"
        className={cn(
          buttonVariants({ variant: "secondary", size: "sm" }),
          "h-8 cursor-pointer border-0 shadow-none md:h-7 [&>div]:flex [&>div]:items-center [&>div]:gap-1.5"
        )}
        onClick={() => copyToClipboard(page)}
      >
        {isCopied ? (
          <IconCheck className="size-3.5" />
        ) : (
          <IconCopy className="size-3.5" />
        )}
        {isCopied ? "Copied" : "Copy page"}
      </RippleButtonShader>
    </CopyParticles>
  )
}
