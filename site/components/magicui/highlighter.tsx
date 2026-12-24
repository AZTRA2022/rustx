"use client"

import { useLayoutEffect, useRef } from "react"
import type React from "react"
import { useInView } from "motion/react"
import type { RoughAnnotation } from "rough-notation/lib/model"

type AnnotationAction =
  | "highlight"
  | "underline"
  | "box"
  | "circle"
  | "strike-through"
  | "crossed-off"
  | "bracket"

interface HighlighterProps {
  /** The content to be highlighted/annotated. */
  children: React.ReactNode
  /** The type of annotation effect to apply. */
  action?: AnnotationAction
  /** The color of the highlight. */
  color?: string
  /** The width of the annotation stroke. */
  strokeWidth?: number
  /** Duration of the animation in milliseconds. */
  animationDuration?: number
  /** Number of times to draw the annotation (adds a sketchy effect when > 1). */
  iterations?: number
  /** Padding between the element and the annotation. */
  padding?: number
  /** Whether to annotate across multiple lines or treat content as a single line. */
  multiline?: boolean
  /** Controls whether the animation starts only when the element enters viewport. */
  isView?: boolean
}

export function Highlighter({
  children,
  action = "highlight",
  color = "#ffd1dc",
  strokeWidth = 1.5,
  animationDuration = 600,
  iterations = 2,
  padding = 2,
  multiline = true,
  isView = false,
}: HighlighterProps) {
  const elementRef = useRef<HTMLSpanElement>(null)

  const isInView = useInView(elementRef, {
    once: true,
    margin: "-10%",
  })

  // If isView is false, always show. If isView is true, wait for inView
  const shouldShow = !isView || isInView

  useLayoutEffect(() => {
    const element = elementRef.current
    let annotation: RoughAnnotation | null = null
    let resizeObserver: ResizeObserver | null = null
    let cancelled = false

    if (shouldShow && element) {
      const annotationConfig = {
        type: action,
        color,
        strokeWidth,
        animationDuration,
        iterations,
        padding,
        multiline,
      }

      // rough-notation is loaded with the first mark that is drawn, not with the page.
      import("rough-notation").then(({ annotate }) => {
        if (cancelled) return
        const currentAnnotation = annotate(element, annotationConfig)
        annotation = currentAnnotation
        currentAnnotation.show()

        // A layout change redraws the mark where the text now is. show() on
        // a mark already shown redraws it at once, without replaying the
        // stroke (hide() then show() animated it again each time). The body
        // resizes often while a page loads (lazy figures, fonts): one redraw
        // per burst, not one per change.
        let timer: ReturnType<typeof setTimeout> | null = null
        resizeObserver = new ResizeObserver(() => {
          if (timer) clearTimeout(timer)
          timer = setTimeout(() => {
            timer = null
            if (!cancelled && currentAnnotation.isShowing()) {
              currentAnnotation.show()
            }
          }, 150)
        })

        resizeObserver.observe(element)
        resizeObserver.observe(document.body)
      })
    }

    return () => {
      cancelled = true
      annotation?.remove()
      if (resizeObserver) {
        resizeObserver.disconnect()
      }
    }
  }, [
    shouldShow,
    action,
    color,
    strokeWidth,
    animationDuration,
    iterations,
    padding,
    multiline,
  ])

  return (
    // Inline, not inline-block: a long phrase wraps with the sentence instead
    // of becoming a box that breaks the line before it; `multiline` then
    // draws the mark under each line the phrase spans.
    <span
      ref={elementRef}
      className="relative inline bg-transparent [box-decoration-break:clone]"
    >
      {children}
    </span>
  )
}
