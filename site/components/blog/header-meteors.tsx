"use client"

import dynamic from "next/dynamic"

const Meteors = dynamic(
  () => import("@/components/magicui/meteors").then((m) => m.Meteors),
  { ssr: false }
)

/**
 * Meteors across a page header, behind its text. Decorative; the meteors
 * hide themselves with reduced motion. The header needs `relative isolate
 * overflow-hidden`.
 */
export function HeaderMeteors() {
  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 -z-10 overflow-hidden [mask-image:linear-gradient(to_bottom,black_40%,transparent)]"
    >
      <Meteors number={14} minDuration={4} maxDuration={12} />
    </div>
  )
}
