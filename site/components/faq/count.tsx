import { NumberTicker } from "@/components/magicui/number-ticker"

/**
 * A number from the page's data that counts up when it scrolls into view.
 * Screen readers get the number once; with reduced motion it is shown at
 * rest.
 */
export function Count({ value }: { value: number }) {
  return (
    <>
      <span className="sr-only">{value}</span>
      <span aria-hidden="true" className="motion-reduce:hidden">
        <NumberTicker value={value} className="tracking-normal text-inherit dark:text-inherit" />
      </span>
      <span aria-hidden="true" className="hidden tabular-nums motion-reduce:inline">
        {value}
      </span>
    </>
  )
}
