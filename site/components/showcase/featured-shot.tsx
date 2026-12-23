import type { StaticImageData } from "next/image"

import { Backlight } from "@/components/magicui/backlight"
import { Safari } from "@/components/magicui/safari"

/**
 * The featured application's screenshot in a browser frame, with a glow of
 * its own colours behind it. The frame shows no address: the data holds no
 * URL for the application, and none is invented.
 */
export function FeaturedShot({
  image,
  alt,
}: {
  image: StaticImageData
  alt: string
}) {
  return (
    <Backlight blur={12} className="min-w-0">
      <div role="img" aria-label={alt}>
        <Safari imageSrc={image.src} className="drop-shadow-sm" />
      </div>
    </Backlight>
  )
}
