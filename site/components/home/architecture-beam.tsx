"use client"

import { useRef, type ReactNode, type RefObject } from "react"

import { cn } from "@/lib/utils"
import { AnimatedBeam } from "@/components/magicui/animated-beam"

function Node({
  ref,
  children,
  className,
}: {
  ref: RefObject<HTMLDivElement | null>
  children: ReactNode
  className?: string
}) {
  return (
    <div
      ref={ref}
      className={cn(
        "z-10 flex items-center justify-center rounded-full border border-border bg-background px-3 py-1.5 font-mono text-xs whitespace-nowrap text-foreground shadow-sm",
        className
      )}
    >
      {children}
    </div>
  )
}

/** Your Rust, the .rsx pages and the npm libraries, drawn by one engine into one window. */
export function ArchitectureBeam({ className }: { className?: string }) {
  const containerRef = useRef<HTMLDivElement>(null)
  const rustRef = useRef<HTMLDivElement>(null)
  const rsxRef = useRef<HTMLDivElement>(null)
  const npmRef = useRef<HTMLDivElement>(null)
  const engineRef = useRef<HTMLDivElement>(null)
  const windowRef = useRef<HTMLDivElement>(null)

  const beam = {
    containerRef,
    toRef: engineRef,
    pathColor: "var(--color-muted-foreground)",
    gradientStartColor: "#f97316",
    gradientStopColor: "#f59e0b",
    duration: 4,
  }

  return (
    <div
      ref={containerRef}
      className={cn(
        "relative flex w-full items-center justify-between gap-2 py-2",
        className
      )}
    >
      <div className="flex flex-col gap-3">
        <Node ref={rustRef}>Rust</Node>
        <Node ref={rsxRef}>.rsx</Node>
        <Node ref={npmRef}>npm</Node>
      </div>
      <Node ref={engineRef} className="border-orange-500/50 px-4 py-2">
        engine
      </Node>
      <Node ref={windowRef}>window</Node>

      <AnimatedBeam {...beam} fromRef={rustRef} curvature={-20} />
      <AnimatedBeam {...beam} fromRef={rsxRef} />
      <AnimatedBeam {...beam} fromRef={npmRef} curvature={20} />
      <AnimatedBeam
        {...beam}
        fromRef={engineRef}
        toRef={windowRef}
        delay={0.5}
      />
    </div>
  )
}
