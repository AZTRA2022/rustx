"use client"

import { MotionConfig } from "motion/react"
import type { ComponentProps } from "react"

import { BlurFade } from "@/components/magicui/blur-fade"

/** BlurFade that drops its movement when the reader asks for reduced motion. */
export function FadeIn(props: ComponentProps<typeof BlurFade>) {
  return (
    <MotionConfig reducedMotion="user">
      <BlurFade inView direction="up" {...props} />
    </MotionConfig>
  )
}
