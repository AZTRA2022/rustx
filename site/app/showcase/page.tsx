import type { Metadata } from "next";

import {
  PageActions,
  PageHeader,
  PageHeaderDescription,
  PageHeaderHeading,
} from "@/components/page-header";
import promise1 from "@/assets/promise-1.webp";
import promise2 from "@/assets/promise-2.webp";
import promise3 from "@/assets/promise-3.webp";
import promise4 from "@/assets/promise-4.webp";
import promise5 from "@/assets/promise-5.webp";
import promise6 from "@/assets/promise-6.webp";
import promise7 from "@/assets/promise-7.webp";
import promise8 from "@/assets/promise-8.webp";
import agendaShot from "@/assets/agenda.webp";
import glassNotesShot from "@/assets/glass-notes.webp";
import remoteFilesShot from "@/assets/remote-files.webp";
import type { StaticImageData } from "next/image";
import { SquareArrowOutUpRight } from "lucide-react";

import { BlurFade } from "@/components/magicui/blur-fade";
import { BorderBeam } from "@/components/magicui/border-beam";
import { HexagonPattern } from "@/components/magicui/hexagon-pattern";
import { MagicCard } from "@/components/magicui/magic-card";
import { AnimatedTitle } from "@/components/showcase/animated-title";
import { FeaturedShot } from "@/components/showcase/featured-shot";
import { FlipName } from "@/components/showcase/flip-name";
import { GlareCard } from "@/components/showcase/glare-card";
import { ListEndBlur } from "@/components/showcase/list-end-blur";
import { RevealedShot } from "@/components/showcase/revealed-shot";
import { cn } from "@/lib/utils";
import { SHOWCASE_SUBMIT_URL } from "@/lib/giscus";
import { Button } from "@/components/ui/button";

export const metadata: Metadata = {
  title: "Showcase",
  alternates: { canonical: "/showcase" },
  description:
    "The applications of the repository: each exists to prove one thing, and says which.",
};

type Vitrine = {
  name: string;
  description: string;
  /** Absent when nothing inspired the app: the line is not rendered. */
  inpired_by?: { name: string; url: string };
  what: string;
  related: string[];
  image: StaticImageData;
};

const APPLICATIONS: Vitrine[] = [
  {
    name: "AI Agent Manager",
    description: "A software for deploy manage your AI agents.",
    inpired_by: { name: "Design Grid", url: "https://tiktok.com/@designgrid" },
    what: "Recharts JS, TailwindCSS, Geist Font, Lucide React, Supabase, LLM-Studio/Anthropic/OpenRouter API. Reqwest, Axum,Serde... All those are the dependencies has been used for build this app",
    related: ["Recharts", "Shadcn", "async fn main", "+ features"],
    image: promise1,
  },
  {
    name: "R Intelligent Data",
    description: "A full GUI for Databases Management",
    inpired_by: { name: "Design Grid", url: "https://tiktok.com/@designgrid" },
    what: " The power of shadcn tables & other components joined to Rust Git2 crate + Docker CLI + Kubernetes client, a controller runtime, a custom resource derive, and various tooling required for building applications or controllers that interact with Kubernetes.",
    related: ["Drag&Drop", "DevOps", "Shadcn UI", "Database", "Scale Up"],
    image: promise2,
  },
  {
    name: "Vault-Storage Secure",
    description: "Hyper Secret data storage",
    inpired_by: { name: "Design Grid", url: "https://tiktok.com/@designgrid" },
    what: "Cyber deck Font, TailwindCSS, QrCode crate. They were joined to give birth to this wonderfull projet. Btw his code is available on our public repo !",
    related: ["Encryption", "HyperFrames", "Algorithms"],
    image: promise3,
  },
  {
    name: "Monitor",
    description: "Remote Ressource App for Agents.",
    inpired_by: { name: "Design Grid", url: "https://tiktok.com/@designgrid" },
    what: "This is a remote hardware tracking desktop app, implemented by Claude Code to follow all the agents usages: CPU,GPU,RAM,ROM,NETWORK,TOKENS+ and alert a human on Email/Whatsapp .",
    related: ["Tasks", "Ressources", "Optimisation"],
    image: promise4,
  },
  {
    name: "MultiTask Hub",
    description: "Tracks & Solve orchestration problems.",
    inpired_by: { name: "Design Grid", url: "https://tiktok.com/@designgrid" },
    what: "This application exists to solve any problem that you can encouter while scaling many projects at the same time. Was built with SeaOrm-CLI -> Supabase, Git2 crate, std, Shadcn, Tailwind v4, Reqwest crate... ",
    related: ["Systemm", "Routes", "Advanced", "Orchestration"],
    image: promise5,
  },
  {
    name: "Utility Hub",
    description: "Management App for Tech & Fin Startups. ",
    inpired_by: { name: "Utility Hub", url: "https://utility-app.xyz" },
    what: "An Application tought for growing up business that allow the team to follow each path of the Startup: Tech ( Git,Slack like Chat, Webhooks,Email/Whatsapp/In-App notifications, Smart & AI powered Automations, Driver,...) | Financial: [ Html to Email or Whatsapp Invoice/quote/receipt, ...] -> [The Client], Auto & Omniscient AI ...Dependencies: Convex crate, OpenRouter, Recharts, Git2 crate, Lucide React, Shadcn...",
    related: ["Finance", "Tech", "AI Powered", "OpenRouter"],
    image: promise6,
  },
  {
    name: "Nemo Design",
    description: "3D Agents powered App.",
    inpired_by: { name: "Dribbble", url: "https://dribbble.com/" },
    what: "A desktop application build for edit 3D models , Blender like app, ameliorated by AI agents, like Opus/Kimi/Grok/Astra to perform designing operations. Used: ThreeJS, Shadcn, Ffmpeg, Rodio, OpenRouter, Chrono Crate....",
    related: ["ThreeJS", "Reqwest", "Ffmpeg", "OpenRouter"],
    image: promise7,
  },
  {
    name: "Altlassian Raw",
    description: "Tiny video editor app ffmpeg powered by.",
    inpired_by: { name: "Dribbble", url: "https://dribbble.com/" },
    what: "A tiny video editor for small, fast cuts, resize, colorize, AI edits, subtitling. This app was made with Ffmpeg, joined to some React UI components",
    related: ["ThreeJS", "Shadcn", "Ffmpeg", "OpenRouter"],
    image: promise8,
  },
  {
    name: "Glass Notes",
    description: "A note in a frosted-glass window.",
    what: "A frameless, see-through rustx window (transparent, blur_behind where the compositor can, as on KWin): the panel, its rounded corners and its tint are drawn by the page, with a formatting bar and an editable body. Only the rustx crate, on Blitz + Vello, or on rustx's own view engine with the `view` feature.",
    related: ["Frameless", "Transparency", "Blur behind", "Blitz + Vello"],
    image: glassNotesShot,
  },
  {
    name: "Fichiers",
    description: "A file explorer between the PCs of the local network.",
    what: "Remote Share: browse another machine, download from it, send files to one or several machines. Each copy serves its files over HTTP behind a six-digit pairing code and finds the others with UDP announcements on every active IPv4 interface. Rust: socket2, serde, serde_json, libc. Page: shadcn/ui (Radix), Recharts for the storage and activity charts, Lucide icons, Tailwind 4.",
    related: ["LAN", "HTTP", "UDP discovery", "Recharts", "Shadcn"],
    image: remoteFilesShot,
  },
  {
    name: "Agenda",
    description: "A professional calendar, stored on this machine.",
    what: "Month, week and day views, a mini calendar, an agenda list and event cards; every event is a real record in the application's data folder (events.tsv), created, edited, moved and deleted from the window. shadcn/ui (Radix), Magic UI and Lucide on Tailwind 4, assembled in Rust with rustx's js and parallel-paint features.",
    related: ["Calendar", "Local data", "Shadcn", "Magic UI"],
    image: agendaShot,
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

export default function ShowcasePage() {
  return (
    <div className="flex flex-1 flex-col">
      <PageHeader>
        <PageHeaderHeading>
          <AnimatedTitle>The showcase</AnimatedTitle>
        </PageHeaderHeading>
        <PageHeaderDescription>
          The applications of the repository serve as proof for the plans. Each
          exists for a specific reason, and says which: what matters is what
          each one demonstrates.
        </PageHeaderDescription>
        <PageActions>
          <Button asChild size="sm">
            <a
              href={SHOWCASE_SUBMIT_URL}
              target="_blank"
              rel="noopener noreferrer"
            >
              Submit your app
              <SquareArrowOutUpRight aria-hidden="true" />
              <span className="sr-only">(opens a GitHub issue form in a new tab)</span>
            </a>
          </Button>
        </PageActions>
      </PageHeader>

      <section className="relative isolate border-t border-grid px-4 pt-6 pb-8 sm:px-6 lg:pt-8">
        <HexagonPattern
          radius={36}
          gap={4}
          className="-z-10 fill-transparent stroke-foreground/10 [mask-image:linear-gradient(to_bottom,black,transparent_70%)]"
        />
        <div className="mx-auto grid w-full max-w-7xl gap-4 lg:grid-cols-2 lg:gap-6">
          {APPLICATIONS.map((application, index) => (
            <BlurFade
              key={application.name}
              inView
              delay={(index % 2) * 0.08}
              className={cn("min-w-0", STILL)}
            >
              <article className="relative h-full rounded-xl">
                <GlareCard className="rounded-xl">
                  <MagicCard {...CARD} className="h-full rounded-xl">
                    <div className="flex h-full flex-col gap-4 p-6 lg:p-8">
                      <header className="flex flex-col">
                        <div className="flex flex-row flex-wrap items-center gap-x-4 gap-y-1">
                          <FlipName name={application.name} />
                          <p className="text-sm text-muted-foreground">
                            {" "}
                            {application.description}{" "}
                          </p>
                        </div>
                        {application.inpired_by ? (
                          <p className="flex flex-row flex-wrap items-center gap-1 text-sm text-muted-foreground">
                            {" "}
                            Inpired by
                            <a
                              href={application.inpired_by.url}
                              className="flex flex-row items-center gap-1 underline-offset-4 hover:text-foreground hover:underline"
                            >
                              {application.inpired_by.name}
                              <SquareArrowOutUpRight
                                size={12}
                                aria-hidden="true"
                              />
                            </a>
                          </p>
                        ) : null}
                      </header>
                      {index === 0 ? (
                        <FeaturedShot
                          alt={application.name}
                          image={application.image}
                        />
                      ) : (
                        <RevealedShot
                          alt={application.name}
                          image={application.image}
                        />
                      )}
                      <p className="border-l-2 border-border pl-4 text-sm leading-relaxed text-muted-foreground">
                        {application.what}
                      </p>
                      <ul className="mt-auto flex flex-wrap gap-1.5 pt-2">
                        {application.related.map((mot) => (
                          <li
                            key={mot}
                            className="rounded-full border border-border bg-surface px-2.5 py-0.5 font-mono text-[0.7rem] text-muted-foreground"
                          >
                            {mot}
                          </li>
                        ))}
                      </ul>
                    </div>
                  </MagicCard>
                </GlareCard>
                {index === 0 ? (
                  <BorderBeam
                    size={120}
                    duration={10}
                    borderWidth={1.5}
                    colorFrom="var(--color-primary)"
                    colorTo="var(--color-muted-foreground)"
                  />
                ) : null}
              </article>
            </BlurFade>
          ))}
        </div>
        <ListEndBlur className="mt-8" />
      </section>
    </div>
  );
}
