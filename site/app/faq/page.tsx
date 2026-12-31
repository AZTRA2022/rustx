import type { Metadata } from "next";
import Link from "next/link";

import {
  PageHeader,
  PageHeaderDescription,
  PageHeaderHeading,
} from "@/components/page-header";
import { Count } from "@/components/faq/count";
import { FaqBackdrop } from "@/components/faq/faq-backdrop";
import { ScrambleHeading } from "@/components/faq/scramble-heading";
import { AnimatedShinyText } from "@/components/magicui/animated-shiny-text";
import { BlurFade } from "@/components/magicui/blur-fade";
import { MagicCard } from "@/components/magicui/magic-card";
import { Ripple } from "@/components/magicui/ripple";
import { RUSTX_VERSION } from "@/lib/rustx-version";
import { JsonLd } from "@/components/json-ld";
import { faqData } from "@/lib/structured-data";

export const metadata: Metadata = {
  title: "FAQ",
  alternates: { canonical: "/faq" },
  description:
    "Is rustx ready, what draws the window, which platforms work, does it need Node, fonts and dark mode, testing, and where the state lives. Answered from the repository, limits included.",
};

type Answer = {
  question: string;
  paragraphs: string[];
  links?: [string, string][];
};

const ANSWERS: Answer[] = [
  {
    question: "Is it ready for production?",
    paragraphs: [
      `Sure, you can almost start to build yours apps. The workspace is at ${RUSTX_VERSION} and the API may still change , but don't worry. The native engine, now the default, is run in CI on Linux, Windows and macOS: headless against every example application on Linux, the workspace's tests and an application in a real window on Windows, and an application packaged, signed, installed and driven through its scenarios on macOS.`,
      "rustx package produces a folder, a .zip, a manifest with a digest per file, and the platform's installer; the application installs, updates and uninstalls itself. Signing is written for Windows and macOS; macOS notarisation has never been run against Apple's service.",
      "What has been tested is a set of real applications, written from the outside against the framework's sources. What is still open is on the what's left page, kept current.",
    ],
    links: [
      ["What's left", "/docs/whats-left"],
      ["Packaging", "/docs/tooling/packaging"],
      ["Changelog", "/changelog"],
    ],
  },
  {
    question: "What draws the window?",
    paragraphs: [
      "By default, rustx itself: Blitz for HTML and CSS (Stylo, the CSS engine of Firefox, Taffy for layout, Parley for text), Vello on the CPU for the pixels, and QuickJS-NG for React and the other npm libraries. One process, no web view to install, and in the repository's measurement a counter uses 32 MB resident instead of 154 MB plus 189 MB with the web view.",
      "The system's web view (WebView2, WKWebView, WebKitGTK) is the other engine, behind the webview Cargo feature, for pages that need a whole browser: WebGL, remote content from JavaScript, localStorage, dropped files, developer tools.",
    ],
    links: [
      ["Engines", "/docs/getting-started/engines"],
      ["Cargo features", "/docs/tooling/features"],
    ],
  },
  {
    question: "Which platforms work?",
    paragraphs: [
      "The native engine: Linux, run in CI and on an X11 desktop. Windows is type-checked in CI; macOS is not compiled in CI. Neither has been run.",
      "The webview engine: Windows, written and measured; Ubuntu and macOS, run on CI runners. The system modules (clipboard, dialogs, tray, shortcuts…) are complete on Windows; on Linux and macOS most are written, and the rest refuse by naming the platform and the capability.",
    ],
    links: [["Platforms", "/docs/the-system/platforms"]],
  },
  {
    question: "Why not Tauri or Electron?",
    paragraphs: [
      "There is no benchmark here and no claim that rustx is better. The difference is where your code sits. Your pages are Rust compiled into the executable, and with the native engine the window, your Rust and the page's JavaScript share one thread: an onClick is a function call.",
      "Tauri draws with the system web view, which rustx can also do; Electron ships Chromium and Node. rustx ships neither by default.",
    ],
    links: [
      ["Where code runs", "/docs/getting-started/where-code-runs"],
      ["The Rust bridge", "/docs/javascript-libraries/rust-bridge"],
    ],
  },
  {
    question: "Does it need Node?",
    paragraphs: [
      "Not for an application that uses no npm library. You need Rust 1.88 or newer; on Linux, the native engine also needs the fontconfig and xkbcommon development packages to build.",
      "If you use React libraries, Recharts, Tailwind or shadcn, you need Node and npm at build time, as any project that uses them does. The bundle is compiled into the executable: users need no Node.",
    ],
    links: [["Installation", "/docs/getting-started/installation"]],
  },
  {
    question: "Can a page call a server?",
    paragraphs: [
      "Through Rust. In the native engine, page JavaScript has no network: fetch reads the application's own files and data: URLs only. A call to an API is a Rust function: a native the page calls, or a task that writes state when the answer arrives. That also keeps keys and addresses out of the JavaScript bundle.",
    ],
    links: [
      ["Network calls", "/docs/async/network-calls"],
      ["The Rust bridge", "/docs/javascript-libraries/rust-bridge"],
    ],
  },
  {
    question: "How do I change the font, or add a dark mode?",
    paragraphs: [
      "With CSS, as on the web. Every window starts with a font on html and six colour variables (--rx-bg, --rx-fg, --rx-muted, --rx-border, --rx-accent, --rx-danger) that follow the system's light or dark setting; any rule you write wins over them. Ship a font in assets/ with @font-face. A theme switch is a let mut, a class on a wrapper, and rustx::data to remember the choice.",
    ],
    links: [
      ["Fonts", "/docs/getting-started/fonts"],
      ["Themes", "/docs/getting-started/themes"],
      ["Every default", "/docs/getting-started/defaults"],
    ],
  },
  {
    question: "How do I test it?",
    paragraphs: [
      "cargo test for the logic. For the whole application, RUSTX_HEADLESS runs it with no window, driven by a script of clicks and checks, and fails on any JavaScript error, rejected promise, console.error or panic. It needs no display, so it runs in CI, and it never touches the machine it runs on: dialogs are cancelled, the clipboard is its own, files go to a folder of their own.",
    ],
    links: [["Headless testing", "/docs/tooling/headless"]],
  },
  {
    question: "How does it compare to writing React in a browser?",
    paragraphs: [
      "There is no server, no use client, no server rendering and no hydration. Everything you write runs on the machine of the person using the window.",
      "You write components in .rsx files: Rust, with markup in the return statements, in the syntax of JSX. React is there when you ask for it, to run npm libraries from tags in the same file. The rest of the page is Rust.",
      "The router reads an app/ folder, and has been measured against Next's. It has the query string, the catch-all segment, route groups, layouts, and loading and error screens per segment.",
    ],
    links: [
      ["The .rsx file", "/docs/getting-started/the-rsx-file"],
      ["The router", "/docs/the-router"],
    ],
  },
  {
    question: "Where does the state live?",
    paragraphs: [
      "In a let mut, and where you write it sets its scope. At the top of a file it is shared by the application, and it has a name, so it survives a rustx dev rebuild. Inside a component it is private, one cell per place in the tree, freed when the component leaves the screen.",
      "It lives in your process, on the window's thread. A second window is the same executable started again, so it has its own state.",
    ],
    links: [
      ["State", "/docs/getting-started/state"],
      ["Where code runs", "/docs/getting-started/where-code-runs"],
    ],
  },
  {
    question: "Does it work with an editor?",
    paragraphs: [
      "Yes. rustx-lsp answers what an editor asks about a .rsx file, and a VS Code extension closes the tag when you type the closing angle bracket. The editor offers the props of npm tags and the components of your project.",
    ],
    links: [["The editor", "/docs/tooling/the-editor"]],
  },
];

/** MagicCard colours from the theme tokens, so light and dark both hold. */
const CARD = {
  gradientFrom: "var(--color-primary)",
  gradientTo: "var(--color-muted-foreground)",
  gradientColor: "var(--color-accent)",
  gradientOpacity: 0.5,
} as const;

/** With reduced motion, BlurFade shows its content at rest at once. */
const STILL =
  "motion-reduce:opacity-100! motion-reduce:transform-none! motion-reduce:filter-none!";

export default function FaqPage() {
  return (
    <div className="flex flex-1 flex-col">
      <JsonLd data={faqData(ANSWERS)} />
      <PageHeader className="relative isolate overflow-hidden">
        <Ripple
          aria-hidden="true"
          mainCircleSize={180}
          mainCircleOpacity={0.12}
          numCircles={4}
          className="-z-10 mask-[radial-gradient(ellipse_at_center,white,transparent_75%)]"
        />
        <PageHeaderHeading>
          <ScrambleHeading text="Questions" />
        </PageHeaderHeading>
        <PageHeaderDescription>
          What a visitor asks first. The answers come from the repository, and
          the limits are part of the answers.
        </PageHeaderDescription>
      </PageHeader>

      <section className="relative isolate overflow-hidden border-t border-grid px-4 pt-6 pb-16 sm:px-6 lg:pt-8">
        <FaqBackdrop />
        <div className="relative mx-auto flex w-full max-w-4xl flex-col gap-4">
          <p className="flex justify-center">
            <span className="rounded-full border border-border bg-background/90 px-4 py-1 text-sm">
              <AnimatedShinyText className="text-muted-foreground dark:text-muted-foreground via-foreground/80 dark:via-foreground/80">
                <Count value={ANSWERS.length} /> questions
              </AnimatedShinyText>
            </span>
          </p>
          {ANSWERS.map((answer, index) => (
            <BlurFade
              key={answer.question}
              inView
              delay={Math.min(index, 3) * 0.05}
              className={STILL}
            >
              <MagicCard {...CARD} className="rounded-xl">
                <article className="flex flex-col gap-3 p-6 lg:p-8">
                  <h2 className="text-lg font-semibold tracking-tight">
                    {answer.question}
                  </h2>
                  <div className="flex max-w-3xl flex-col gap-3 text-sm leading-relaxed">
                    {answer.paragraphs.map((paragraph) => (
                      <p key={paragraph}>{paragraph}</p>
                    ))}
                  </div>
                  {answer.links ? (
                    <ul className="flex flex-wrap gap-x-4 gap-y-1 text-sm">
                      {answer.links.map(([label, href]) => (
                        <li key={href}>
                          <Link
                            href={href}
                            className="text-muted-foreground underline underline-offset-4 hover:text-foreground"
                          >
                            {label}
                          </Link>
                        </li>
                      ))}
                    </ul>
                  ) : null}
                </article>
              </MagicCard>
            </BlurFade>
          ))}
        </div>
      </section>
    </div>
  );
}
