"use client"

import * as React from "react"
import { Command as CommandPrimitive } from "cmdk"
import { useRouter } from "next/navigation"
import { useTheme } from "next-themes"
import { Dialog as DialogPrimitive } from "radix-ui"

import { getPagesFromFolder, type PageTreePage } from "@/lib/page-tree"
import { type source } from "@/lib/source"
import { cn } from "@/lib/utils"
import { NoiseTexture } from "@/components/magicui/noise-texture"
import { RippleButton } from "@/components/magicui/ripple-button"
import { ShineBorder } from "@/components/magicui/shine-border"
import { buttonVariants } from "@/components/ui/button"
import {
  CommandEmpty,
  CommandGroup,
  CommandItem,
  CommandList,
  CommandSeparator,
} from "@/components/ui/command"
import { Dialog, DialogOverlay, DialogPortal } from "@/components/ui/dialog"
import { Kbd, KbdGroup } from "@/components/ui/kbd"
import {
  ArrowDown,
  ArrowUp,
  Box,
  ChevronRight,
  CircleDashed,
  CornerDownLeft,
  FileText,
  Hexagon,
  LoaderCircle,
  MessageCircleDashed,
  Monitor,
  MoonStar,
  Search,
  SearchX,
  SquareDashed,
  SunDim,
  TriangleDashed,
} from "lucide-react"

/**
 * ⌘K.
 *
 * shadcn also puts its blocks, colors and themes there; here there is
 * only one set of documentation and three pages, so the menu searches them and
 * switches the theme.
 */
export function CommandMenu({
  tree,
  navItems,
  className,
}: {
  tree: typeof source.pageTree
  navItems: { href: string; label: string }[]
  className?: string
}) {
  const router = useRouter()
  const { setTheme } = useTheme()
  const [open, setOpen] = React.useState(false)
  // The page being opened: the dialog stays up, with a spinner, until the
  // route transition is done, then closes.
  const [opening, setOpening] = React.useState<string | null>(null)
  const [pending, startTransition] = React.useTransition()

  React.useEffect(() => {
    const down = (event: KeyboardEvent) => {
      if (event.key === "k" && (event.metaKey || event.ctrlKey)) {
        event.preventDefault()
        setOpen((open) => !open)
      }
    }

    document.addEventListener("keydown", down)
    return () => document.removeEventListener("keydown", down)
  }, [])

  React.useEffect(() => {
    if (opening !== null && !pending) {
      setOpen(false)
      setOpening(null)
    }
  }, [opening, pending])

  const run = React.useCallback((command: () => void) => {
    setOpen(false)
    command()
  }, [])

  const navigate = React.useCallback(
    (href: string) => {
      setOpening(href)
      startTransition(() => router.push(href))
    },
    [router]
  )

  const groups = React.useMemo(() => {
    const groups: { name: string; pages: PageTreePage[] }[] = []

    for (const item of tree.children) {
      if (item.type === "folder") {
        groups.push({
          name: item.name?.toString() ?? "Documentation",
          pages: getPagesFromFolder(item),
        })
      } else if (item.type === "page") {
        // Pages at the top share one group, so its key stays unique.
        const top = groups.find((group) => group.name === "Documentation")
        if (top) top.pages.push(item)
        else groups.push({ name: "Documentation", pages: [item] })
      }
    }

    return groups
  }, [tree])

  return (
    <>
      {/* Magic UI's RippleButton: a click (or Enter) ripples from where it
          landed; with reduced motion the ripple does not play. */}
      <RippleButton
        type="button"
        rippleColor="var(--muted-foreground)"
        className={cn(
          buttonVariants({ variant: "secondary" }),
          "h-8 w-full justify-start rounded-md border-0 bg-surface px-2.5 py-0 text-sm font-normal text-muted-foreground shadow-none md:w-56 lg:w-64 [&>div]:flex [&>div]:w-full [&>div]:min-w-0 [&>div]:items-center [&>div]:gap-2",
          className
        )}
        onClick={() => setOpen(true)}
      >
        <span className="truncate">Search the documentation…</span>
        <KbdGroup className="ml-auto hidden md:flex">
          <Kbd>⌘</Kbd>
          <Kbd>K</Kbd>
        </KbdGroup>
      </RippleButton>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogPortal>
          {/* No backdrop blur: blurring the whole page behind the dialog, on
              every frame of its opening, is what made it stutter. */}
          <DialogOverlay className="bg-black/50 motion-reduce:animate-none! dark:bg-black/65" />
          <DialogPrimitive.Content
            data-slot="dialog-content"
            className={cn(
              "fixed z-50 flex flex-col overflow-hidden border bg-popover text-popover-foreground shadow-2xl outline-none",
              // Phones: a sheet from the bottom edge.
              "inset-x-0 bottom-0 h-[85dvh] rounded-t-2xl",
              // Wider: a panel near the top, so it does not jump as results
              // come and go.
              "sm:inset-x-auto sm:top-[12vh] sm:bottom-auto sm:left-1/2 sm:h-auto sm:w-full sm:max-w-xl sm:-translate-x-1/2 sm:rounded-2xl",
              "duration-200 data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:animate-in data-[state=open]:fade-in-0",
              "max-sm:data-[state=closed]:slide-out-to-bottom max-sm:data-[state=open]:slide-in-from-bottom",
              "sm:data-[state=closed]:zoom-out-95 sm:data-[state=open]:zoom-in-95 sm:data-[state=open]:slide-in-from-top-2",
              "motion-reduce:animate-none!"
            )}
          >
            <ShineBorder
              aria-hidden="true"
              borderWidth={1}
              duration={16}
              shineColor={[
                "var(--color-primary)",
                "var(--color-muted-foreground)",
              ]}
              className="z-20"
            />
            <DialogPrimitive.Title className="sr-only">
              Search
            </DialogPrimitive.Title>
            <DialogPrimitive.Description className="sr-only">
              A documentation page, or a setting.
            </DialogPrimitive.Description>
            <SearchPanel
              navItems={navItems}
              groups={groups}
              opening={opening}
              onNavigate={navigate}
              onTheme={(theme) => run(() => setTheme(theme))}
            />
          </DialogPrimitive.Content>
        </DialogPortal>
      </Dialog>
    </>
  )
}

/**
 * The inside of the dialog. It unmounts when the dialog closes, so the query
 * starts empty each time, as cmdk's own uncontrolled input did.
 */
function SearchPanel({
  navItems,
  groups,
  opening,
  onNavigate,
  onTheme,
}: {
  navItems: { href: string; label: string }[]
  groups: { name: string; pages: PageTreePage[] }[]
  opening: string | null
  onNavigate: (href: string) => void
  onTheme: (theme: "light" | "dark" | "system") => void
}) {
  const [search, setSearch] = React.useState("")
  const query = search.trim()
  // The documentation's pages (a hundred items) come in after the dialog's
  // first frame, in a transition React renders in slices: opening it was one
  // task of 200 ms on a slow machine, all before anything showed.
  const [allPages, setAllPages] = React.useState(false)
  React.useEffect(() => {
    const frame = requestAnimationFrame(() =>
      React.startTransition(() => setAllPages(true))
    )
    return () => cancelAnimationFrame(frame)
  }, [])

  return (
    <CommandPrimitive
      label="Search the documentation"
      loop
      className="relative flex min-h-0 flex-1 flex-col"
    >
      {/* Header: the input, on a grain of noise and a faint gradient. */}
      <div className="relative shrink-0 overflow-hidden border-b bg-gradient-to-b from-muted/70 to-transparent">
        <NoiseTexture
          aria-hidden="true"
          octaves={3}
          className="opacity-30 dark:opacity-40"
        />
        <div className="relative z-10 flex h-14 items-center gap-3 px-4">
          {opening !== null ? (
            <LoaderCircle
              aria-hidden="true"
              className="size-5 shrink-0 text-foreground motion-safe:animate-spin"
            />
          ) : (
            <Search
              aria-hidden="true"
              className="size-5 shrink-0 text-muted-foreground"
            />
          )}
          <CommandPrimitive.Input
            value={search}
            onValueChange={setSearch}
            placeholder="Search pages and settings…"
            className="h-full min-w-0 flex-1 bg-transparent text-base outline-hidden placeholder:text-muted-foreground/80"
          />
          <DialogPrimitive.Close
            className="shrink-0 rounded-md focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-hidden"
            aria-label="Close"
          >
            <Kbd className="h-6 border bg-background px-1.5">esc</Kbd>
          </DialogPrimitive.Close>
        </div>
        {/* Loading: an indeterminate bar under the input. */}
        {opening !== null && (
          <div
            aria-hidden="true"
            className="absolute inset-x-0 bottom-0 h-px overflow-hidden"
          >
            <div className="h-full w-full bg-gradient-to-r from-transparent via-foreground/70 to-transparent motion-safe:animate-pulse" />
          </div>
        )}
        <span role="status" aria-live="polite" className="sr-only">
          {opening !== null ? "Opening the page…" : ""}
        </span>
      </div>

      <CommandList
        className={cn(
          "no-scrollbar max-h-none min-h-0 flex-1 scroll-py-2 px-2 pb-2 sm:max-h-[min(26rem,60vh)]",
          "[&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:pt-3 [&_[cmdk-group-heading]]:pb-1.5 [&_[cmdk-group-heading]]:text-[0.6875rem] [&_[cmdk-group-heading]]:font-semibold [&_[cmdk-group-heading]]:tracking-wider [&_[cmdk-group-heading]]:text-muted-foreground/80 [&_[cmdk-group-heading]]:uppercase"
        )}
      >
        <CommandEmpty className="flex flex-col items-center gap-2 px-6 py-12 text-center">
          <span className="flex size-10 items-center justify-center rounded-full border bg-muted/50">
            <SearchX
              aria-hidden="true"
              className="size-5 text-muted-foreground"
            />
          </span>
          <span className="text-sm font-medium">
            Nothing by that name{query && <> for “{query}”</>}.
          </span>
          <span className="text-xs text-muted-foreground">
            Try a page title, or “dark” to switch the theme.
          </span>
        </CommandEmpty>

        <CommandGroup heading="The site" className="p-0">
          {navItems.map((item) => (
            <ResultItem
              key={item.href}
              value={`site ${item.label}`}
              icon={<NavIcon href={item.href} />}
              title={item.label}
              path={["rustx", item.href]}
              query={query}
              loading={opening === item.href}
              onSelect={() => onNavigate(item.href)}
            />
          ))}
        </CommandGroup>
        {allPages && groups.map((group) => (
          <CommandGroup key={group.name} heading={group.name} className="p-0">
            {group.pages.map((page) => (
              <ResultItem
                key={page.url}
                value={`${group.name} ${page.name}`}
                icon={<FileText />}
                title={page.name}
                path={[group.name, page.url]}
                query={query}
                loading={opening === page.url}
                onSelect={() => onNavigate(page.url)}
              />
            ))}
          </CommandGroup>
        ))}
        <CommandSeparator className="mx-1 my-1" />
        <CommandGroup heading="Theme" className="p-0">
          <ResultItem
            value="Light"
            keywords={["theme"]}
            icon={<SunDim />}
            title="Light"
            path={["Settings", "Theme"]}
            query={query}
            onSelect={() => onTheme("light")}
          />
          <ResultItem
            value="Dark"
            keywords={["theme"]}
            icon={<MoonStar />}
            title="Dark"
            path={["Settings", "Theme"]}
            query={query}
            onSelect={() => onTheme("dark")}
          />
          <ResultItem
            value="Follow the system"
            keywords={["theme"]}
            icon={<Monitor />}
            title="Follow the system"
            path={["Settings", "Theme"]}
            query={query}
            onSelect={() => onTheme("system")}
          />
        </CommandGroup>
      </CommandList>

      {/* Footer: the keys. Phones have none, so it is not shown there. */}
      <div className="hidden shrink-0 items-center gap-4 border-t bg-muted/40 px-4 py-2.5 text-xs text-muted-foreground sm:flex">
        <span className="flex items-center gap-1.5">
          <KbdGroup>
            <Kbd className="border bg-background">
              <ArrowUp aria-hidden="true" />
            </Kbd>
            <Kbd className="border bg-background">
              <ArrowDown aria-hidden="true" />
            </Kbd>
          </KbdGroup>
          to move
        </span>
        <span className="flex items-center gap-1.5">
          <Kbd className="border bg-background">
            <CornerDownLeft aria-hidden="true" />
          </Kbd>
          to open
        </span>
        <span className="flex items-center gap-1.5">
          <Kbd className="border bg-background">esc</Kbd>
          to close
        </span>
      </div>
    </CommandPrimitive>
  )
}

function ResultItem({
  value,
  keywords,
  icon,
  title,
  path,
  query,
  loading = false,
  onSelect,
}: {
  value: string
  keywords?: string[]
  icon: React.ReactNode
  title: React.ReactNode
  path: string[]
  query: string
  loading?: boolean
  onSelect: () => void
}) {
  return (
    <CommandItem
      value={value}
      keywords={keywords}
      onSelect={onSelect}
      className={cn(
        "group/item gap-3 rounded-lg px-2.5 py-2 transition-colors duration-100 motion-reduce:transition-none",
        "before:absolute before:inset-y-2 before:left-0 before:w-0.5 before:rounded-full before:bg-foreground before:opacity-0 before:transition-opacity data-[selected=true]:before:opacity-100",
        "data-[selected=true]:bg-accent data-[selected=true]:text-accent-foreground"
      )}
    >
      <span className="flex size-8 shrink-0 items-center justify-center rounded-md border bg-background text-muted-foreground shadow-xs transition-colors group-data-[selected=true]/item:border-foreground/20 group-data-[selected=true]/item:text-foreground [&_svg]:size-4">
        {icon}
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-sm font-medium">
          {typeof title === "string" ? (
            <Highlight text={title} query={query} />
          ) : (
            title
          )}
        </span>
        <span className="flex min-w-0 items-center gap-1 text-xs text-muted-foreground">
          {path.map((part, index) => (
            <React.Fragment key={index}>
              {index > 0 && (
                <ChevronRight
                  aria-hidden="true"
                  className="size-3! shrink-0 opacity-60"
                />
              )}
              <span className="truncate">{part}</span>
            </React.Fragment>
          ))}
        </span>
      </span>
      {loading ? (
        <LoaderCircle
          aria-hidden="true"
          className="ml-auto size-4 text-foreground! motion-safe:animate-spin"
        />
      ) : (
        <CornerDownLeft
          aria-hidden="true"
          className="ml-auto size-4 opacity-0 transition-opacity group-data-[selected=true]/item:opacity-100"
        />
      )}
    </CommandItem>
  )
}

/** The words of the query, marked where they appear in the text. */
function Highlight({ text, query }: { text: string; query: string }) {
  const words = query.split(/\s+/).filter(Boolean)
  if (words.length === 0) return text

  const pattern = new RegExp(
    `(${words
      .map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
      .join("|")})`,
    "gi"
  )

  return text.split(pattern).map((part, index) =>
    index % 2 === 1 ? (
      <mark
        key={index}
        className="rounded-[3px] bg-foreground/10 px-px font-semibold text-foreground underline decoration-foreground/40 underline-offset-2"
      >
        {part}
      </mark>
    ) : (
      part
    )
  )
}

// Sorry guys, i know this code is bad, but i'm to lazy to make it better :)
function NavIcon({ href }: { href: string }) {
  if (href.includes("getting-started")) return <SquareDashed />
  if (href.includes("docs")) return <CircleDashed />
  if (href.includes("/showcase")) return <TriangleDashed />
  if (href.includes("/faq")) return <Hexagon />
  if (href.includes("/changelog")) return <Box />
  if (href.includes("/blog")) return <MessageCircleDashed />
  return <FileText />
}
