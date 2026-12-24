"use client"

import { useCallback, useEffect, useRef } from "react"

import { cn } from "@/lib/utils"
import { useActive } from "@/components/magicui/in-view"

const morphTime = 1.5
// Each word rests, sharp, between two morphs. The morph blurs and filters
// large type every frame; at rest nothing is drawn (see the loop below).
const cooldownTime = 2

const useMorphingText = (texts: string[], active: boolean) => {
  const textIndexRef = useRef(0)
  const morphRef = useRef(0)
  const cooldownRef = useRef(0)
  const timeRef = useRef(new Date())

  const text1Ref = useRef<HTMLSpanElement>(null)
  const text2Ref = useRef<HTMLSpanElement>(null)

  const setStyles = useCallback(
    (fraction: number) => {
      const [current1, current2] = [text1Ref.current, text2Ref.current]
      if (!current1 || !current2) return

      current2.style.filter = `blur(${Math.min(8 / fraction - 8, 100)}px)`
      current2.style.opacity = `${Math.pow(fraction, 0.4) * 100}%`

      const invertedFraction = 1 - fraction
      current1.style.filter = `blur(${Math.min(
        8 / invertedFraction - 8,
        100
      )}px)`
      current1.style.opacity = `${Math.pow(invertedFraction, 0.4) * 100}%`

      current1.textContent = texts[textIndexRef.current % texts.length]
      current2.textContent = texts[(textIndexRef.current + 1) % texts.length]
    },
    [texts]
  )

  const doMorph = useCallback(() => {
    morphRef.current -= cooldownRef.current
    cooldownRef.current = 0

    let fraction = morphRef.current / morphTime

    if (fraction > 1) {
      cooldownRef.current = cooldownTime
      fraction = 1
    }

    setStyles(fraction)

    if (fraction === 1) {
      textIndexRef.current++
    }
  }, [setStyles])

  const doCooldown = useCallback(() => {
    morphRef.current = 0
    const [current1, current2] = [text1Ref.current, text2Ref.current]
    if (current1 && current2) {
      current2.style.filter = "none"
      current2.style.opacity = "100%"
      current1.style.filter = "none"
      current1.style.opacity = "0%"
    }
  }, [])

  useEffect(() => {
    // Frames only while the words can be seen, and only while they morph:
    // the rest between two words is one timer, not a frame loop.
    if (!active) return
    let animationFrameId = 0
    let timer: ReturnType<typeof setTimeout> | undefined
    let resting = false
    timeRef.current = new Date()

    const animate = () => {
      const newTime = new Date()
      const dt = (newTime.getTime() - timeRef.current.getTime()) / 1000
      timeRef.current = newTime

      cooldownRef.current -= dt

      if (cooldownRef.current <= 0) {
        resting = false
        doMorph()
        animationFrameId = requestAnimationFrame(animate)
      } else {
        if (!resting) {
          doCooldown()
          resting = true
        }
        timer = setTimeout(animate, cooldownRef.current * 1000)
      }
    }

    animate()
    return () => {
      cancelAnimationFrame(animationFrameId)
      clearTimeout(timer)
    }
  }, [doMorph, doCooldown, active])

  return { text1Ref, text2Ref }
}

interface MorphingTextProps {
  /** Additional classes for the container. */
  className?: string
  /** Array of texts to morph between. */
  texts: string[]
}

const Texts: React.FC<Pick<MorphingTextProps, "texts"> & { active: boolean }> = ({
  texts,
  active,
}) => {
  const { text1Ref, text2Ref } = useMorphingText(texts, active)
  return (
    <>
      <span
        className="absolute inset-x-0 top-0 m-auto inline-block w-full"
        ref={text1Ref}
      />
      <span
        className="absolute inset-x-0 top-0 m-auto inline-block w-full"
        ref={text2Ref}
      />
    </>
  )
}

const SvgFilters: React.FC = () => (
  <svg
    id="filters"
    className="fixed h-0 w-0"
    preserveAspectRatio="xMidYMid slice"
  >
    <defs>
      <filter id="threshold">
        <feColorMatrix
          in="SourceGraphic"
          type="matrix"
          values="1 0 0 0 0
                  0 1 0 0 0
                  0 0 1 0 0
                  0 0 0 255 -140"
        />
      </filter>
    </defs>
  </svg>
)

export const MorphingText: React.FC<MorphingTextProps> = ({
  texts,
  className,
}) => {
  const ref = useRef<HTMLDivElement>(null)
  const active = useActive(ref, "100px")
  return (
  <div
    ref={ref}
    className={cn(
      "relative mx-auto h-16 w-full max-w-3xl text-center font-sans text-[40pt] leading-none font-bold filter-[url(#threshold)_blur(0.6px)] md:h-24 lg:text-[6rem]",
      className
    )}
  >
    <Texts texts={texts} active={active} />
    <SvgFilters />
  </div>
  )
}
