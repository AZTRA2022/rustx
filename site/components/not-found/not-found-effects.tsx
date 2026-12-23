"use client"

import dynamic from "next/dynamic"
import { MotionConfig, useReducedMotion } from "motion/react"

import { useCanvasColor } from "@/components/not-found/use-canvas-color"

/*
 * The root not-found file ships with every page, so everything heavy here
 * is loaded only when the 404 screen actually renders.
 */

const GlyphMatrix = dynamic(
  () => import("@/components/magicui/glyph-matrix").then((m) => m.GlyphMatrix),
  { ssr: false }
)

const Dither = dynamic(
  () => import("@/components/magicui/dither").then((m) => m.Dither),
  { ssr: false }
)

const ComicText = dynamic(
  () => import("@/components/magicui/comic-text").then((m) => m.ComicText),
  { ssr: false }
)

const Floating3DParticles = dynamic(
  () =>
    import("@/components/magicui/floating-3d-particles").then(
      (m) => m.Floating3DParticles
    ),
  { ssr: false }
)

/** Behind the message: glyphs that change one by one, in the muted colour. */
export function GlyphBackdrop() {
  const color = useCanvasColor("--muted-foreground", "#737373")
  const reduced = useReducedMotion()

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 -z-10 mask-[radial-gradient(ellipse_at_center,white,transparent_75%)] opacity-60"
    >
      <GlyphMatrix
        color={color}
        cellSize={16}
        fadeBottom={0.7}
        // With reduced motion, one still frame.
        interval={reduced ? Number.MAX_SAFE_INTEGER : 120}
      />
    </div>
  )
}

/** The 404 itself, in comic letters over a dithered field. Decorative. */
export function NotFoundArt() {
  return (
    <div
      aria-hidden="true"
      className="relative flex aspect-[4/3] w-full items-center justify-center overflow-hidden rounded-xl border border-border bg-surface text-muted-foreground"
    >
      <Dither pattern="aurora" colors="currentColor" className="absolute inset-0" />
      <MotionConfig reducedMotion="user">
        <ComicText fontSize={6} className="relative">
          404
        </ComicText>
      </MotionConfig>
    </div>
  )
}

/** Behind the ways out: particles that drift, in the theme's text colour. */
export function ParticlesBackdrop() {
  const color = useCanvasColor("--muted-foreground", "#737373")

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 -z-10 overflow-hidden"
    >
      <Floating3DParticles
        quantity={120}
        color={color}
        size={3}
        opacity={0.35}
        drift={0.4}
        depth={0.6}
        className="absolute inset-0 size-full"
      />
    </div>
  )
}
