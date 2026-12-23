import Image from "next/image";
import Link from "next/link";
import {
  AppWindowIcon,
  GaugeIcon,
  LayersIcon,
  PackageIcon,
  ArrowRight,
} from "lucide-react";

import { siteConfig } from "@/lib/config";
import { cn } from "@/lib/utils";
import { highlightCode } from "@/lib/highlight-code";
import { RUSTX_VERSION } from "@/lib/rustx-version";
import { CopyButton } from "@/components/copy-button";
import {
  PageHeaderDescription,
  PageHeaderHeading,
} from "@/components/page-header";
import { AnimatedShinyText } from "@/components/magicui/animated-shiny-text";
import { AuroraText } from "@/components/magicui/aurora-text";
import { BorderBeam } from "@/components/magicui/border-beam";
import { DotPattern } from "@/components/magicui/dot-pattern";
import { BentoCard, BentoGrid } from "@/components/magicui/bento-grid";
import { LineShadowText } from "@/components/magicui/line-shadow-text";
import { MagicCard } from "@/components/magicui/magic-card";
import { NeonGradientCard } from "@/components/magicui/neon-gradient-card";
import { ArchitectureBeam } from "@/components/home/architecture-beam";
import { CommunityStrip } from "@/components/home/community-strip";
import {
  CtaWarp,
  HeroRays,
  MeasureGrid,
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
  ShimmerLink,
} from "@/components/home/link-buttons";
import { FrameShare, Measure } from "@/components/home/measurements";
import {
  FeatureVelocity,
  OneProcessHeading,
  RevealSentence,
  SparklesHeading,
  SystemsMorph,
  TypedWords,
} from "@/components/home/motion-text";
import { ShinyLink } from "@/components/home/shiny-link";
import { SystemOrbit } from "@/components/home/system-orbit";
import { TechCloud } from "@/components/home/tech-cloud";
import windows_logo from "@/assets/windows.webp";
import linux_logo from "@/assets/linux.webp";
import apple_logo from "@/assets/apple.webp";
import { FileName } from "@/components/file-icon"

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
const RUST_COLORS = ["#f97316", "#ea580c", "#f59e0b", "#ef4444"];

const CARD_GLOW =
  "color-mix(in oklch, var(--color-foreground) 8%, transparent)";

// Grid placement of the four arguments: the first holds the figure, the last
// fills the row it would otherwise leave half empty.
const ARGUMENT_LAYOUT = [
  "md:col-span-2 lg:col-span-1 lg:row-span-2",
  "",
  "",
  "md:col-span-2",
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

// The bento's icons, in the colour of the text around them on both themes
// (BentoCard draws its icon in a fixed neutral-700, lost on dark).
function tinted(Icon: typeof PackageIcon) {
  function TintedIcon({ className }: { className?: string }) {
    return <Icon aria-hidden="true" className={cn(className, "text-foreground/75")} />;
  }
  return TintedIcon;
}

// BentoCard's description is neutral-400, too faint on white: muted text instead.
const BENTO_CARD = "[&_h3+p]:text-muted-foreground [&_h3+p]:text-sm";

export default async function HomePage() {
  const example = await highlightCode(EXEMPLE, "rust");

  return (
    <div className="flex flex-1 flex-col overflow-x-clip">
      {/* Hero: dots and warm rays behind, the aurora on "Rust". */}
      <section className="relative isolate overflow-hidden border-grid">
        <DotPattern
          width={20}
          height={20}
          cr={1}
          className="-z-10 text-foreground/15 [mask-image:radial-gradient(ellipse_at_center,white,transparent_70%)]"
        />
        <HeroRays />
        <div className="flex flex-col items-center gap-3 px-6 py-12 text-center md:py-16 lg:py-20 xl:gap-4">
          <FadeIn>
            {/* One capsule: the release, then the three systems it targets. */}
            <Link
              href="/changelog"
              className="group inline-flex max-w-full items-center rounded-full border border-border bg-background/70 p-1 text-xs shadow-sm backdrop-blur-sm transition-colors hover:border-foreground/20 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
            >
              <span className="rounded-full bg-orange-500/10 px-2.5 py-1 font-mono font-medium text-orange-600 ring-1 ring-orange-500/20 ring-inset dark:text-orange-400">
                v{RUSTX_VERSION}
              </span>
              <ul
                aria-label="Targets"
                className="flex items-center gap-3 px-3 text-muted-foreground"
              >
                {OS.map((os) => (
                  <li key={os.os} className="flex items-center gap-1.5">
                    <Image
                      alt=""
                      src={os.logo}
                      height={16}
                      width={16}
                      className="size-4 rounded-full ring-1 ring-border"
                    />
                    <AnimatedShinyText className="mx-0 text-muted-foreground dark:text-muted-foreground">
                      {os.os}
                    </AnimatedShinyText>
                  </li>
                ))}
              </ul>
              <ArrowRight
                aria-hidden
                className="mr-1.5 size-3.5 text-muted-foreground transition-transform group-hover:translate-x-0.5 motion-reduce:transition-none"
              />
            </Link>
          </FadeIn>
          <FadeIn delay={0.08}>
            <PageHeaderHeading>
              Native software, written in{" "}
              <AuroraText colors={RUST_COLORS}>Rust</AuroraText>, drawn by its
              own engine.
            </PageHeaderHeading>
          </FadeIn>
          <FadeIn delay={0.16}>
            <PageHeaderDescription className="text-muted-foreground">
              Pages in{" "}
              <code className="font-mono">
                <FileName>.rsx</FileName>
              </code> — the syntax of
              JSX, the language of Rust —, a state made of{" "}
              <code className="font-mono">let mut</code>, routes by folders, and
              npm libraries usable from tags. There is no JavaScript to write.
            </PageHeaderDescription>
          </FadeIn>
          <FadeIn delay={0.24}>
            <div className="flex flex-wrap items-center justify-center gap-3 pt-2">
              <ShimmerLink href="/docs/getting-started/installation">
                Get started
              </ShimmerLink>
              <HoverLink href="/showcase">See the showcase</HoverLink>
            </div>
          </FadeIn>
        </div>
      </section>

      {/* A band of real feature names, moving with the scroll. */}
      <section
        aria-label="Features, each documented"
        className="border-t border-grid py-6"
      >
        <FeatureVelocity rows={FEATURES} />
      </section>

      {/* The four arguments: magic cards, the beam diagram, one border beam. */}
      <section className="border-t border-grid px-4 py-12 lg:py-16">
        <FadeIn>
          <OneProcessHeading className="mb-8 px-2" />
        </FadeIn>
        <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
          {ARGUMENTS.map((argument, i) => (
            <FadeIn
              key={argument.titre}
              delay={0.06 * i}
              className={ARGUMENT_LAYOUT[i]}
            >
              <div className="relative h-full rounded-2xl">
                <MagicCard
                  className="h-full rounded-2xl [&>div:last-child]:h-full"
                  gradientColor={CARD_GLOW}
                  gradientFrom="#f97316"
                  gradientTo="#f59e0b"
                >
                  <div className="flex h-full flex-col gap-2 p-6">
                    <h3 className="font-mono text-sm font-medium tracking-tight">
                      {argument.titre}
                    </h3>
                    <p className="text-sm text-muted-foreground">
                      {argument.texte}
                    </p>
                    {i === 0 && <ArchitectureBeam className="mt-auto pt-6" />}
                  </div>
                </MagicCard>
                {i === 0 && (
                  <BorderBeam
                    size={80}
                    duration={8}
                    colorFrom="#f97316"
                    colorTo="#f59e0b"
                  />
                )}
              </div>
            </FadeIn>
          ))}
        </div>
      </section>

      {/* One sentence, revealed by the scroll, over a few sparks. */}
      <section className="relative isolate border-t border-grid">
        <RevealParticles />
        <RevealSentence text={NO_WEBVIEW} />
      </section>

      {/* What is in it: a bento of four, each with one moving background. */}
      <section className="border-t border-grid px-4 py-12 lg:py-16">
        <FadeIn className="mb-8 flex flex-col gap-2 px-2">
          <h2 className="text-2xl font-semibold tracking-tight md:text-3xl">
            What is in the box
          </h2>
          <TypedWords lead="From a .rsx page:" words={SYSTEM_PAGES} />
        </FadeIn>
        <BentoGrid className="auto-rows-[26rem] lg:auto-rows-[24rem]">
          <BentoCard
            name="npm libraries from tags"
            description="A package.json, an npm install, and a capitalized tag is resolved at run time. These are the packages of the example applications, which run headless in the native engine in CI."
            href="/docs/javascript-libraries/compatibility"
            cta="What is measured"
            Icon={tinted(PackageIcon)}
            className={cn("col-span-3 lg:col-span-2", BENTO_CARD)}
            background={
              <div className="absolute inset-x-0 top-6">
                <LibraryMarquee />
              </div>
            }
          />
          <BentoCard
            name="Next to what you use"
            description="Rust for the program; React, TypeScript and Tailwind for the libraries you choose; Linux, Windows and macOS as targets."
            href="/docs/javascript-libraries"
            cta="JavaScript libraries"
            Icon={tinted(LayersIcon)}
            className={cn("col-span-3 lg:col-span-1", BENTO_CARD)}
            background={
              <div className="absolute inset-x-0 top-0 flex h-[15rem] justify-center pt-2 [mask-image:linear-gradient(to_bottom,black_70%,transparent)]">
                <TechCloud />
              </div>
            }
          />
          <BentoCard
            name="One frame, step by step"
            description="Events, style, layout, raster, present: one thread, and no frame at all while nothing changes."
            href="/docs/getting-started/performance"
            cta="Performance"
            Icon={tinted(GaugeIcon)}
            className={cn("col-span-3 lg:col-span-1", BENTO_CARD)}
            background={
              <div className="absolute inset-x-4 top-4 h-[14rem] overflow-hidden [mask-image:linear-gradient(to_bottom,black_70%,transparent)]">
                <FrameList />
              </div>
            }
          />
          <BentoCard
            name="What the web cannot do"
            description="A page cannot read the clipboard when it wants to, nor open a dialog that returns a path, nor place an icon next to the clock. rustx-os does, and each module answers supported() before anything is asked of it."
            href="/docs/the-system"
            cta="Clipboard, dialogs, tray, shortcuts"
            Icon={tinted(AppWindowIcon)}
            className={cn(
              "col-span-3 lg:col-span-2 lg:[&>div:nth-child(2)]:pr-[50%]",
              BENTO_CARD
            )}
            background={
              <div className="absolute inset-x-0 top-0 h-[15rem] [mask-image:linear-gradient(to_bottom,black_75%,transparent)] lg:inset-y-0 lg:right-0 lg:left-auto lg:h-full lg:w-1/2 lg:[mask-image:none]">
                <SystemOrbit className="h-full md:h-full" />
              </div>
            }
          />
        </BentoGrid>
      </section>

      {/* Measurements: the retro grid behind, one neon card for the lead number. */}
      <section className="relative isolate overflow-hidden border-t border-grid px-4 py-12 lg:py-16">
        <MeasureGrid />
        <FadeIn className="mb-8 flex flex-col gap-2 px-2">
          <h2 className="text-2xl font-semibold tracking-tight md:text-3xl">
            Measured, not promised
          </h2>
          <p className="max-w-2xl text-sm text-muted-foreground">
            Release builds on a 4-core Linux laptop, from the repository&apos;s
            own benchmarks. One machine and one application each: the pages
            linked below say how to measure them again.
          </p>
        </FadeIn>
        <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-4">
          {/* content/docs/getting-started/performance.mdx, "Latency":
              click to screen, median of 20 clicks on counter-rustx (0.7). */}
          <FadeIn className="md:col-span-2 lg:col-span-1 lg:row-span-2">
            <NeonGradientCard
              borderRadius={16}
              neonColors={{ firstColor: "#f97316", secondColor: "#f59e0b" }}
              className="[&>div]:bg-card dark:[&>div]:bg-card"
            >
              <div className="flex h-full flex-col justify-between gap-6">
                <p className="text-sm font-medium text-muted-foreground">
                  From a click to the screen
                </p>
                <Measure
                  value={1.9}
                  decimalPlaces={1}
                  unit="ms"
                  className="text-6xl font-semibold"
                />
                <p className="text-xs text-muted-foreground">
                  Median of 20 clicks: the frame, the raster and the present.
                  The screen&apos;s own refresh comes on top, for every program
                  alike.
                </p>
              </div>
            </NeonGradientCard>
          </FadeIn>
          {/* content/docs/the-system/camera-and-microphone.mdx (59.6–60.2
              pictures a second, 1280×720 at 60, a real window on a 60 Hz
              screen) and getting-started/media.mdx ("60 pictures a second
              from a 60 fps source"). */}
          <FadeIn delay={0.05} className="rounded-2xl border border-border bg-background/80 p-6 backdrop-blur-sm">
            <Measure value={60} unit="pictures a second" className="text-4xl font-semibold" />
            <p className="mt-2 text-xs text-muted-foreground">
              A 1280×720 test pattern at 60 fps, shown in a window on a 60 Hz
              screen through <code className="font-mono">rustx::frame</code>.
            </p>
          </FadeIn>
          {/* content/docs/getting-started/rich-text.mdx, "How fast":
              in 10,000 paragraphs, 1.1 to 1.4 ms from the key to the image. */}
          <FadeIn delay={0.1} className="rounded-2xl border border-border bg-background/80 p-6 backdrop-blur-sm">
            <Measure
              value={1.4}
              decimalPlaces={1}
              prefix="1.1–"
              unit="ms"
              className="text-4xl font-semibold"
            />
            <p className="mt-2 text-xs text-muted-foreground">
              A key typed in a rich-text document of 10,000 paragraphs, to the
              painted image.
            </p>
          </FadeIn>
          {/* content/docs/getting-started/performance.mdx, "The numbers":
              memory (RSS) once shown, the counter, native-core. */}
          <FadeIn delay={0.15} className="rounded-2xl border border-border bg-background/80 p-6 backdrop-blur-sm">
            <Measure
              value={26.9}
              decimalPlaces={1}
              unit="MB"
              className="text-4xl font-semibold"
            />
            <p className="mt-2 text-xs text-muted-foreground">
              Resident memory of the benchmark counter once its window is
              shown, with no JavaScript engine compiled in.
            </p>
          </FadeIn>
          {/* content/docs/getting-started/performance.mdx, "Scrolling and
              animation" (now) and "Three more things keep a frame on time",
              each against its 16.6 ms frame at 60 Hz. */}
          <FadeIn
            delay={0.2}
            className="grid grid-cols-1 gap-6 rounded-2xl border border-border bg-background/80 p-6 backdrop-blur-sm sm:grid-cols-3 md:col-span-2 lg:col-span-3"
          >
            <FrameShare ms={0.63} label="Scrolling a list by 40 px" />
            <FrameShare
              ms={0.45}
              label="A spinner over 1,500 cards: the resolve step"
            />
            <FrameShare
              ms={6.9}
              label="A theme switch over 9,000 elements: style, on 4 cores"
            />
          </FadeIn>
        </div>
        <FadeIn className="mt-8 flex justify-center">
          <ShinyLink href="/docs/getting-started/performance">
            How it was measured
          </ShinyLink>
        </FadeIn>
      </section>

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
            softbuffer, which support all three; CI runs it on Linux, and
            nobody has run it on Windows or a Mac yet.
          </p>
          <HoverLink href="/docs/the-system/platforms">
            Written is not run
          </HoverLink>
        </FadeIn>
      </section>

      {/* Live numbers from GitHub and crates.io; absent when none answered. */}
      <CommunityStrip />

      {/* The last call: the warp tunnel behind, sparkles on the heading. */}
      <section className="relative isolate overflow-hidden border-t border-grid px-4 py-20 lg:py-28">
        <CtaWarp />
        <FadeIn className="mx-auto flex max-w-xl flex-col items-center gap-5 rounded-2xl border border-border bg-background/85 px-6 py-10 text-center backdrop-blur-sm">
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
