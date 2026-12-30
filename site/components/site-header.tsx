import { siteConfig } from "@/lib/config"
import { source } from "@/lib/source"
import { CommandMenu } from "@/components/command-menu"
import { GitHubLink } from "@/components/github-link"
import { MainNav } from "@/components/main-nav"
import { MobileNav } from "@/components/mobile-nav"
import { ModeSwitcher } from "@/components/mode-switcher"
import { IconBrandDiscord } from "@tabler/icons-react"

export function SiteHeader() {
  const pageTree = source.pageTree

  return (
    // No backdrop-filter: a sticky blurred bar re-blurs the page under it on
    // every scrolled frame, the largest cost of scrolling on a machine
    // without a GPU. At 95% the background reads the same.
    <header className="sticky top-0 z-50 w-full border-b border-border bg-background/95">
      <div className="flex h-(--header-height) items-stretch pl-5">
        <MobileNav
          tree={pageTree}
          items={siteConfig.navItems}
          className="flex self-center lg:hidden"
        />
        <MainNav items={siteConfig.navItems} className="hidden lg:flex" />
        <div className="ml-auto flex items-stretch">
          <div className="hidden items-center border-l border-border px-3 md:flex">
            <CommandMenu tree={pageTree} navItems={siteConfig.navItems} />
          </div>
          <GitHubLink />
          <a
            href={siteConfig.links.discord}
            target="_blank"
            rel="noreferrer"
            aria-label="rustx on Discord"
            className="invert-block flex w-12 items-center justify-center border-l border-border text-muted-foreground"
          >
            <IconBrandDiscord className="size-4" aria-hidden />
          </a>
          <div className="invert-block flex w-12 items-center justify-center border-l border-border text-muted-foreground [&_button]:hover:bg-transparent [&_button]:hover:text-inherit">
            <ModeSwitcher />
          </div>
        </div>
      </div>
    </header>
  )
}
