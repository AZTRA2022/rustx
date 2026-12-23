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
import { MagicCard } from "@/components/magicui/magic-card"
import { PageFeedback } from "@/components/page-feedback"
import { Button } from "@/components/ui/button"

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

  return (
    <div
      data-slot="docs"
      className="flex scroll-mt-24 items-stretch pb-8 text-[1.05rem] sm:text-[15px] xl:w-full"
    >
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="h-(--top-spacing) shrink-0" />
        <div className="mx-auto flex w-full max-w-160 min-w-0 flex-1 flex-col gap-6 px-4 py-6 text-foreground md:px-0 lg:py-8">
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between md:items-start">
              <h1 className="scroll-m-24 text-3xl font-semibold tracking-tight">
                {doc.title}
              </h1>
              <div className="docs-nav flex items-center gap-2">
                <div className="hidden sm:block">
                  <DocsCopyPage page={raw} url={absoluteUrl(page.url)} />
                </div>
                <div className="ml-auto flex gap-2">
                  {neighbours.previous && (
                    <Button
                      variant="secondary"
                      size="icon"
                      className="extend-touch-target size-8 shadow-none md:size-7"
                      asChild
                    >
                      <Link href={neighbours.previous.url}>
                        <IconArrowLeft />
                        <span className="sr-only">Previous</span>
                      </Link>
                    </Button>
                  )}
                  {neighbours.next && (
                    <Button
                      variant="secondary"
                      size="icon"
                      className="extend-touch-target size-8 shadow-none md:size-7"
                      asChild
                    >
                      <Link href={neighbours.next.url}>
                        <span className="sr-only">Next</span>
                        <IconArrowRight />
                      </Link>
                    </Button>
                  )}
                </div>
              </div>
            </div>
            {doc.description && (
              <p className="text-[1.05rem] text-muted-foreground sm:text-base sm:text-balance md:max-w-[80%]">
                {doc.description}
              </p>
            )}
          </div>
          <div className="typeset w-full flex-1 pb-16 *:data-[slot=alert]:first:mt-0 sm:pb-0">
            <MDX components={mdxComponents} />
          </div>
          <div className="hidden h-16 w-full items-center gap-2 px-4 sm:flex sm:px-0">
            {neighbours.previous && (
              <MagicCard
                className="rounded-lg"
                gradientColor="var(--color-muted)"
                gradientSize={120}
              >
                <Link
                  href={neighbours.previous.url}
                  className="inline-flex h-8 items-center gap-1.5 rounded-[inherit] px-3 text-sm font-medium whitespace-nowrap outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset [&_svg]:size-4 [&_svg]:shrink-0"
                >
                  <IconArrowLeft /> {neighbours.previous.name}
                </Link>
              </MagicCard>
            )}
            {neighbours.next && (
              <MagicCard
                className="ml-auto rounded-lg"
                gradientColor="var(--color-muted)"
                gradientSize={120}
              >
                <Link
                  href={neighbours.next.url}
                  className="inline-flex h-8 items-center gap-1.5 rounded-[inherit] px-3 text-sm font-medium whitespace-nowrap outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset [&_svg]:size-4 [&_svg]:shrink-0"
                >
                  {neighbours.next.name} <IconArrowRight />
                </Link>
              </MagicCard>
            )}
          </div>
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
      <div className="sticky top-[calc(var(--header-height)+1px)] z-30 ml-auto hidden h-[90svh] w-(--sidebar-width) flex-col gap-4 overflow-hidden overscroll-none pb-8 xl:flex">
        <div className="h-(--top-spacing) shrink-0" />
        {doc.toc?.length ? (
          <DocsTocScroll className="flex scroll-fade scrollbar-none flex-col gap-8 overflow-y-auto px-8">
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
