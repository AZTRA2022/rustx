"use client"

import dynamic from "next/dynamic"
import { useMemo, useRef, type ReactNode } from "react"
import { useInView, useReducedMotion } from "motion/react"
import { useTheme } from "next-themes"
import type { COBEOptions } from "cobe"

import { cn } from "@/lib/utils"

// The heavy backgrounds of the home page: canvases, WebGL and many animated
// nodes. Each one is its own client chunk (next/dynamic, ssr: false), loaded
// only once its section comes near the viewport, so the first paint is the
// text and nothing else. They are decoration: aria-hidden, no pointer events.

const LightRays = dynamic(
  () => import("@/components/magicui/light-rays").then((m) => m.LightRays),
  { ssr: false }
)
const Particles = dynamic(
  () => import("@/components/magicui/particles").then((m) => m.Particles),
  { ssr: false }
)
const RetroGrid = dynamic(
  () => import("@/components/magicui/retro-grid").then((m) => m.RetroGrid),
  { ssr: false }
)
const WarpBackground = dynamic(
  () =>
    import("@/components/magicui/warp-background").then(
      (m) => m.WarpBackground
    ),
  { ssr: false }
)
const Globe = dynamic(
  () => import("@/components/magicui/globe").then((m) => m.Globe),
  { ssr: false }
)

/**
 * Mounts its children once the box is within 200px of the viewport. With
 * `still`, a reader who asks for reduced motion gets nothing at all: for the
 * effects that are only movement.
 */
function WhenVisible({
  children,
  className,
  still = false,
}: {
  children: ReactNode
  className?: string
  still?: boolean
}) {
  const ref = useRef<HTMLDivElement>(null)
  const inView = useInView(ref, { once: true, margin: "200px" })
  const reduceMotion = useReducedMotion()
  const show = inView && !(still && reduceMotion)

  return (
    <div
      ref={ref}
      aria-hidden="true"
      className={cn("pointer-events-none absolute inset-0 -z-10", className)}
    >
      {show ? children : null}
    </div>
  )
}

/** Warm rays falling from the top of the hero. */
export function HeroRays() {
  return (
    <WhenVisible still>
      <LightRays
        count={6}
        color="rgba(249, 115, 22, 0.22)"
        blur={40}
        speed={16}
        length="60vh"
      />
    </WhenVisible>
  )
}

/** A few slow sparks behind the scroll-revealed sentence. */
export function RevealParticles() {
  return (
    <WhenVisible still>
      <Particles
        className="size-full"
        quantity={60}
        staticity={60}
        ease={60}
        size={0.5}
        color="#f97316"
      />
    </WhenVisible>
  )
}

/**
 * The receding grid under the measurements. Its own fade is white or black;
 * it is set here to the page's background so it meets the theme exactly.
 * RetroGrid stops scrolling by itself under reduced motion.
 */
export function MeasureGrid() {
  return (
    <WhenVisible className="[mask-image:linear-gradient(to_bottom,transparent,black_40%)]">
      <RetroGrid
        angle={70}
        cellSize={56}
        opacity={0.4}
        className="[&>div:last-child]:from-background"
      />
    </WhenVisible>
  )
}

/** The tunnel behind the last call to action. Its beams hide themselves under reduced motion. */
export function CtaWarp() {
  return (
    <WhenVisible>
      <WarpBackground
        className="absolute inset-0 rounded-none border-0 p-0"
        perspective={120}
        beamsPerSide={4}
        beamSize={4}
        beamDuration={4}
        gridColor="var(--border)"
      >
        <span />
      </WarpBackground>
    </WhenVisible>
  )
}

/**
 * A plain turning globe behind the section on the three systems. No marker:
 * there is no map of users to show, only the idea of one program built for
 * each desktop. Hidden under reduced motion, since it is only movement.
 */
export function SystemsGlobe({ className }: { className?: string }) {
  const { resolvedTheme } = useTheme()
  const dark = resolvedTheme === "dark"

  const config = useMemo<COBEOptions>(
    () => ({
      width: 800,
      height: 800,
      onRender: () => {},
      devicePixelRatio: 2,
      phi: 0,
      theta: 0.3,
      dark: dark ? 1 : 0,
      diffuse: dark ? 1.2 : 0.4,
      mapSamples: 16000,
      mapBrightness: dark ? 4 : 1.2,
      baseColor: dark ? [0.3, 0.3, 0.3] : [1, 1, 1],
      markerColor: [249 / 255, 115 / 255, 22 / 255],
      glowColor: dark ? [0.2, 0.2, 0.2] : [1, 1, 1],
      markers: [],
    }),
    [dark]
  )

  return (
    <WhenVisible still className={className}>
      <Globe config={config} className="max-w-[36rem]" />
    </WhenVisible>
  )
}
