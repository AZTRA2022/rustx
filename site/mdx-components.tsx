import * as React from "react"
import Link from "next/link"

import { cn } from "@/lib/utils"
import { Brand } from "@/components/brand"
import { Callout } from "@/components/callout"
import { CodeBlockCommand } from "@/components/code-block-command"
import { CodeTabs } from "@/components/code-tabs"
import { CopyButton } from "@/components/copy-button"
import { FileIcon, FileName, fileExtension } from "@/components/file-icon"
import {
  Accordion,
  AccordionContent,
  AccordionItem,
  AccordionTrigger,
} from "@/components/ui/accordion"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { MagicCard } from "@/components/magicui/magic-card"
import { TweetCard } from "@/components/magicui/tweet-card"
import { BeamFlow, ClientTweetCard, Mermaid } from "@/components/mdx-lazy"
import { CodeComparison, FileTree, Highlight } from "@/components/mdx-magic"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"

function getNodeText(node: React.ReactNode): string {
  if (typeof node === "string" || typeof node === "number") {
    return String(node)
  }

  if (Array.isArray(node)) {
    return node.map((child) => getNodeText(child)).join("")
  }

  if (React.isValidElement<{ children?: React.ReactNode }>(node)) {
    return getNodeText(node.props.children)
  }

  return ""
}

function getHeadingId(children: React.ReactNode) {
  const id = getNodeText(children)
    .trim()
    .replace(/\s+/g, "-")
    .replace(/['’]/g, "")
    .replace(/[?.,:;!«»"]/g, "")
    .toLowerCase()

  return id || undefined
}

function HeadingAnchor({
  id,
  children,
}: {
  id?: string
  children: React.ReactNode
}) {
  if (!id) {
    return children
  }

  return (
    <a className="group no-underline" href={`#${id}`}>
      <span className="underline-offset-4 group-hover:underline">
        {children}
      </span>
      <span
        aria-hidden="true"
        className="ml-2 text-muted-foreground opacity-0 group-hover:opacity-100"
      >
        #
      </span>
    </a>
  )
}

function heading(Tag: "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
  return function Heading({
    children,
    id,
    ...props
  }: React.ComponentProps<"h1">) {
    const headingId = id ?? getHeadingId(children)

    return (
      <Tag id={headingId} {...props}>
        <HeadingAnchor id={headingId}>{children}</HeadingAnchor>
      </Tag>
    )
  }
}

export const mdxComponents = {
  h1: heading("h1"),
  h2: heading("h2"),
  h3: heading("h3"),
  h4: heading("h4"),
  h5: heading("h5"),
  h6: heading("h6"),
  // A Markdown image is imported at build time (fumadocs' remark-image): its
  // `src` arrives as `{ src, width, height }`, not as a string.
  img: ({
    src,
    width,
    height,
    className,
    ...props
  }: Omit<React.ComponentProps<"img">, "src"> & {
    src?: string | { src: string; width?: number; height?: number }
  }) => {
    const picture = typeof src === "object" && src ? src : undefined
    return (
      // eslint-disable-next-line @next/next/no-img-element
      <img
        src={picture ? picture.src : (src as string | undefined)}
        width={width ?? picture?.width}
        height={height ?? picture?.height}
        loading="lazy"
        decoding="async"
        className={cn("h-auto max-w-full rounded-md border", className)}
        {...props}
      />
    )
  },
  table: (props: React.ComponentProps<"table">) => (
    <div className="typeset-scroll scroll-fade-x scrollbar-none *:[table]:w-full">
      <table {...props} />
    </div>
  ),
  pre: ({ className, children, ...props }: React.ComponentProps<"pre">) => (
    <pre
      data-not-typeset
      className={cn(
        "no-scrollbar min-w-0 overflow-x-auto overflow-y-auto overscroll-x-contain overscroll-y-auto px-4 py-3.5 outline-none has-data-highlighted-line:px-0 has-data-line-numbers:px-0 has-data-[slot=tabs]:p-0",
        className
      )}
      {...props}
    >
      {children}
    </pre>
  ),
  figcaption: ({
    className,
    children,
    ...props
  }: React.ComponentProps<"figcaption">) => {
    // The title's own extension first (`app/page.rsx` is written in a
    // `rust` block), the block's language otherwise.
    const title = typeof children === "string" ? children : ""
    const language =
      "data-language" in props && typeof props["data-language"] === "string"
        ? props["data-language"]
        : ""
    const iconExtension =
      title && fileExtension(title) ? (
        <FileIcon name={title} />
      ) : language ? (
        <FileIcon name={language} />
      ) : null

    return (
      <figcaption
        className={cn(
          "flex items-center gap-2 text-code-foreground [&_svg]:size-4",
          className
        )}
        {...props}
      >
        {iconExtension}
        {children}
      </figcaption>
    )
  },
  code: ({
    className,
    __raw__,
    __src__,
    __npm__,
    __yarn__,
    __pnpm__,
    __bun__,
    ...props
  }: React.ComponentProps<"code"> & {
    __raw__?: string
    __src__?: string
    __npm__?: string
    __yarn__?: string
    __pnpm__?: string
    __bun__?: string
  }) => {
    // Du code dans une phrase.
    if (typeof props.children === "string") {
      // A file name (`app/page.rsx`, `Cargo.toml`) carries its mark.
      if (fileExtension(props.children)) {
        return (
          <code className={className} {...props}>
            <FileName>{props.children}</FileName>
          </code>
        )
      }
      return <code className={className} {...props} />
    }

    // Une commande npm : les quatre gestionnaires, en onglets.
    if (__npm__ && __yarn__ && __pnpm__ && __bun__) {
      return (
        <CodeBlockCommand
          __npm__={__npm__}
          __yarn__={__yarn__}
          __pnpm__={__pnpm__}
          __bun__={__bun__}
        />
      )
    }

    return (
      <>
        {__raw__ && <CopyButton value={__raw__} src={__src__} />}
        <code {...props} />
      </>
    )
  },
  Step: (props: React.ComponentProps<"h3">) => <h3 {...props} />,
  Steps: ({ className, ...props }: React.ComponentProps<"div">) => (
    <div
      className={cn(
        "steps mb-12 [counter-reset:step] md:ml-4 md:border-l md:pl-8 [&>h3]:step",
        className
      )}
      {...props}
    />
  ),
  Tabs: ({ className, ...props }: React.ComponentProps<typeof Tabs>) => (
    <Tabs className={cn("relative mt-6 w-full", className)} {...props} />
  ),
  TabsList: ({
    className,
    ...props
  }: React.ComponentProps<typeof TabsList>) => (
    <TabsList
      className={cn(
        "justify-start gap-4 rounded-none bg-transparent px-0",
        className
      )}
      {...props}
    />
  ),
  TabsTrigger: ({
    className,
    ...props
  }: React.ComponentProps<typeof TabsTrigger>) => (
    <TabsTrigger
      className={cn(
        "not-typeset rounded-none border-0 border-b-2 border-transparent bg-transparent px-0 pb-3 text-base text-muted-foreground hover:text-primary data-[state=active]:border-primary data-[state=active]:bg-transparent data-[state=active]:text-foreground data-[state=active]:shadow-none! dark:data-[state=active]:border-primary dark:data-[state=active]:bg-transparent",
        className
      )}
      {...props}
    />
  ),
  TabsContent: ({
    className,
    ...props
  }: React.ComponentProps<typeof TabsContent>) => (
    <TabsContent
      className={cn(
        "relative *:[figure]:first:mt-0 [&>.steps]:mt-6",
        className
      )}
      {...props}
    />
  ),
  Tab: (props: React.ComponentProps<"div">) => <div {...props} />,
  Button: ({ className, ...props }: React.ComponentProps<typeof Button>) => (
    <Button className={cn("not-typeset", className)} {...props} />
  ),
  Brand,
  Callout,
  Mermaid,
  BeamFlow,
  Accordion: ({
    className,
    ...props
  }: React.ComponentProps<typeof Accordion>) => (
    <Accordion className={cn("not-typeset", className)} {...props} />
  ),
  AccordionContent,
  AccordionItem,
  AccordionTrigger,
  Alert,
  AlertTitle,
  AlertDescription,
  CodeTabs,
  Link,
  // A link as a card; Magic UI's MagicCard draws the glow under the pointer.
  LinkedCard: ({
    className,
    children,
    ...props
  }: React.ComponentProps<typeof Link>) => (
    <Link
      data-not-typeset
      className={cn("block w-full rounded-2xl", className)}
      {...props}
    >
      <MagicCard
        className="h-full rounded-2xl"
        gradientColor="color-mix(in oklab, var(--color-foreground) 8%, transparent)"
      >
        <div className="flex w-full flex-col items-center p-6 text-surface-foreground sm:p-10">
          {children}
        </div>
      </MagicCard>
    </Link>
  ),
  Kbd,
  Highlight,
  FileTree,
  CodeComparison,
  // A post on X, by id (Magic UI's Tweet Card). Fetched at build time on
  // the server; `client` fetches it in the browser instead.
  Tweet: ({
    id,
    client,
    className,
  }: {
    id: string
    client?: boolean
    className?: string
  }) =>
    client ? (
      <ClientTweetCard
        id={id}
        className={cn("not-typeset mx-auto my-6", className)}
      />
    ) : (
      <TweetCard
        id={id}
        className={cn("not-typeset mx-auto my-6", className)}
      />
    ),
}
