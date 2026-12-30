import {
  Archivo as FontHeading,
  Geist_Mono as FontMono,
  Instrument_Serif as FontSerif,
  Inter as FontSans,
} from "next/font/google"

import { cn } from "@/lib/utils"

// Body text: Inter, a reading face at documentation sizes.
const fontSans = FontSans({
  subsets: ["latin"],
  variable: "--font-sans",
})

// Titles: Archivo, set wide (its width axis) and tight.
const fontHeading = FontHeading({
  subsets: ["latin"],
  variable: "--font-heading",
  axes: ["wdth"],
})

// Labels, code and the interface's small capitals.
const fontMono = FontMono({
  subsets: ["latin"],
  variable: "--font-mono",
  weight: ["400", "500", "600", "700"],
})

// One word in a title, in italics.
const fontSerif = FontSerif({
  subsets: ["latin"],
  variable: "--font-serif",
  weight: ["400"],
  style: ["italic"],
})

export const fontVariables = cn(
  fontSans.variable,
  fontHeading.variable,
  fontMono.variable,
  fontSerif.variable
)
