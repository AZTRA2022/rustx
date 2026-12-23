"use client"

import { useEffect, useState } from "react"

const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365 * 24 * 3600],
  ["month", 30 * 24 * 3600],
  ["week", 7 * 24 * 3600],
  ["day", 24 * 3600],
  ["hour", 3600],
  ["minute", 60],
]

function relative(iso: string, now: number) {
  const seconds = (new Date(iso).getTime() - now) / 1000
  const rtf = new Intl.RelativeTimeFormat("en", { numeric: "auto" })
  for (const [unit, size] of UNITS) {
    if (Math.abs(seconds) >= size) return rtf.format(Math.round(seconds / size), unit)
  }
  return "just now"
}

/**
 * A date as "3 hours ago". The page is prerendered, so the server sends
 * the plain date (`fallback`) and the browser swaps in the relative one
 * after hydration: no mismatch, and the full date stays in the tooltip.
 */
export function RelativeTime({
  date,
  fallback,
  className,
}: {
  date: string
  fallback: string
  className?: string
}) {
  const [text, setText] = useState(fallback)
  useEffect(() => {
    setText(relative(date, Date.now()))
  }, [date])
  return (
    <time dateTime={date} title={fallback} className={className}>
      {text}
    </time>
  )
}
