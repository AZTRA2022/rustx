"use client"

import { useEffect, useState } from "react"

import { NumberTicker } from "@/components/magicui/number-ticker"
import { cn } from "@/lib/utils"

/**
 * NumberTicker for a real count. Screen readers get the number at once;
 * with reduced motion the number is shown as is, without counting up.
 */
export function StatTicker({
  value,
  className,
}: {
  value: number
  className?: string
}) {
  // Read after mount, so the server HTML and the first client render agree.
  const [reduce, setReduce] = useState(false)
  useEffect(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)")
    const update = () => setReduce(mq.matches)
    update()
    mq.addEventListener("change", update)
    return () => mq.removeEventListener("change", update)
  }, [])
  const text = new Intl.NumberFormat("en-US").format(value)
  return (
    <>
      <span className="sr-only">{text}</span>
      {reduce ? (
        <span
          aria-hidden="true"
          className={cn("inline-block tracking-wider tabular-nums", className)}
        >
          {text}
        </span>
      ) : (
        <NumberTicker
          aria-hidden="true"
          value={value}
          className={cn("text-foreground dark:text-foreground", className)}
        />
      )}
    </>
  )
}
