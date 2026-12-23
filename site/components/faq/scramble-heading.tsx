import { HyperText } from "@/components/magicui/hyper-text"

/**
 * Heading text that unscrambles once on load and again on hover. The real
 * text is what screen readers get; with reduced motion it is shown at rest.
 */
export function ScrambleHeading({ text }: { text: string }) {
  return (
    <>
      <span className="sr-only">{text}</span>
      <span aria-hidden="true" className="motion-reduce:hidden">
        <HyperText
          as="span"
          delay={150}
          className="py-0 text-[length:inherit] leading-[inherit] font-[inherit]"
        >
          {text}
        </HyperText>
      </span>
      <span aria-hidden="true" className="hidden motion-reduce:inline">
        {text}
      </span>
    </>
  )
}
