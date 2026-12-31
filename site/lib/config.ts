export const siteConfig = {
  name: "Rustx",
  url: process.env.NEXT_PUBLIC_APP_URL ?? "https://www.rustx.dev",
  description:
    "Native software, written in Rust, drawn by its own engine. .rsx pages, a state in let mut, and npm libraries from tags.",
  links: {
    // The repository is not public yet: the packages, however, are.
    // `NEXT_PUBLIC_REPO_URL` replaces this link when the repository exists.
    repository: process.env.NEXT_PUBLIC_REPO_URL ?? "https://crates.io/crates/rustx-app",
    crates: "https://crates.io/crates/rustx-app",
    discord: "https://discord.gg/ZWRmJqKsKG",
  },
  navItems: [
    { href: "/", label: "Home" },
    { href: "/docs", label: "Documentation" },
    { href: "/showcase", label: "Showcase" },
    { href: "/blog", label: "Blog" },
    { href: "/changelog", label: "Changelog" },
    { href: "/faq", label: "FAQ" },
  ],
}

export const META_THEME_COLORS = {
  light: "#f2f1ee",
  dark: "#121316",
}
