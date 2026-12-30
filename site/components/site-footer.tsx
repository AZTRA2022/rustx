import Link from "next/link"

import { siteConfig } from "@/lib/config"
import { formatDate, getRepoStats } from "@/lib/project-stats"
import { FooterBrand } from "@/components/footer-brand"
import { FooterGate } from "@/components/footer-gate"
import { RelativeTime } from "@/components/home/relative-time"

export async function SiteFooter() {
  // Cached an hour; null when GitHub does not answer, and the line goes.
  const repo = await getRepoStats()

  const columns: { title: string; links: { href: string; label: string; external?: boolean }[] }[] = [
    {
      title: "Site",
      links: siteConfig.navItems.filter((item) => item.href !== "/"),
    },
    {
      title: "Resources",
      links: [
        { href: "/llms.txt", label: "llms.txt" },
        { href: "/llms-full.txt", label: "llms-full.txt" },
        { href: siteConfig.links.crates, label: "crates.io", external: true },
      ],
    },
    {
      title: "Community",
      links: [
        { href: siteConfig.links.discord, label: "Discord", external: true },
        ...(repo ? [{ href: repo.url, label: "GitHub", external: true }] : []),
      ],
    },
  ]

  return (
    <FooterGate>
      <footer className="border-t border-border">
        <div className="grid gap-px bg-border md:grid-cols-[2fr_1fr_1fr_1fr]">
          <div className="flex flex-col gap-4 bg-background p-6 md:p-10">
            <FooterBrand>
              <span className="font-display text-lg tracking-[-0.02em] text-foreground">
                rustx
              </span>
            </FooterBrand>
            <p className="max-w-xs leading-relaxed text-muted-foreground">
              Native software, written in Rust, drawn by its own engine.
            </p>
            <p className="hud-label mt-auto text-faint">
              MIT or Apache-2.0
              {repo && (
                <>
                  <span className="mx-2">/</span>
                  <Link
                    href={`${repo.url}/commits`}
                    target="_blank"
                    rel="noreferrer"
                    className="hover:text-foreground"
                  >
                    Updated{" "}
                    <RelativeTime
                      date={repo.pushedAt}
                      fallback={formatDate(repo.pushedAt)}
                    />
                  </Link>
                </>
              )}
            </p>
          </div>
          {columns.map((column) => (
            <nav key={column.title} className="bg-background p-6 md:p-8">
              <p className="hud-label text-faint">{column.title}</p>
              <ul className="mt-4 flex flex-col gap-2.5 text-sm">
                {column.links.map((link) => (
                  <li key={link.href}>
                    <Link
                      href={link.href}
                      {...(link.external ? { target: "_blank", rel: "noreferrer" } : {})}
                      className="text-muted-foreground hover:text-foreground"
                    >
                      {link.label}
                    </Link>
                  </li>
                ))}
              </ul>
            </nav>
          ))}
        </div>
      </footer>
    </FooterGate>
  )
}
