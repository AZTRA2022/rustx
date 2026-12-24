"use client"

import { useEffect, useRef } from "react"
import createGlobe, { type COBEOptions } from "cobe"
import { useMotionValue, useSpring } from "motion/react"

import { cn } from "@/lib/utils"
import { observeInView } from "@/components/magicui/in-view"
import { isSoftwareRendering, SOFTWARE_FPS } from "@/components/magicui/render-budget"

const MOVEMENT_DAMPING = 1400

const GLOBE_CONFIG: COBEOptions = {
  width: 800,
  height: 800,
  onRender: () => {},
  devicePixelRatio: 2,
  phi: 0,
  theta: 0.3,
  dark: 0,
  diffuse: 0.4,
  mapSamples: 16000,
  mapBrightness: 1.2,
  baseColor: [1, 1, 1],
  markerColor: [251 / 255, 100 / 255, 21 / 255],
  glowColor: [1, 1, 1],
  markers: [
    { location: [14.5995, 120.9842], size: 0.03 },
    { location: [19.076, 72.8777], size: 0.1 },
    { location: [23.8103, 90.4125], size: 0.05 },
    { location: [30.0444, 31.2357], size: 0.07 },
    { location: [39.9042, 116.4074], size: 0.08 },
    { location: [-23.5505, -46.6333], size: 0.1 },
    { location: [19.4326, -99.1332], size: 0.1 },
    { location: [40.7128, -74.006], size: 0.1 },
    { location: [34.6937, 135.5022], size: 0.05 },
    { location: [41.0082, 28.9784], size: 0.06 },
  ],
}

export function Globe({
  className,
  config = GLOBE_CONFIG,
}: {
  /** The css classes for the component. */
  className?: string
  /** Configuration options for the globe. See the [COBE documentation](https://cobe.vercel.app). */
  config?: COBEOptions
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const phiRef = useRef(0)
  const widthRef = useRef(0)
  const pointerInteracting = useRef<number | null>(null)
  // Set by the effect below when the globe is drawn on the processor.
  const dragFrames = useRef<(dragging: boolean) => void>(() => {})
  const pointerInteractionMovement = useRef(0)

  const r = useMotionValue(0)
  const rs = useSpring(r, {
    mass: 1,
    damping: 30,
    stiffness: 100,
  })

  const updatePointerInteraction = (value: number | null) => {
    pointerInteracting.current = value
    dragFrames.current(value !== null)
    if (canvasRef.current) {
      canvasRef.current.style.cursor = value !== null ? "grabbing" : "grab"
    }
  }

  const updateMovement = (clientX: number) => {
    if (pointerInteracting.current !== null) {
      const delta = clientX - pointerInteracting.current
      pointerInteractionMovement.current = delta
      r.set(r.get() + delta / MOVEMENT_DAMPING)
    }
  }

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return

    const gl =
      canvas.getContext("webgl2") ||
      canvas.getContext("webgl") ||
      canvas.getContext("experimental-webgl")
    if (!gl) return

    const onResize = () => {
      widthRef.current = canvas.offsetWidth
    }

    window.addEventListener("resize", onResize)
    onResize()

    // At most 1.5 device pixels per CSS pixel, and no more than the screen
    // has: the globe is redrawn whole on every frame it turns.
    const dpr = Math.min(window.devicePixelRatio || 1, config.devicePixelRatio || 1.5, 1.5)
    const slow = isSoftwareRendering()
    const step = slow ? 60 / SOFTWARE_FPS : 1

    const globe = createGlobe(canvas, {
      ...config,
      devicePixelRatio: dpr,
      width: widthRef.current * dpr,
      height: widthRef.current * dpr,
      onRender: (state) => {
        if (!pointerInteracting.current) phiRef.current += 0.005 * step
        state.phi = phiRef.current + rs.get()
        config.onRender(state)
        state.width = widthRef.current * dpr
        state.height = widthRef.current * dpr
      },
    })

    // The render loop stops while the globe is off screen. Drawn on the
    // processor (no GPU), one frame of its shader costs more than a frame of
    // the page: the globe is drawn once and holds still, and turns (at
    // SOFTWARE_FPS) only while it is dragged.
    let timer: number | undefined
    const stopObserving = observeInView(canvas, (inView) => {
      if (!slow) {
        globe.toggle(inView)
        return
      }
      globe.toggle(false)
      if (inView) globe.render()
    })
    if (slow) {
      dragFrames.current = (dragging) => {
        window.clearInterval(timer)
        if (dragging) {
          timer = window.setInterval(() => globe.render(), 1000 / SOFTWARE_FPS)
        } else {
          // Once more where the drag's spring comes to rest.
          timer = window.setTimeout(() => globe.render(), 500)
        }
      }
    }

    const revealTimer = setTimeout(() => {
      canvas.style.opacity = "1"
    }, 0)
    return () => {
      clearTimeout(revealTimer)
      stopObserving()
      window.clearInterval(timer)
      dragFrames.current = () => {}
      globe.destroy()
      window.removeEventListener("resize", onResize)
    }
  }, [rs, config])

  return (
    <div
      className={cn(
        "absolute inset-0 mx-auto aspect-square w-full max-w-150",
        className
      )}
    >
      <canvas
        className={cn(
          "size-full opacity-0 transition-opacity duration-500 contain-[layout_paint_size]"
        )}
        ref={canvasRef}
        onPointerDown={(e) => {
          pointerInteracting.current = e.clientX
          updatePointerInteraction(e.clientX)
        }}
        onPointerUp={() => updatePointerInteraction(null)}
        onPointerOut={() => updatePointerInteraction(null)}
        onMouseMove={(e) => updateMovement(e.clientX)}
        onTouchMove={(e) =>
          e.touches[0] && updateMovement(e.touches[0].clientX)
        }
      />
    </div>
  )
}
