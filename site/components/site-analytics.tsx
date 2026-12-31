"use client"

import { Analytics } from "@vercel/analytics/next"

/** Set in a browser by `/?notrack` (and cleared by `/?track`). */
const OPT_OUT = "rustx-notrack"

/**
 * Vercel Web Analytics, minus the browsers that opted out: the owner opens
 * `https://www.rustx.dev/?notrack` once on each device, and their visits are no
 * longer counted. Vercel cannot tell them apart from anyone else's.
 */
function keep<E>(event: E): E | null {
  try {
    const asked = new URLSearchParams(window.location.search)
    if (asked.has("notrack")) localStorage.setItem(OPT_OUT, "1")
    if (asked.has("track")) localStorage.removeItem(OPT_OUT)
    return localStorage.getItem(OPT_OUT) ? null : event
  } catch {
    // No storage (private mode, blocked): counted as anyone else.
    return event
  }
}

export function SiteAnalytics() {
  return <Analytics beforeSend={keep} />
}
