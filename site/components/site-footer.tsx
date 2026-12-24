import Link from "next/link"

import { siteConfig } from "@/lib/config"
import { formatDate, getRepoStats } from "@/lib/project-stats"
import { FooterBrand } from "@/components/footer-brand"
import { FooterGate } from "@/components/footer-gate"
import { RelativeTime } from "@/components/home/relative-time"

export async function SiteFooter() {
  // Cached an hour; null when GitHub does not answer, and the line goes.
  const repo = await getRepoStats()

  return (
    <FooterGate>
    <footer className="border-t border-grid">
      <div className=" px-4 xl:px-6">
        <div className="flex h-(--footer-height) flex-col items-center justify-center gap-1 text-center text-xs leading-loose text-muted-foreground sm:text-sm">
          <nav className="flex flex-wrap justify-center gap-x-4 gap-y-1">
            {[
              ...siteConfig.navItems.filter((item) => item.href !== "/"),
              { href: "/llms.txt", label: "llms.txt" },
              { href: siteConfig.links.discord, label: "Discord" },
            ].map((item) => (
              <Link
                key={item.href}
                href={item.href}
                className="underline-offset-4 hover:text-foreground hover:underline"
              >
                {item.label}
              </Link>
            ))}
          </nav>
          <FooterBrand>
            <span className="font-medium text-foreground">rustx</span> —
            native software, written in Rust, drawn by its own engine.
          </FooterBrand>
          <p>
            Licensed under MIT or Apache-2.0, at your option. The packages are{" "}
            <Link
              href={siteConfig.links.crates}
              target="_blank"
              rel="noreferrer"
              className="font-medium underline underline-offset-4"
            >
              on crates.io
            </Link>
            .
            {repo && (
              <>
                {" "}
                Last updated{" "}
                <Link
                  href={`${repo.url}/commits`}
                  target="_blank"
                  rel="noreferrer"
                  className="underline-offset-4 hover:text-foreground hover:underline"
                >
                  <RelativeTime
                    date={repo.pushedAt}
                    fallback={formatDate(repo.pushedAt)}
                  />
                </Link>
                .
              </>
            )}
          </p>
        </div>
      </div>
    </footer>
    </FooterGate>
  )
}
