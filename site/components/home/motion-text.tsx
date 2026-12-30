"use client"

import { useReducedMotion } from "motion/react"

import { cn } from "@/lib/utils"
import { MorphingText } from "@/components/magicui/morphing-text"
import {
  ScrollVelocityContainer,
  ScrollVelocityRow,
} from "@/components/magicui/scroll-based-velocity"
import { SparklesText } from "@/components/magicui/sparkles-text"
import { TextReveal } from "@/components/magicui/text-reveal"
import { TypingAnimation } from "@/components/magicui/typing-animation"
import { WordRotate } from "@/components/magicui/word-rotate"

// The moving type of the home page. Each one is decoration over a text that
// is also given whole: screen readers read the sentence once, and reduced
// motion shows it still.

/**
 * "One process for" and the three things it holds, one after the other.
 * Source: the first argument on the home page and
 * content/docs/getting-started/engines.mdx ("processes: one").
 */
export function OneProcessHeading({ className }: { className?: string }) {
  const reduceMotion = useReducedMotion()
  const words = ["the window", "your Rust", "the npm libraries"]

  return (
    <div className={className}>
      <h2 className="sr-only">
        One process for the window, your Rust and the npm libraries
      </h2>
      <div
        aria-hidden="true"
        className="flex flex-wrap items-baseline gap-x-3 font-display text-3xl tracking-[-0.03em] md:text-5xl"
      >
        <span>One process for{"\u00a0"}</span>
        {reduceMotion ? (
          <span className="text-orange-600 dark:text-orange-400">
            the window, your Rust and the npm libraries
          </span>
        ) : (
          <WordRotate
            words={words}
            duration={2600}
            className="text-orange-600 dark:text-orange-400"
          />
        )}
      </div>
    </div>
  )
}

/** The three desktop systems, morphing one into the next. */
export function SystemsMorph({ className }: { className?: string }) {
  const reduceMotion = useReducedMotion()
  const systems = ["Linux", "Windows", "macOS"]

  return (
    <div className={cn("w-full", className)}>
      <span className="sr-only">Linux, Windows and macOS</span>
      <div aria-hidden="true">
        {reduceMotion ? (
          <p className="text-center text-4xl font-bold tracking-tight md:text-6xl">
            Linux · Windows · macOS
          </p>
        ) : (
          <MorphingText
            texts={systems}
            className="h-12 text-[2.75rem] md:h-20 md:text-7xl lg:h-24 lg:text-[5.5rem]"
          />
        )}
      </div>
    </div>
  )
}

/**
 * A sentence that lights up word by word as the page scrolls past it.
 * Under reduced motion it is a plain paragraph.
 */
export function RevealSentence({ text }: { text: string }) {
  const reduceMotion = useReducedMotion()

  if (reduceMotion) {
    return (
      <p className="mx-auto max-w-4xl px-6 py-24 text-2xl font-bold tracking-tight md:text-4xl">
        {text}
      </p>
    )
  }

  return (
    <>
      <p className="sr-only">{text}</p>
      <div aria-hidden="true">
        <TextReveal className="h-[160vh]">{text}</TextReveal>
      </div>
    </>
  )
}

/** A heading with sparkles around it; they stay still under reduced motion. */
export function SparklesHeading({
  children,
  className,
}: {
  children: string
  className?: string
}) {
  return (
    <div role="heading" aria-level={2} className={className}>
      <SparklesText
        sparklesCount={8}
        colors={{ first: "#f97316", second: "#f59e0b" }}
        className="text-3xl font-semibold tracking-tight md:text-5xl [&_strong]:font-semibold"
      >
        {children}
      </SparklesText>
    </div>
  )
}

/**
 * Words typed, erased and typed again after a fixed lead. The whole list is
 * given to screen readers; reduced motion shows the first word.
 */
export function TypedWords({
  lead,
  words,
  className,
}: {
  lead: string
  words: string[]
  className?: string
}) {
  const reduceMotion = useReducedMotion()

  return (
    <p className={cn("font-mono text-sm", className)}>
      <span className="sr-only">
        {lead} {words.join(", ")}
      </span>
      <span aria-hidden="true" className="text-muted-foreground">
        {lead}{" "}
      </span>
      <span aria-hidden="true" className="text-foreground">
        {reduceMotion ? (
          words[0]
        ) : (
          <TypingAnimation
            words={words}
            loop
            typeSpeed={55}
            deleteSpeed={30}
            pauseDelay={1400}
            cursorStyle="block"
            className="leading-none tracking-normal"
          />
        )}
      </span>
    </p>
  )
}

/**
 * Two rows of real feature names, moving with the scroll. The first copy of
 * each row is read; the repeats are hidden by the component. Under reduced
 * motion the rows do not move at all.
 */
export function FeatureVelocity({
  rows,
  className,
}: {
  rows: string[][]
  className?: string
}) {
  const reduceMotion = useReducedMotion()

  return (
    <ScrollVelocityContainer
      className={cn(
        "[mask-image:linear-gradient(to_right,transparent,black_10%,black_90%,transparent)]",
        className
      )}
    >
      {rows.map((row, i) => (
        <ScrollVelocityRow
          key={i}
          baseVelocity={reduceMotion ? 0 : 2}
          scrollReactivity={!reduceMotion}
          direction={i % 2 === 0 ? 1 : -1}
          className="py-1"
        >
          {row.map((feature) => (
            <span
              key={feature}
              className="mx-3 inline-flex items-center gap-6 font-mono text-xl font-medium tracking-tight text-muted-foreground md:text-3xl"
            >
              {feature}
              <span aria-hidden="true" className="text-orange-500/70">
                ✦
              </span>
            </span>
          ))}
        </ScrollVelocityRow>
      ))}
    </ScrollVelocityContainer>
  )
}
