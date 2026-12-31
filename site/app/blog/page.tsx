import type { Metadata } from "next"
import Link from "next/link"
import { Rss } from "lucide-react"

import { formatDate, getPosts } from "@/lib/blog"
import { BlurFade } from "@/components/magicui/blur-fade"
import { HeaderMeteors } from "@/components/blog/header-meteors"
import { KineticText } from "@/components/magicui/kinetic-text"
import { MagicCard } from "@/components/magicui/magic-card"
import { StripedPattern } from "@/components/magicui/striped-pattern"
import {
  PageHeader,
  PageHeaderDescription,
  PageHeaderHeading,
} from "@/components/page-header"

export const metadata: Metadata = {
  title: "Blog",
  description: "Posts about the rustx releases and the work behind them.",
  alternates: {
    canonical: "/blog",
    types: {
      "application/rss+xml": [{ url: "/blog/feed.xml", title: "rustx blog" }],
      "application/atom+xml": [{ url: "/blog/atom.xml", title: "rustx blog" }],
    },
  },
}

/** MagicCard colours from the theme tokens, so light and dark both hold. */
const CARD = {
  gradientFrom: "var(--color-primary)",
  gradientTo: "var(--color-muted-foreground)",
  gradientColor: "var(--color-accent)",
  gradientOpacity: 0.5,
} as const

/** With reduced motion, BlurFade shows its content at rest at once. */
const STILL =
  "motion-reduce:opacity-100! motion-reduce:transform-none! motion-reduce:filter-none!"

export default function BlogPage() {
  const posts = getPosts()

  return (
    <div className="flex flex-1 flex-col">
      <PageHeader className="relative isolate overflow-hidden">
        <HeaderMeteors />
        <PageHeaderHeading>
          <KineticText
            as="span"
            text="Blog"
            className="justify-center motion-reduce:**:transition-none"
          />
        </PageHeaderHeading>
        <PageHeaderDescription>
          What was done in each release, and why. The short list of changes is
          in the{" "}
          <Link href="/changelog" className="underline underline-offset-4">
            changelog
          </Link>
          .
        </PageHeaderDescription>
        <p className="mt-2 text-sm text-muted-foreground">
          <a
            href="/blog/feed.xml"
            className="inline-flex items-center gap-1.5 underline-offset-4 hover:text-foreground hover:underline"
          >
            <Rss className="size-4" aria-hidden="true" />
            RSS feed
          </a>
          <span aria-hidden="true"> · </span>
          <a
            href="/blog/atom.xml"
            className="underline-offset-4 hover:text-foreground hover:underline"
          >
            Atom
          </a>
        </p>
      </PageHeader>

      <section className="relative isolate border-t border-grid px-4 pt-6 pb-16 sm:px-6 lg:pt-8">
        <StripedPattern
          width={12}
          height={12}
          className="-z-10 text-foreground/10 [mask-image:linear-gradient(to_bottom,black,transparent_80%)]"
        />
        <div className="mx-auto flex w-full max-w-4xl flex-col gap-4">
          {posts.map((post, index) => (
            <BlurFade
              key={post.slug}
              inView
              delay={Math.min(index, 3) * 0.05}
              className={STILL}
            >
              <MagicCard {...CARD} className="rounded-xl">
                <article className="flex flex-col gap-2 p-6 lg:p-8">
                  <p className="font-mono text-xs text-muted-foreground">
                    <time dateTime={post.date}>{formatDate(post.date)}</time>
                  </p>
                  <h2 className="text-lg font-semibold tracking-tight">
                    <Link
                      href={`/blog/${post.slug}`}
                      className="underline-offset-4 hover:underline"
                    >
                      {post.title}
                    </Link>
                  </h2>
                  {post.description ? (
                    <p className="max-w-3xl text-sm leading-relaxed text-muted-foreground">
                      {post.description}
                    </p>
                  ) : null}
                </article>
              </MagicCard>
            </BlurFade>
          ))}
        </div>
      </section>
    </div>
  )
}
