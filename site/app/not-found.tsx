import type { Metadata } from "next"
import Link from "next/link"

import {
  GlyphBackdrop,
  NotFoundArt,
  ParticlesBackdrop,
} from "@/components/not-found/not-found-effects"
import { Button } from "@/components/ui/button"

export const metadata: Metadata = {
  title: "Page not found",
  description: "There is no page at this address.",
}

/**
 * The 404 screen, for notFound() and for every address the app does not
 * route. It renders inside the root layout, so the site's header and
 * footer stay around it.
 */
export default function NotFound() {
  return (
    <div className="flex flex-1 flex-col">
      <section className="relative isolate overflow-hidden px-4 py-12 sm:px-6 md:py-20">
        <GlyphBackdrop />
        <div className="mx-auto grid w-full max-w-5xl items-center gap-8 md:grid-cols-2 md:gap-12">
          <NotFoundArt />
          <div className="flex flex-col gap-3 text-center md:text-left">
            <p className="font-mono text-sm text-muted-foreground">404</p>
            <h1 className="text-3xl font-semibold tracking-tight text-balance text-primary xl:text-5xl xl:tracking-tighter">
              Page not found
            </h1>
            <p className="text-base text-balance sm:text-lg">
              There is no page at this address.
            </p>
          </div>
        </div>
      </section>

      <section className="relative isolate overflow-hidden border-t border-grid px-4 py-10 sm:px-6 md:py-14">
        <ParticlesBackdrop />
        <nav
          aria-label="Ways out"
          className="mx-auto flex w-full max-w-5xl flex-wrap items-center justify-center gap-3"
        >
          <Button asChild>
            <Link href="/">Back home</Link>
          </Button>
          <Button asChild variant="outline">
            <Link href="/docs">Read the docs</Link>
          </Button>
        </nav>
      </section>
    </div>
  )
}
