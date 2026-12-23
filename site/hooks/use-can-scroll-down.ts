"use client"

import * as React from "react"

/**
 * Whether a scroll container has more content below what it shows.
 *
 * The bottom blur of the sidebar and of the table of contents only
 * hides something when there is something left to scroll to; on a
 * short list it would blur the last link for nothing.
 */
export function useCanScrollDown(ref: React.RefObject<HTMLElement | null>) {
  const [canScrollDown, setCanScrollDown] = React.useState(false)

  React.useEffect(() => {
    const element = ref.current

    if (!element) {
      return
    }

    const update = () => {
      setCanScrollDown(
        element.scrollHeight - element.clientHeight - element.scrollTop > 4
      )
    }

    update()
    element.addEventListener("scroll", update, { passive: true })
    const observer = new ResizeObserver(update)
    observer.observe(element)
    for (const child of Array.from(element.children)) {
      observer.observe(child)
    }

    return () => {
      element.removeEventListener("scroll", update)
      observer.disconnect()
    }
  }, [ref])

  return canScrollDown
}
