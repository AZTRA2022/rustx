import { siteConfig } from "@/lib/config"
import { RUSTX_VERSION } from "@/lib/rustx-version"
import { siteUrl } from "@/lib/site-url"

const REPOSITORY = "https://github.com/AZTRA2022/rustx"

/** Who publishes rustx: the same entity on every page. */
const PUBLISHER = {
  "@type": "Organization",
  name: "Aztra Open Source",
  url: siteUrl("/"),
  logo: siteUrl("/icon.png"),
}

/** The home page: rustx as an application framework and as source code. */
export function softwareData() {
  return {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "WebSite",
        "@id": siteUrl("/#website"),
        name: siteConfig.name,
        url: siteUrl("/"),
        publisher: PUBLISHER,
      },
      {
        "@type": "SoftwareApplication",
        "@id": siteUrl("/#software"),
        name: "rustx",
        alternateName: ["Rustx", "rustx-app"],
        description:
          "A native desktop GUI framework for Rust: .rsx pages, state in let mut, drawn by its own engine (no web view), on Linux, Windows and macOS.",
        url: siteUrl("/"),
        applicationCategory: "DeveloperApplication",
        applicationSubCategory: "GUI framework",
        operatingSystem: "Linux, Windows, macOS",
        softwareVersion: RUSTX_VERSION,
        license: ["https://opensource.org/licenses/MIT", "https://www.apache.org/licenses/LICENSE-2.0"],
        offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
        downloadUrl: "https://crates.io/crates/rustx-app",
        installUrl: siteUrl("/docs/getting-started/installation"),
        softwareHelp: siteUrl("/docs"),
        sameAs: [REPOSITORY, "https://crates.io/crates/rustx-app", "https://docs.rs/rustx-app"],
        publisher: PUBLISHER,
      },
      {
        "@type": "SoftwareSourceCode",
        name: "rustx",
        codeRepository: REPOSITORY,
        programmingLanguage: "Rust",
        runtimePlatform: "Linux, Windows, macOS",
        license: ["https://opensource.org/licenses/MIT", "https://www.apache.org/licenses/LICENSE-2.0"],
        targetProduct: { "@id": siteUrl("/#software") },
      },
    ],
  }
}

/** A documentation page: the article and where it sits. */
export function docsPageData(page: {
  url: string
  title?: string
  description?: string
}) {
  // Docs, then the page: the folders between have no page of their own, and
  // Google wants a URL on every crumb but the last.
  const crumbs = [
    { name: "Docs", url: "/docs" },
    { name: page.title ?? "", url: page.url },
  ]
  return {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "TechArticle",
        headline: page.title,
        description: page.description,
        url: siteUrl(page.url),
        mainEntityOfPage: siteUrl(page.url),
        inLanguage: "en",
        about: { "@id": siteUrl("/#software") },
        proficiencyLevel: "Beginner",
        publisher: PUBLISHER,
      },
      {
        "@type": "BreadcrumbList",
        itemListElement: crumbs.map((crumb, i) => ({
          "@type": "ListItem",
          position: i + 1,
          name: crumb.name,
          item: siteUrl(crumb.url),
        })),
      },
    ],
  }
}

/** The FAQ page: each question with its answer as plain text. */
export function faqData(answers: { question: string; paragraphs: string[] }[]) {
  return {
    "@context": "https://schema.org",
    "@type": "FAQPage",
    mainEntity: answers.map((a) => ({
      "@type": "Question",
      name: a.question,
      acceptedAnswer: { "@type": "Answer", text: a.paragraphs.join("\n\n") },
    })),
  }
}
