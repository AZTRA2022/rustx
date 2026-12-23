"use client"

// A small flowchart: boxes in columns (or rows), joined by Magic UI beams.
// Used from MDX instead of Mermaid for simple flowcharts.
import * as React from "react"
import { useReducedMotion } from "motion/react"

import { cn } from "@/lib/utils"
import { AnimatedBeam } from "@/components/magicui/animated-beam"

export type BeamFlowNode = { id: string; label: string; note?: string }
export type BeamFlowEdge = [from: string, to: string, label?: string]

export interface BeamFlowProps {
  /** "LR": columns from left to right (default). "TB": rows from top to bottom. */
  direction?: "LR" | "TB"
  /** Each inner array is one column (LR) or one row (TB), in order. */
  columns: BeamFlowNode[][]
  /** [from, to, label?] */
  edges: BeamFlowEdge[]
  caption?: string
}

type Point = { x: number; y: number }

export function BeamFlow({ direction = "LR", columns, edges, caption }: BeamFlowProps) {
  const reduced = useReducedMotion()
  const containerRef = React.useRef<HTMLDivElement>(null)
  const nodes = React.useMemo(() => columns.flat(), [columns])
  const labels = React.useMemo(
    () => Object.fromEntries(nodes.map((n) => [n.id, n.label.replace(/\n/g, " ")])),
    [nodes]
  )
  const refs = React.useMemo(
    () => Object.fromEntries(nodes.map((n) => [n.id, React.createRef<HTMLDivElement>()])),
    [nodes]
  )
  const [centers, setCenters] = React.useState<Record<string, Point>>({})

  // Measure node centers: for the labels and the beams' curvature.
  React.useLayoutEffect(() => {
    const container = containerRef.current
    if (!container) return
    const measure = () => {
      const box = container.getBoundingClientRect()
      const next: Record<string, Point> = {}
      for (const [id, ref] of Object.entries(refs)) {
        const r = ref.current?.getBoundingClientRect()
        if (r) next[id] = { x: r.left - box.left + r.width / 2, y: r.top - box.top + r.height / 2 }
      }
      setCenters(next)
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(container)
    return () => observer.disconnect()
  }, [refs])

  const vertical = direction === "TB"

  return (
    <figure className="not-typeset my-6 flex flex-col items-center gap-2">
      <div className="w-full overflow-x-auto">
        <div
          ref={containerRef}
          className={cn(
            "relative mx-auto flex w-max min-w-full justify-around p-4",
            vertical ? "flex-col gap-y-14" : "flex-row gap-x-14"
          )}
        >
          {columns.map((column, i) => (
            <div
              key={i}
              className={cn(
                "flex items-center justify-center",
                vertical ? "flex-row gap-x-8" : "flex-col gap-y-10"
              )}
            >
              {column.map((node) => (
                <div
                  key={node.id}
                  ref={refs[node.id]}
                  className="relative z-10 max-w-52 min-w-28 rounded-lg border bg-background px-3 py-2 text-center text-sm whitespace-pre-line text-foreground shadow-sm"
                >
                  {node.label}
                  {node.note ? (
                    <span className="mt-0.5 block text-xs text-muted-foreground">{node.note}</span>
                  ) : null}
                </div>
              ))}
            </div>
          ))}

          {edges.map(([from, to, label], i) => {
            const a = centers[from]
            const b = centers[to]
            // Two beams between the same pair: bend them apart.
            const pairIndex = edges.findIndex(([f, t]) => f === to && t === from)
            const side = pairIndex < 0 ? 0 : pairIndex > i ? -1 : 1
            const dy = a && b ? b.y - a.y : 0
            // AnimatedBeam bends on y only: LR keeps its natural curve; TB is drawn straight.
            const curvature = vertical ? -dy / 2 : side * 24
            const xOffset = vertical ? side * 10 : 0
            return (
              <React.Fragment key={`${from}-${to}-${i}`}>
                <AnimatedBeam
                  containerRef={containerRef}
                  fromRef={refs[from]}
                  toRef={refs[to]}
                  curvature={curvature}
                  startXOffset={xOffset}
                  endXOffset={xOffset}
                  reverse={a && b ? b.x < a.x : false}
                  delay={i * 0.4}
                  duration={4}
                  pathColor="currentColor"
                  pathOpacity={reduced ? 0.45 : 0.25}
                  gradientStartColor={reduced ? "transparent" : undefined}
                  gradientStopColor={reduced ? "transparent" : undefined}
                  className="text-foreground"
                />
                {label && a && b ? (
                  <span
                    aria-hidden="true"
                    className="pointer-events-none absolute z-20 max-w-40 rounded bg-background px-1 text-center text-xs leading-tight text-muted-foreground"
                    style={{
                      left: (a.x + b.x) / 2 + xOffset,
                      top: 0.75 * a.y + 0.25 * b.y - 0.5 * curvature,
                      transform: vertical && side
                        ? side < 0 ? "translate(-100%, -50%) translateX(-6px)" : "translate(6px, -50%)"
                        : "translate(-50%, -50%)",
                    }}
                  >
                    {label}
                  </span>
                ) : null}
              </React.Fragment>
            )
          })}
        </div>
      </div>
      <ul className="sr-only">
        {edges.map(([from, to, label], i) => (
          <li key={i}>
            {labels[from] ?? from} → {labels[to] ?? to}
            {label ? `: ${label}` : ""}
          </li>
        ))}
      </ul>
      {caption ? <figcaption className="text-sm text-muted-foreground">{caption}</figcaption> : null}
    </figure>
  )
}
