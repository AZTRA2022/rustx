"use client"

import dynamic from "next/dynamic"

const InteractiveGridPattern = dynamic(
  () =>
    import("@/components/magicui/interactive-grid-pattern").then(
      (m) => m.InteractiveGridPattern
    ),
  { ssr: false }
)

/**
 * Behind the changelog's title: a grid whose cells light under the
 * pointer. It moves only when the pointer does.
 */
export function HeaderGrid() {
  return (
    <div aria-hidden="true" className="absolute inset-0 -z-10 overflow-hidden">
      <InteractiveGridPattern
        width={40}
        height={40}
        squares={[48, 16]}
        className="border-0 mask-[radial-gradient(ellipse_at_center,white,transparent_75%)]"
        squaresClassName="stroke-border"
      />
    </div>
  )
}
