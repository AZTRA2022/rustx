"use client"

import * as React from "react"

import { Pointer } from "@/components/magicui/pointer"

const QUERY =
  "(any-hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference)"

function subscribe(onChange: () => void) {
  const query = window.matchMedia(QUERY)
  query.addEventListener("change", onChange)
  return () => query.removeEventListener("change", onChange)
}

/**
 * The footer's signature line. Over this one line only, with a mouse and
 * motion allowed, the pointer becomes a small arrow in the text's color
 * (Magic UI's Pointer); everywhere else the cursor is the system's.
 */
export function FooterBrand({ children }: { children: React.ReactNode }) {
  const enabled = React.useSyncExternalStore(
    subscribe,
    () => window.matchMedia(QUERY).matches,
    () => false
  )

  return (
    <div className="relative px-2">
      {children}
      {enabled && (
        <Pointer>
          <svg
            aria-hidden="true"
            viewBox="0 0 16 16"
            width="20"
            height="20"
            className="-rotate-70 fill-foreground stroke-background"
            strokeWidth="1"
          >
            <path d="M14.082 2.182a.5.5 0 0 1 .103.557L8.528 15.467a.5.5 0 0 1-.917-.007L5.57 10.694.803 8.652a.5.5 0 0 1-.006-.916l12.728-5.657a.5.5 0 0 1 .556.103z" />
          </svg>
        </Pointer>
      )}
    </div>
  )
}
