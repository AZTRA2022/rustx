"use client"

import { useEffect, useRef, useState } from "react"
import dynamic from "next/dynamic"
import Image, { type StaticImageData } from "next/image"

import { Lens } from "@/components/magicui/lens"
import { cn } from "@/lib/utils"

const PixelImage = dynamic(
  () => import("@/components/magicui/pixel-image").then((m) => m.PixelImage),
  { ssr: false }
)

/** How long the pixel reveal runs before the real image takes over. */
const REVEAL_MS = 2100

type Phase = "idle" | "armed" | "pixel" | "done"

/**
 * A screenshot that assembles from pixels the first time it scrolls into
 * view, then can be zoomed with a lens under the pointer. A screenshot
 * already on screen at load, or any screenshot with reduced motion, shows at
 * once. The real image is always in the markup, with its alt text; the pixel
 * layer is decorative.
 */
export function RevealedShot({
  image,
  alt,
}: {
  image: StaticImageData
  alt: string
}) {
  const ref = useRef<HTMLDivElement>(null)
  const [phase, setPhase] = useState<Phase>("idle")

  useEffect(() => {
    const el = ref.current
    if (!el) return
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return
    if (el.getBoundingClientRect().top < window.innerHeight) return

    setPhase("armed")
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry?.isIntersecting) {
          setPhase("pixel")
          observer.disconnect()
        }
      },
      { rootMargin: "0px 0px -15% 0px" }
    )
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  useEffect(() => {
    if (phase !== "pixel") return
    const timeout = setTimeout(() => setPhase("done"), REVEAL_MS)
    return () => clearTimeout(timeout)
  }, [phase])

  const hidden = phase === "armed" || phase === "pixel"

  return (
    <div ref={ref} className="relative min-w-0">
      <Lens
        zoomFactor={2}
        lensSize={160}
        ariaLabel={`${alt} screenshot, zoom under the pointer`}
      >
        <Image
          alt={alt}
          src={image}
          sizes="(min-width: 1024px) 600px, 100vw"
          className={cn(
            "h-auto w-full rounded-lg border border-border transition-opacity duration-300",
            hidden && "opacity-0"
          )}
        />
      </Lens>
      {phase === "pixel" ? (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 overflow-hidden rounded-lg [&_img]:size-full [&_img]:rounded-none! [&_img]:object-cover [&>div]:size-full!"
        >
          <PixelImage
            src={image.src}
            grid="8x8"
            pixelFadeInDuration={900}
            maxAnimationDelay={900}
            colorRevealDelay={1100}
          />
        </div>
      ) : null}
    </div>
  )
}
