"use client"

import { TextAnimate } from "@/components/magicui/text-animate"
import { useReducedMotion } from "@/components/showcase/use-reduced-motion"

/**
 * A heading's text, revealed word by word once. With reduced motion it is
 * the plain text. Put it inside the heading element, which keeps its styles.
 */
export function AnimatedTitle({ children }: { children: string }) {
  const reduced = useReducedMotion()

  if (reduced) return <>{children}</>

  return (
    <TextAnimate as="span" by="word" animation="blurInUp" duration={0.5} once>
      {children}
    </TextAnimate>
  )
}
