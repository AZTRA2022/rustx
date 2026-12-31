"use client"

import { useEffect, useRef, useState } from "react"
import {
  AnimatePresence,
  motion,
  MotionConfig,
  type MotionProps,
} from "motion/react"

import { cn } from "@/lib/utils"
import { useActive } from "@/components/magicui/in-view"

interface WordRotateProps {
  /** An array of words to rotate through. */
  words: string[]
  /** Duration of the animation. */
  duration?: number
  /** An object containing motion animation props. */
  motionProps?: MotionProps
  /** The class name to be applied to the component. */
  className?: string
}

export function WordRotate({
  words,
  duration = 2500,
  motionProps = {
    initial: { opacity: 0, y: -50 },
    animate: { opacity: 1, y: 0 },
    exit: { opacity: 0, y: 50 },
    transition: { duration: 0.25, ease: "easeOut" },
  },
  className,
}: WordRotateProps) {
  const [index, setIndex] = useState(0)
  // Turns only while it can be seen and the tab is shown.
  const ref = useRef<HTMLDivElement>(null)
  const isDocumentVisible = useActive(ref, "100px")

  useEffect(() => {
    if (
      !isDocumentVisible ||
      words.length <= 1 ||
      !Number.isFinite(duration) ||
      duration <= 0
    ) {
      return
    }

    const interval = setInterval(() => {
      setIndex((prevIndex) => (prevIndex + 1) % words.length)
    }, duration)

    // Clean up interval on unmount
    return () => clearInterval(interval)
  }, [words.length, duration, isDocumentVisible])

  if (words.length === 0) {
    return null
  }

  const currentIndex = index % words.length

  return (
    <div ref={ref} className="overflow-hidden py-2">
      <MotionConfig reducedMotion="user">
        <AnimatePresence mode="wait">
          {/* A span: a rotating word is not the page's title, and a second
              <h1> at opacity 0 reads to a crawler as hidden text. */}
          <motion.span
            key={words[currentIndex]}
            className={cn("block", className)}
            {...motionProps}
          >
            {words[currentIndex]}
          </motion.span>
        </AnimatePresence>
      </MotionConfig>
    </div>
  )
}
