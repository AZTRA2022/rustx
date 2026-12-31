import * as React from "react"
import Link from "next/link"
import { notFound } from "next/navigation"
import { mdxComponents } from "@/mdx-components"
import { IconArrowLeft, IconArrowRight } from "@tabler/icons-react"
import { findNeighbour } from "fumadocs-core/page-tree"

import { withVersion } from "@/lib/rustx-version"
import { source } from "@/lib/source"
import { absoluteUrl } from "@/lib/utils"
import { Comments } from "@/components/comments"
import { DocsCopyPage } from "@/components/docs-copy-page"
import { DocsPageLinks } from "@/components/docs-page-links"
import { DocsTableOfContents, DocsTocScroll } from "@/components/docs-toc"
import { PageFeedback } from "@/components/page-feedback"
import { JsonLd } from "@/components/json-ld"
import { docsPageData } from "@/lib/structured-data"

export const revalidate = false
export const dynamic = "force-static"
export const dynamicParams = false

export function generateStaticParams() {
  return source.generateParams()
}

export async function generateMetadata(props: {
  params: Promise<{ slug?: string[] }>
}) {
  const params = await props.params
  const page = source.getPage(params.slug)

  if (!page) {
    notFound()
  }

  const doc = page.data

  return {
    title: doc.title,
    description: doc.description,
    alternates: { canonical: page.url },
    openGraph: {
      title: doc.title,
      description: doc.description,
      type: "article",
      url: absoluteUrl(page.url),
      images: [
        {
          url: `/og?title=${encodeURIComponent(
            doc.title ?? ""
          )}&description=${encodeURIComponent(doc.description ?? "")}`,
        },
      ],
    },
  }
}

export default async function Page(props: {
  params: Promise<{ slug?: string[] }>
}) {
  const params = await props.params
  const page = source.getPage(params.slug)

  if (!page) {
    notFound()
  }

  const doc = page.data
  const MDX = doc.body
  const neighbours = findNeighbour(source.pageTree, page.url)
  // The Markdown a reader copies says the version, not the token.
  const raw = withVersion(await page.data.getText("raw"))
  // The page's file under content/docs, `index.mdx` pages included.
  const filePath = page.path
  const slugPath = page.slugs.join("/") || "index"
  // The section bar's trail: the folders the page is in, by their names.
  const crumbs = page.slugs
    .slice(0, -1)
    .map((slug) => slug.replace(/-/g, " "))

  return (
    <div
      data-slot="docs"
      className="flex scroll-mt-24 items-stretch text-[1.05rem] sm:text-[15px] xl:w-full xl:bg-[linear-gradient(to_left,transparent_calc(var(--sidebar-width)-1px),var(--border)_calc(var(--sidebar-width)-1px),var(--border)_var(--sidebar-width),transparent_var(--sidebar-width))]"
    >
      <JsonLd
        data={docsPageData({
          url: page.url,
          title: doc.title,
          description: doc.description,
        })}
      />
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="h-(--top-spacing) shrink-0" />
        {/* The section bar: where the page sits, and the way out of it. */}
        <div className="sticky top-(--header-height) z-20 flex h-11 items-center justify-between gap-4 border-b border-border bg-background/95 px-5 md:px-10">
          <p className="hud-label truncate text-muted-foreground">
            <span className="text-faint">Docs</span>
            {crumbs.map((crumb) => (
              <React.Fragment key={crumb}>
                <span className="mx-2 text-faint">/</span>
                {crumb}
              </React.Fragment>
            ))}
          </p>
          <div className="docs-nav flex shrink-0 items-center gap-2">
            <div className="hidden sm:block">
              <DocsCopyPage page={raw} url={absoluteUrl(page.url)} />
            </div>
            {neighbours.previous && (
              <Link
                href={neighbours.previous.url}
                className="invert-block flex size-7 items-center justify-center border border-border text-muted-foreground [&_svg]:size-3.5"
              >
                <IconArrowLeft />
                <span className="sr-only">Previous</span>
              </Link>
            )}
            {neighbours.next && (
              <Link
                href={neighbours.next.url}
                className="invert-block flex size-7 items-center justify-center border border-border text-muted-foreground [&_svg]:size-3.5"
              >
                <span className="sr-only">Next</span>
                <IconArrowRight />
              </Link>
            )}
          </div>
        </div>
        <div className="mx-auto flex w-full max-w-170 min-w-0 flex-1 flex-col gap-8 px-5 pb-12 text-foreground md:px-10">
          <div className="flex flex-col gap-4 pt-12">
            <h1 className="scroll-m-24 font-display text-4xl leading-[1.04] tracking-[-0.035em] text-balance md:text-5xl">
              {doc.title}
            </h1>
            {doc.description && (
              <p className="max-w-2xl text-lg leading-relaxed text-muted-foreground sm:text-balance">
                {doc.description}
              </p>
            )}
          </div>
          <div className="typeset w-full flex-1 pb-16 *:data-[slot=alert]:first:mt-0 sm:pb-0">
            <MDX components={mdxComponents} />
          </div>
          <nav className="grid gap-px border border-border bg-border sm:grid-cols-2">
            {neighbours.previous ? (
              <Link
                href={neighbours.previous.url}
                className="group flex flex-col gap-2 bg-background px-5 py-4 hover:bg-invert hover:text-invert-foreground"
              >
                <span className="hud-label flex items-center gap-1.5 text-faint group-hover:text-invert-foreground/60 [&_svg]:size-3">
                  <IconArrowLeft /> Previous
                </span>
                <span className="font-display text-lg tracking-[-0.02em]">
                  {neighbours.previous.name}
                </span>
              </Link>
            ) : (
              <div className="hidden bg-background sm:block" />
            )}
            {neighbours.next ? (
              <Link
                href={neighbours.next.url}
                className="group flex flex-col items-end gap-2 bg-background px-5 py-4 text-right hover:bg-invert hover:text-invert-foreground"
              >
                <span className="hud-label flex items-center gap-1.5 text-faint group-hover:text-invert-foreground/60 [&_svg]:size-3">
                  Next <IconArrowRight />
                </span>
                <span className="font-display text-lg tracking-[-0.02em]">
                  {neighbours.next.name}
                </span>
              </Link>
            ) : (
              <div className="hidden bg-background sm:block" />
            )}
          </nav>
          <PageFeedback
            title={doc.title ?? slugPath}
            url={absoluteUrl(page.url)}
            path={filePath}
          />
          <Comments
            term={`docs/${slugPath}`}
            collapsible="Discuss this page"
          />
        </div>
      </div>
      <div className="sticky top-(--header-height) z-30 ml-auto hidden h-[calc(100svh-var(--header-height))] w-(--sidebar-width) flex-col gap-4 overflow-hidden overscroll-none pt-8 pb-8 xl:flex">
        <div className="h-(--top-spacing) shrink-0" />
        {doc.toc?.length ? (
          <DocsTocScroll className="flex scroll-fade scrollbar-none flex-col gap-8 overflow-y-auto px-6">
            <DocsTableOfContents toc={doc.toc} />
          </DocsTocScroll>
        ) : null}
        <div className="hidden flex-1 flex-col gap-6 pt-2 xl:flex">
          <DocsPageLinks page={raw} url={absoluteUrl(page.url)} />
        </div>
      </div>
    </div>
  )
}
