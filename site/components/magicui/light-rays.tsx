"use client"

import { useEffect, useState, type CSSProperties } from "react"

import { cn } from "@/lib/utils"

interface LightRaysProps extends React.HTMLAttributes<HTMLDivElement> {
  /** Ref to the root element. */
  ref?: React.Ref<HTMLDivElement>
  /** Total number of animated rays. */
  count?: number
  /** Base colour used for the gradients. */
  color?: string
  /** Kept for the API: the rays are soft gradients now, with no blur filter. */
  blur?: number
  /** Average seconds each ray takes to complete a cycle. */
  speed?: number
  /** CSS length for the ray height. */
  length?: string
}

type LightRay = {
  id: string
  left: number
  rotate: number
  width: number
  swing: number
  delay: number
  duration: number
  intensity: number
}

const createRays = (count: number, cycle: number): LightRay[] => {
  if (count <= 0) return []

  return Array.from({ length: count }, (_, index) => {
    const left = 8 + Math.random() * 84
    const rotate = -28 + Math.random() * 56
    const width = 160 + Math.random() * 160
    const swing = 0.8 + Math.random() * 1.8
    const delay = Math.random() * cycle
    const duration = cycle * (0.75 + Math.random() * 0.5)
    const intensity = 0.6 + Math.random() * 0.5

    return {
      id: `${index}-${Math.round(left * 10)}`,
      left,
      rotate,
      width,
      swing,
      delay,
      duration,
      intensity,
    }
  })
}

// Each ray is a soft gradient, not a blurred box: a `filter: blur()` of
// 40px on six large layers was redrawn on every frame they moved, and
// without a GPU that alone held the hero near 10 fps. The gradient fades on
// every side the way the blur did, and the ray only turns and fades
// (transform and opacity), which the compositor runs off the main thread.
// A CSS animation, so it holds still off screen (components/motion-governor).
const Ray = ({
  left,
  rotate,
  width,
  swing,
  delay,
  duration,
  intensity,
}: LightRay) => {
  return (
    <div
      className="pointer-events-none absolute -top-[12%] left-[var(--ray-left)] h-[var(--light-rays-length)] w-[var(--ray-width)] origin-top -translate-x-1/2 animate-[light-ray_var(--ray-duration)_ease-in-out_var(--ray-delay)_infinite_both] bg-[radial-gradient(ellipse_50%_100%_at_50%_0%,color-mix(in_srgb,var(--light-rays-color)_70%,transparent),transparent)] opacity-0 motion-reduce:hidden"
      style={
        {
          "--ray-left": `${left}%`,
          "--ray-width": `${width}px`,
          "--ray-from": `${rotate - swing}deg`,
          "--ray-to": `${rotate + swing}deg`,
          "--ray-intensity": intensity,
          // The pause between two passes (motion's repeatDelay) is in the
          // keyframes: the last tenth stays dark.
          "--ray-duration": `${duration * 1.1}s`,
          "--ray-delay": `${-delay}s`,
        } as CSSProperties
      }
    />
  )
}

export function LightRays({
  className,
  style,
  count = 7,
  color = "rgba(160, 210, 255, 0.2)",
  blur = 36,
  speed = 14,
  length = "70vh",
  ref,
  ...props
}: LightRaysProps) {
  const [rays, setRays] = useState<LightRay[]>([])
  const cycleDuration = Math.max(speed, 0.1)

  useEffect(() => {
    setRays(createRays(count, cycleDuration))
  }, [count, cycleDuration])

  return (
    <div
      ref={ref}
      className={cn(
        "pointer-events-none absolute inset-0 isolate overflow-hidden rounded-[inherit]",
        className
      )}
      style={
        {
          "--light-rays-color": color,
          "--light-rays-blur": `${blur}px`,
          "--light-rays-length": length,
          ...style,
        } as CSSProperties
      }
      {...props}
    >
      <div className="absolute inset-0 overflow-hidden">
        <div
          aria-hidden
          className="absolute inset-0 opacity-60"
          style={
            {
              background:
                "radial-gradient(circle at 20% 15%, color-mix(in srgb, var(--light-rays-color) 45%, transparent), transparent 70%)",
            } as CSSProperties
          }
        />
        <div
          aria-hidden
          className="absolute inset-0 opacity-60"
          style={
            {
              background:
                "radial-gradient(circle at 80% 10%, color-mix(in srgb, var(--light-rays-color) 35%, transparent), transparent 75%)",
            } as CSSProperties
          }
        />
        {rays.map((ray) => (
          <Ray key={ray.id} {...ray} />
        ))}
      </div>
    </div>
  )
}
