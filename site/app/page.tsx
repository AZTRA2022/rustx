import type { Metadata } from "next";
import Image from "next/image";
import Link from "next/link";
import { ArrowRight } from "lucide-react";

import { siteConfig } from "@/lib/config";
import { cn } from "@/lib/utils";
import { highlightCode } from "@/lib/highlight-code";
import { RUSTX_VERSION } from "@/lib/rustx-version";
import { CopyButton } from "@/components/copy-button";
import { SheetCell, SheetGrid, SheetSection } from "@/components/home/sheet-grid";
import { LineShadowText } from "@/components/magicui/line-shadow-text";
import { ArchitectureBeam } from "@/components/home/architecture-beam";
import { CommunityStrip } from "@/components/home/community-strip";
import {
  CtaWarp,
  RevealParticles,
  SystemsGlobe,
} from "@/components/home/backdrops";
import { FadeIn } from "@/components/home/fade-in";
import { FrameList } from "@/components/home/frame-list";
import { InstallTerminal } from "@/components/home/install-terminal";
import { LibraryMarquee } from "@/components/home/library-marquee";
import {
  HoverLink,
  PulsatingLink,
} from "@/components/home/link-buttons";
import { Measure } from "@/components/home/measurements";
import {
  FeatureVelocity,
  OneProcessHeading,
  RevealSentence,
  SparklesHeading,
  SystemsMorph,
  TypedWords,
} from "@/components/home/motion-text";
import { SystemOrbit } from "@/components/home/system-orbit";
import { TechCloud } from "@/components/home/tech-cloud";
import windows_logo from "@/assets/windows.webp";
import linux_logo from "@/assets/linux.webp";
import apple_logo from "@/assets/apple.webp";
import { JsonLd } from "@/components/json-ld";
import { softwareData } from "@/lib/structured-data";

const EXEMPLE = `let mut order = vec!["a".to_string(), "b".to_string(), "c".to_string()];

fn Page() -> Element {
    return <div>
        <div id="first">{Counter()}</div>
        <div id="second">{Counter()}</div>

        <ul id="rows">
            {order.iter().map(|key| <li key={key.clone()}>{Counter()}</li>).collect::<Vec<_>>()}
        </ul>

        <button id="rotate" onClick={move |_| order.rotate_right(1)}>rotate</button>
    </div>;
}

/// One \`let mut n = 0;\`, as many counters as there are places it is
/// written — and as many as there are keys in a list.
fn Counter() -> Element {
    let mut n = 0;
    return <button onClick={move |_| n += 1}>{n}</button>;
}`;

const INSTALLER = `cargo install rustx-cli

rustx new my-app
cd my-app
rustx dev`;

const ARGUMENTS = [
  {
    titre: "One process",
    texte:
      "The window, your Rust and the npm libraries in one process: rustx draws with its own engine (Blitz, Vello, QuickJS), and an onClick is a function call. The system web view is one feature away.",
  },
  {
    titre: "Zero lines of JavaScript",
    texte:
      "The framework compiles the .rsx files, writes the route table, builds the package and the style sheet. There is no build.rs, and nothing to configure.",
  },
  {
    titre: "State as let mut",
    texte:
      "At the top of a file, it is shared by the application; inside a component, it is one cell per place in the tree. No annotation, no macro, no store::.",
  },
  {
    titre: "npm libraries from tags",
    texte:
      "A package.json, an npm install, and a capitalized tag is resolved at runtime. React, recharts, shadcn, Tailwind — with no prefix to write.",
  },
];

const OS = [
  {
    os: "Linux",
    version: RUSTX_VERSION,
    logo: linux_logo,
  },
  {
    os: "Windows",
    version: RUSTX_VERSION,
    logo: windows_logo,
  },
  {
    os: "macOS",
    version: RUSTX_VERSION,
    logo: apple_logo,
  },
];

// Grid placement of the four arguments: the first holds the figure, the last
// fills the row it would otherwise leave half empty.
const ARGUMENT_LAYOUT = [
  "md:col-span-2 lg:col-span-1 lg:row-span-2",
  "",
  "",
  "md:col-span-2",
];

// The small capitals over each argument.
const ARGUMENT_KINDS = ["Architecture", "Tooling", "State", "Libraries"];

// The lead row. bench/results/2026-12-30-lean-Intel-R-Core-TM-i3-4000M-CPU-2-40GHz
// /summary.csv (counter, 10 runs, 300 frames), and the click from
// content/docs/getting-started/performance.mdx, "A click to the screen" (20 clicks).
const LEAD_MEASURES = [
  {
    label: "Click to screen",
    value: 1.9,
    decimals: 1,
    unit: "ms",
    note: "Median of 20 clicks, p95 2.2 ms: the frame, the raster and the present. The screen's refresh comes on top, for every program alike.",
  },
  {
    label: "A frame",
    value: 1.85,
    decimals: 2,
    unit: "ms",
    note: "Median of 300 frames of the counter, a click each; p95 2.46 ms, p99 4.34 ms, against 16.6 ms at 60 Hz.",
  },
  {
    label: "Memory once shown",
    value: 29.3,
    decimals: 1,
    unit: "MB",
    note: "Resident (RSS), median of 10 runs; 8.2 MB of it anonymous, 24.7 MB PSS. native-core, no JavaScript engine.",
  },
  {
    label: "Idle, 10 seconds",
    value: 0,
    decimals: 0,
    unit: "frames",
    note: "No frame drawn while nothing changes: 2.4 ms of CPU and 44 wake-ups in 10 s, median of 10 runs.",
  },
];

// content/docs/getting-started/performance.mdx, "rustx and GPUI".
const COMPARED = ["rustx native-core", "rustx native", "GPUI 0.3"];
const COMPARISON = [
  ["Program size", "15.4 MB", "20.6 MB", "16.9 MB"],
  ["Memory (RSS) once shown", "26.9 MB", "28.8 MB", "116 MB"],
  ["of which private", "8.1 MB", "8.3 MB", "33 MB"],
  ["CPU to start and show the window", "70 ms", "70 ms", "300 ms"],
  ["CPU over 10 s of doing nothing", "0 ms", "0 ms", "70 ms"],
  ["CPU for 200 clicks, 30 ms apart", "540 ms", "520 ms", "960 ms"],
  ["Threads", "3", "3", "18"],
];

// Each from the page or the changelog entry its source names.
const BEFORE_AFTER = [
  { what: "First frame of 10,000 rows, native engine", before: 13200, now: 618, beforeText: "13.2 s", nowText: "618 ms", source: "1.0 · fonts" },
  { what: "One row's text changed among 10,000, native", before: 334.9, now: 19.9, beforeText: "334.9 ms", nowText: "19.9 ms", source: "1.0 · relayout" },
  { what: "One row's text changed among 10,000, view engine", before: 157.2, now: 16.9, beforeText: "157.2 ms", nowText: "16.9 ms", source: "1.0 · restyle" },
  { what: "A click to the screen, median", before: 5.3, now: 1.9, beforeText: "5.3 ms", nowText: "1.9 ms", source: "0.7 · latency" },
  { what: "Scroll a 900×700 list by 40 px", before: 2.21, now: 0.63, beforeText: "2.21 ms", nowText: "0.63 ms", source: "performance" },
  { what: "A spinner over 1,500 cards: resolve per frame", before: 4.07, now: 0.45, beforeText: "4.07 ms", nowText: "0.45 ms", source: "performance" },
  { what: "A theme switch over 9,000 elements: layout", before: 6600, now: 7, beforeText: "6.6 ms", nowText: "7 µs", source: "performance" },
  { what: "A key typed in glass-notes, key to image", before: 9.8, now: 2.26, beforeText: "9.8 ms", nowText: "2.26 ms", source: "view engine" },
  { what: "Scroll 10,000 lines by one notch", before: 1100, now: 3.2, beforeText: "1,100 ms", nowText: "3.2 ms", source: "view engine" },
  { what: "A row of 1,000 dragged to the end", before: 48.0, now: 4.7, beforeText: "48.0 ms", nowText: "4.7 ms", source: "0.9 · keyed diff" },
  { what: "10,000 rows mounted, render to applied", before: 79, now: 64, beforeText: "76–82 ms", nowText: "61–68 ms", source: "0.9 · typed ops" },
  { what: "8,000 readers of a store unmounted", before: 27.7, now: 4.9, beforeText: "27.7 ms", nowText: "4.9 ms", source: "0.9 · stores" },
  { what: "A release build from empty: native engine, then view", before: 582, now: 176, beforeText: "9 min 42 s", nowText: "2 min 56 s", source: "view engine" },
];

// Real feature names, each a page of content/docs (getting-started,
// the-router, javascript-libraries, the-system, the-window, tooling).
const FEATURES = [
  [
    ".rsx pages",
    "let mut state",
    "routes from folders",
    "layouts",
    "npm libraries from tags",
    "Tailwind",
    "shadcn/ui",
    "headless testing",
    "packaging",
  ],
  [
    "the clipboard",
    "file dialogs",
    "notifications and the tray",
    "global shortcuts",
    "camera and microphone",
    "printing",
    "secrets",
    "several windows",
    "frameless windows",
    "auto-update",
  ],
];

// content/docs/getting-started/engines.mdx, first paragraph.
const NO_WEBVIEW =
  "There is no system web view: no WebView2, no WKWebView, no WebKitGTK, and nothing for the user to install.";

// Titles of pages of content/docs/the-system.
const SYSTEM_PAGES = [
  "the clipboard",
  "file dialogs",
  "notifications and the tray",
  "global shortcuts",
  "printing",
  "secrets",
];

// The words people search for ("Rust GUI framework", "desktop app in
// Rust") in the title results show, and the address engines keep.
export const metadata: Metadata = {
  title: { absolute: "Rustx — a native desktop GUI framework for Rust" },
  alternates: { canonical: "/" },
};

export default async function HomePage() {
  const example = await highlightCode(EXEMPLE, "rust");

  return (
    <div className="flex flex-1 flex-col overflow-x-clip">
      <JsonLd data={softwareData()} />
      {/* Hero: a framed sheet, its section bar, the title set wide. */}
      <section className="relative">
        <div className="relative mx-auto max-w-[1280px] border-x border-border">
          <span aria-hidden className="tick -top-[6px] -left-[6px] z-10" />
          <span aria-hidden className="tick -top-[6px] -right-[6px] z-10" />
          <div className="flex items-center justify-between gap-4 border-b border-border px-6 py-3 md:px-10">
            <Link href="/changelog" className="hud-label text-muted-foreground hover:text-foreground">
              rustx {RUSTX_VERSION}
              <span className="mx-2 text-faint">/</span>
              <span className="text-faint">native framework</span>
            </Link>
            <ul aria-label="Targets" className="hud-label hidden items-center gap-4 text-faint sm:flex">
              {OS.map((os) => (
                <li key={os.os} className="flex items-center gap-1.5">
                  <Image alt="" src={os.logo} height={14} width={14} className="size-3.5 grayscale" />
                  {os.os}
                </li>
              ))}
            </ul>
          </div>
          <div className="px-6 py-16 md:px-10 md:py-24">
            <FadeIn>
              <h1 className="max-w-4xl font-display text-5xl leading-[1.02] tracking-[-0.035em] text-balance md:text-7xl">
                Native software, written in{" "}
                <span className="font-serif font-normal italic tracking-normal">Rust</span>,
                drawn by its own engine.
              </h1>
            </FadeIn>
            <FadeIn delay={0.08}>
              <p className="mt-6 max-w-2xl text-lg leading-relaxed text-muted-foreground">
                Pages in <code className="font-mono text-foreground">.rsx</code>, the syntax of
                JSX in the language of Rust. Routes from folders, npm libraries from tags,
                and no JavaScript to write. A VS Code extension reads them.
              </p>
            </FadeIn>
            <FadeIn delay={0.16}>
              <div className="mt-10 flex flex-wrap items-stretch gap-3">
                <Link
                  href="/docs/getting-started/installation"
                  className="inline-flex h-11 items-center gap-2 bg-invert px-5 font-mono text-xs font-bold tracking-[0.12em] text-invert-foreground uppercase hover:opacity-85"
                >
                  Get started <ArrowRight aria-hidden className="size-3.5" />
                </Link>
                <Link
                  href="/showcase"
                  className="invert-block inline-flex h-11 items-center border border-border-strong px-5 font-mono text-xs font-bold tracking-[0.12em] uppercase"
                >
                  See the showcase
                </Link>
              </div>
            </FadeIn>
          </div>
        </div>
      </section>

      {/* A band of real feature names, moving with the scroll. */}
      <section
        aria-label="Features, each documented"
        className="border-y border-border py-6"
      >
        <FeatureVelocity rows={FEATURES} />
      </section>

      {/* The four arguments, as cells of one sheet; the first holds the figure. */}
      <SheetSection
        index="01"
        label="Why rustx"
        aside="One process"
        heading={<OneProcessHeading />}
      >
        <SheetGrid>
          {ARGUMENTS.map((argument, i) => (
            <SheetCell
              key={argument.titre}
              index={`0${i + 1}`}
              kind={ARGUMENT_KINDS[i]}
              title={argument.titre}
              className={ARGUMENT_LAYOUT[i]}
              figure={i === 0 ? <div className="absolute inset-0 flex items-center px-8 md:px-10"><ArchitectureBeam className="w-full" /></div> : undefined}
              figureClassName={i === 0 ? "h-64 lg:h-80" : undefined}
            >
              {argument.texte}
            </SheetCell>
          ))}
        </SheetGrid>
      </SheetSection>

      {/* One sentence, revealed by the scroll, over a few sparks. */}
      <section className="relative isolate border-t border-grid">
        <RevealParticles />
        <RevealSentence text={NO_WEBVIEW} />
      </section>

      {/* What is in it: four cells, each with its moving figure. */}
      <SheetSection
        index="02"
        label="What is in the box"
        aside="Each one documented"
        heading={
          <div className="flex flex-col gap-3">
            <h2 className="font-display text-3xl tracking-[-0.03em] md:text-5xl">
              What is in the box
            </h2>
            <TypedWords lead="From a .rsx page:" words={SYSTEM_PAGES} />
          </div>
        }
      >
        <SheetGrid className="lg:grid-cols-3">
          <SheetCell
            index="01"
            kind="Libraries"
            title="npm libraries from tags"
            href="/docs/javascript-libraries/compatibility"
            cta="What is measured"
            className="lg:col-span-2"
            figure={
              <div className="absolute inset-x-0 top-1/2 -translate-y-1/2">
                <LibraryMarquee />
              </div>
            }
          >
            A package.json, an npm install, and a capitalized tag is resolved at run time. These are the packages of the example applications, which run headless in the native engine in CI.
          </SheetCell>
          <SheetCell
            index="02"
            kind="Stack"
            title="Next to what you use"
            href="/docs/javascript-libraries"
            cta="JavaScript libraries"
            figure={
              <div className="absolute inset-0 flex justify-center pt-2">
                <TechCloud />
              </div>
            }
          >
            Rust for the program; React, TypeScript and Tailwind for the libraries you choose; Linux, Windows and macOS as targets.
          </SheetCell>
          <SheetCell
            index="03"
            kind="Performance"
            title="One frame, step by step"
            href="/docs/getting-started/performance"
            cta="Performance"
            figure={
              <div className="absolute inset-x-4 top-4 bottom-0 overflow-hidden [mask-image:linear-gradient(to_bottom,black_70%,transparent)]">
                <FrameList />
              </div>
            }
          >
            Events, style, layout, raster, present: one thread, and no frame at all while nothing changes.
          </SheetCell>
          <SheetCell
            index="04"
            kind="The system"
            title="What the web cannot do"
            href="/docs/the-system"
            cta="Clipboard, dialogs, tray, shortcuts"
            className="lg:col-span-2"
            figure={<SystemOrbit className="h-full md:h-full" />}
          >
            A page cannot read the clipboard when it wants to, nor open a dialog that returns a path, nor place an icon next to the clock. rustx-os does, and each module answers supported() before anything is asked of it.
          </SheetCell>
        </SheetGrid>
      </SheetSection>

      {/* Measurements: real runs only, each with the file it comes from. */}
      <SheetSection
        index="03"
        label="Promised, because measured"
        aside="Release builds, CPU painter, X11"
        heading={
          <div className="flex flex-col gap-3">
            <h2 className="font-display text-3xl tracking-[-0.03em] md:text-5xl">
              Promised, <span className="font-serif font-normal italic tracking-normal">because</span> measured
            </h2>
            <p className="max-w-2xl text-muted-foreground">
              The repository&apos;s own benchmarks, on 4-core Haswell laptops with no
              GPU in use, while other builds ran: read them as upper bounds. Every number
              below names where it comes from, and the performance page says how to run it
              again, with the scenarios where rustx is still slow.
            </p>
          </div>
        }
      >
        {/* bench/results/2026-12-30-lean-…-i3-4000M: `bench/run.sh --profile
            lean --runs 10 --idle 10 --frames 300`, summary.csv, counter;
            the click is content/docs/getting-started/performance.mdx, "A click to the screen". */}
        <SheetGrid className="md:grid-cols-2 lg:grid-cols-4">
          {LEAD_MEASURES.map((m) => (
            <div key={m.label} className="flex flex-col gap-4 bg-background px-6 py-6">
              <p className="hud-label text-muted-foreground">{m.label}</p>
              <Measure
                value={m.value}
                decimalPlaces={m.decimals}
                unit={m.unit}
                className="font-display text-5xl tracking-[-0.03em]"
              />
              <p className="mt-auto text-xs leading-relaxed text-muted-foreground">{m.note}</p>
            </div>
          ))}
        </SheetGrid>

        {/* content/docs/getting-started/performance.mdx, "rustx and GPUI". */}
        <div className="border-t border-border">
          <div className="flex items-center justify-between gap-4 border-b border-border px-6 py-2.5 md:px-10">
            <p className="hud-label text-muted-foreground">The same counter, three ways</p>
            <p className="hud-label hidden text-faint sm:block">i5 Haswell · 360×240 window</p>
          </div>
          <div className="overflow-x-auto">
            <table className="w-full min-w-[36rem] text-sm">
              <thead>
                <tr className="border-b border-border">
                  <th className="hud-label px-6 py-3 text-left font-medium text-faint md:px-10"> </th>
                  {COMPARED.map((c) => (
                    <th key={c} className="hud-label px-4 py-3 text-right font-medium text-faint">{c}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {COMPARISON.map((row) => (
                  <tr key={row[0]} className="border-b border-border last:border-0">
                    <td className="px-6 py-3 text-muted-foreground md:px-10">{row[0]}</td>
                    {row.slice(1).map((cell, i) => (
                      <td
                        key={i}
                        className={cn(
                          "px-4 py-3 text-right font-mono tabular-nums",
                          i === 0 ? "text-foreground" : "text-muted-foreground"
                        )}
                      >
                        {cell}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>

        {/* Before and after, each from the page or changelog entry named. */}
        <div className="border-t border-border">
          <div className="flex items-center justify-between gap-4 border-b border-border px-6 py-2.5 md:px-10">
            <p className="hud-label text-muted-foreground">Before and after</p>
            <p className="hud-label hidden text-faint sm:block">the bar is the time left</p>
          </div>
          <ul className="grid gap-px bg-border md:grid-cols-2">
            {BEFORE_AFTER.map((m) => (
              <li key={m.what} className="flex flex-col gap-3 bg-background px-6 py-5 md:px-10">
                <div className="flex items-baseline justify-between gap-4">
                  <p className="text-sm">{m.what}</p>
                  <p className="hud-label shrink-0 text-faint">{m.source}</p>
                </div>
                <div className="flex items-center gap-3">
                  <div className="h-1.5 flex-1 bg-sunken">
                    <div
                      className="h-full bg-foreground"
                      style={{ width: `${Math.max(1, (100 * m.now) / m.before)}%` }}
                    />
                  </div>
                  <p className="shrink-0 font-mono text-xs tabular-nums">
                    <span className="text-faint line-through">{m.beforeText}</span>{" "}
                    <span className="text-foreground">{m.nowText}</span>
                  </p>
                </div>
              </li>
            ))}
          </ul>
        </div>

        <Link
          href="/docs/getting-started/performance"
          className="invert-block hud-label flex items-center justify-between gap-3 border-t border-border px-6 py-4 text-muted-foreground md:px-10"
        >
          How it was measured, and how to run it again
          <ArrowRight aria-hidden className="size-3.5" />
        </Link>
      </SheetSection>

      <section className="border-t border-grid px-4 py-12 lg:py-16">
        <div className="grid gap-10 lg:grid-cols-[minmax(0,1fr)_20rem]">
          <FadeIn className="flex min-w-0 flex-col gap-4">
            <div className="flex flex-col gap-1">
              <h2 className="text-xl font-semibold tracking-tight">
                A whole{" "}
                <LineShadowText shadowColor="#f97316" className="italic">
                  page
                </LineShadowText>
              </h2>
              <p className="text-sm text-muted-foreground">
                <code className="font-mono">
                  apps/counter/app/counter/page.rsx
                </code>{" "}
                from the repository, as it is. Two counters side by side come
                from a single line, and the rows of the list each keep their
                own through a rotation.
              </p>
            </div>
            <figure className="relative min-w-0 overflow-hidden rounded-2xl border border-border bg-code text-sm text-code-foreground">
              <CopyButton value={EXEMPLE} />
              <div
                className="min-w-0 [&_pre]:max-h-[32rem]"
                dangerouslySetInnerHTML={{ __html: example }}
              />
            </figure>
          </FadeIn>

          <FadeIn delay={0.1} className="flex min-w-0 flex-col gap-4">
            <div className="flex flex-col gap-1">
              <h2 className="text-xl font-semibold tracking-tight">Install</h2>
              <p className="text-sm text-muted-foreground">
                Rust 1.88 or later. The engine is compiled into your program:
                nothing is downloaded at run time.
              </p>
            </div>
            <figure className="relative">
              <CopyButton value={INSTALLER} className="top-2 bg-background" />
              <InstallTerminal commands={INSTALLER} />
            </figure>
            <p className="text-sm text-muted-foreground">
              The package is called{" "}
              <Link
                href={siteConfig.links.crates}
                target="_blank"
                rel="noreferrer"
                className="font-medium text-foreground underline underline-offset-4"
              >
                rustx-app
              </Link>{" "}
              on crates.io, because <code className="font-mono">rustx</code> is
              taken there by another project; the library is called{" "}
              <code className="font-mono">rustx</code>, so all the code is
              written <code className="font-mono">rustx::</code>.
            </p>
          </FadeIn>
        </div>
      </section>

      {/* The three systems: the names morph, a plain globe turns below. */}
      <section className="relative isolate overflow-hidden border-t border-grid px-6 pt-12 pb-[calc(min(46vw,16rem)+2rem)] lg:pt-16">
        <SystemsGlobe className="inset-x-0 top-auto bottom-0 mx-auto aspect-square w-[92vw] max-w-[36rem] translate-y-1/2" />
        <FadeIn className="mx-auto flex max-w-3xl flex-col items-center gap-4 text-center">
          <div role="heading" aria-level={2} className="flex w-full flex-col items-center gap-2">
            <span className="text-sm font-medium text-muted-foreground">
              Written for
            </span>
            <SystemsMorph />
          </div>
          <p className="max-w-2xl text-sm text-muted-foreground">
            <code className="font-mono">rustx-os</code> is one folder per
            system, and every pull request builds and tests it on a Windows, a
            macOS and a Linux runner. The native engine is built on winit and
            softbuffer, which support all three, and CI runs it on all three:
            headless on Linux, in a real window on Windows, packaged and
            installed on macOS.
          </p>
          <HoverLink href="/docs/the-system/platforms">
            Written at all
          </HoverLink>
        </FadeIn>
      </section>

      {/* Live numbers from GitHub and crates.io; absent when none answered. */}
      <CommunityStrip />

      {/* The last call: the warp tunnel behind, sparkles on the heading. */}
      <section className="relative isolate overflow-hidden border-t border-grid px-4 py-20 lg:py-28">
        <CtaWarp />
        <FadeIn className="mx-auto flex max-w-xl flex-col items-center gap-5 rounded-2xl border border-border bg-background/90 px-6 py-10 text-center">
          <SparklesHeading>Open your first window</SparklesHeading>
          <p className="text-sm text-muted-foreground">
            The tutorial builds a notes app, one page at a time.
          </p>
          <div className="flex flex-wrap items-center justify-center gap-3">
            <PulsatingLink href="/docs/getting-started/tutorial">
              Start the tutorial
            </PulsatingLink>
            <HoverLink href="/docs/getting-started/installation">
              Install
            </HoverLink>
          </div>
        </FadeIn>
      </section>
    </div>
  );
}
