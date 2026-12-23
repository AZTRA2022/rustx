import Image from "next/image";
import Link from "next/link";

import { siteConfig } from "@/lib/config";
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
import { MagicCard } from "@/components/magicui/magic-card";
import { ArchitectureBeam } from "@/components/home/architecture-beam";
import { FadeIn } from "@/components/home/fade-in";
import { InstallTerminal } from "@/components/home/install-terminal";
import { HoverLink, ShimmerLink } from "@/components/home/link-buttons";
import windows_logo from "@/assets/windows.webp";
import linux_logo from "@/assets/linux.webp";
import apple_logo from "@/assets/apple.webp";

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
    os: "MacOS",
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

export default async function HomePage() {
  const example = await highlightCode(EXEMPLE, "rust");

  return (
    <div className="flex flex-1 flex-col overflow-x-clip">
      <section className="relative isolate overflow-hidden border-grid">
        <DotPattern
          width={20}
          height={20}
          cr={1}
          className="-z-10 text-foreground/15 [mask-image:radial-gradient(ellipse_at_center,white,transparent_70%)]"
        />
        <div className="flex flex-col items-center gap-3 px-6 py-12 text-center md:py-16 lg:py-20 xl:gap-4">
          <FadeIn>
            <ul className="flex flex-row flex-wrap justify-center gap-2">
              {OS.map((os) => (
                <li
                  className="flex flex-row items-center gap-2 rounded-full border border-border bg-surface px-3 py-1 font-mono text-xs"
                  key={os.os}
                >
                  <Image
                    alt=""
                    src={os.logo}
                    height={14}
                    width={14}
                    className="rounded-full"
                  />
                  <AnimatedShinyText className="mx-0 text-muted-foreground dark:text-muted-foreground">
                    {os.version} {os.os}
                  </AnimatedShinyText>
                </li>
              ))}
            </ul>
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
              Pages in <code className="font-mono">.rsx</code> — the syntax of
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

      <section className="border-t border-grid px-4 py-12 lg:py-16">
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
                    <h2 className="font-mono text-sm font-medium tracking-tight">
                      {argument.titre}
                    </h2>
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

      <section className="border-t border-grid px-4 py-12 lg:py-16">
        <div className="grid gap-10 lg:grid-cols-[minmax(0,1fr)_20rem]">
          <FadeIn className="flex min-w-0 flex-col gap-4">
            <div className="flex flex-col gap-1">
              <h2 className="text-xl font-semibold tracking-tight">
                A whole page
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

      <section className="border-t border-grid px-6 py-12">
        <FadeIn className="flex flex-col items-start gap-4">
          <h2 className="text-xl font-semibold tracking-tight">
            What the web cannot do
          </h2>
          <p className="max-w-2xl text-sm text-muted-foreground">
            A page cannot read the clipboard when it wants to, nor open a dialog
            that returns a path, nor place an icon next to the clock. This is
            what <code className="font-mono">rustx-os</code> does, and it is
            written in a page like the rest: each module answers{" "}
            <code className="font-mono">supported()</code> before anything is
            asked of it, and each thing registered with the system is a token
            that removes it when released.
          </p>
          <HoverLink href="/docs/the-system">
            Clipboard, dialogs, tray, shortcuts
          </HoverLink>
        </FadeIn>
      </section>
    </div>
  );
}
