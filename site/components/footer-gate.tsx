"use client"

import { usePathname } from "next/navigation"
import type { ReactNode } from "react"

/**
 * The documentation has no footer. This used to be the CSS
 * `group-has-[[data-slot=docs]]/body:hidden`, a `:has()` on <body> with a
 * descendant after it: Chrome then cannot tell which elements it affects, and
 * every node inserted anywhere in the page (a tooltip, the search dialog, a
 * hover card) recalculated the style of the whole document, 100 ms and more
 * on a slow machine. The path says the same thing for free.
 */
export function FooterGate({ children }: { children: ReactNode }) {
  const pathname = usePathname()
  if (pathname === "/docs" || pathname?.startsWith("/docs/")) return null
  return children
}
