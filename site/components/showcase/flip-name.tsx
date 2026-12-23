"use client"

import Text3DFlip from "@/components/magicui/text-3d-flip"
import { useReducedMotion } from "@/components/showcase/use-reduced-motion"

/**
 * An application's name as its card heading: the letters flip on hover.
 * Screen readers get the name once, from the sr-only copy; the flipping
 * letters are decorative. With reduced motion it is the plain name.
 */
export function FlipName({ name }: { name: string }) {
  const reduced = useReducedMotion()

  return (
    <h2 className="font-mono text-lg font-semibold tracking-tight">
      {reduced ? (
        name
      ) : (
        <>
          <span className="sr-only">{name}</span>
          <span aria-hidden="true">
            <Text3DFlip
              as="span"
              rotateDirection="top"
              staggerDuration={0.03}
              flipTextClassName="text-primary"
            >
              {name}
            </Text3DFlip>
          </span>
        </>
      )}
    </h2>
  )
}
