---
name: Aru
description: A station departure board for one person's day, hanging from the top of a Windows screen.
colors:
  housing: "#0b0b0c"
  panel: "#141416"
  panel-2: "#1b1b1e"
  panel-3: "#232327"
  rule: "#26262b"
  rule-2: "#34343a"
  ink: "#ececee"
  ink-hi: "#ffffff"
  ink-2: "#a8a8b0"
  ink-3: "#85858e"
  amber: "#ffb23f"
  amber-wash: "rgba(255, 178, 63, 0.1)"
  amber-ink: "#1a1206"
  led-off: "#261e15"
  danger: "#ff7a6b"
  danger-wash: "rgba(255, 122, 107, 0.12)"
  focus: "#ffd089"
typography:
  figure:
    fontFamily: "Segoe UI Variable Display, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "28px"
    fontWeight: 600
    lineHeight: 1.1
    letterSpacing: "-0.02em"
    fontFeature: "tnum"
  headline:
    fontFamily: "Segoe UI Variable Display, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "20px"
    fontWeight: 600
    lineHeight: 1
    letterSpacing: "-0.01em"
  title:
    fontFamily: "Segoe UI Variable Display, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: 1.3
  body:
    fontFamily: "Segoe UI Variable Text, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.4
    fontFeature: "tnum"
  small:
    fontFamily: "Segoe UI Variable Text, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.4
  label:
    fontFamily: "Segoe UI Variable Text, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 600
  code:
    fontFamily: "Cascadia Mono, Consolas, monospace"
    fontSize: "12px"
    fontWeight: 400
rounded:
  micro: "4px"
  r-1: "6px"
  r-2: "10px"
  r-3: "14px"
  round: "50%"
spacing:
  hair: "2px"
  xs: "6px"
  sm: "8px"
  md: "10px"
  bay: "14px"
  lg: "16px"
  view: "24px"
components:
  button:
    backgroundColor: "{colors.panel-2}"
    textColor: "{colors.ink}"
    rounded: "{rounded.r-1}"
    height: "30px"
    padding: "0 12px"
  button-hover:
    backgroundColor: "{colors.panel-3}"
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.housing}"
    rounded: "{rounded.r-1}"
    height: "30px"
    padding: "0 12px"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.ink-2}"
    rounded: "{rounded.r-1}"
    height: "30px"
    padding: "0 12px"
  button-small:
    height: "26px"
    padding: "0 9px"
    typography: "{typography.small}"
  icon-button:
    backgroundColor: "transparent"
    textColor: "{colors.ink-2}"
    rounded: "{rounded.r-1}"
    size: "30px"
  field:
    backgroundColor: "{colors.housing}"
    textColor: "{colors.ink}"
    rounded: "{rounded.r-1}"
    height: "30px"
    padding: "0 10px"
  segmented-option-on:
    backgroundColor: "{colors.panel-3}"
    textColor: "{colors.ink}"
    rounded: "{rounded.micro}"
    height: "24px"
    padding: "0 10px"
  bay:
    backgroundColor: "{colors.panel}"
    rounded: "{rounded.r-2}"
    padding: "12px 14px"
  dock-button:
    backgroundColor: "transparent"
    textColor: "{colors.ink-3}"
    rounded: "{rounded.r-1}"
    size: "32px"
  dock-button-on:
    textColor: "{colors.ink}"
  rail-button:
    backgroundColor: "transparent"
    textColor: "{colors.ink-2}"
    rounded: "{rounded.r-1}"
    height: "34px"
    padding: "0 10px"
  rail-button-on:
    backgroundColor: "{colors.panel-2}"
    textColor: "{colors.ink}"
---

# Design System: Aru

## Overview

**Creative North Star: "The Departure Board"**

Aru is a station departure board for one person's day. A matte black housing hangs from the top edge of the screen; live readings roll past on it in amber dot-matrix LED, and everything else is quiet grey Segoe UI on charcoal. The board is a working instrument, dense enough to use all day, with no glass, no gradients on surfaces, and no second brand hue.

The notch grows in place, hanging from the screen edge: a pill (240x30) running a rotating LED ticker, a peek (420x76) for alerts, and an open board (820x448) with a 44px header strip, a scrolling body, and a 44px row of panel icons. When the notch sits beside Numa (left or right position), the open board adds a 30px top strip that keeps the 240px pill in place above the board. The shipped sizes differ from the direction contract (pill 220x34, board 820x420); the build is the record. The main window is a 36px title bar over a 196px rail and a view area, separated by hairlines.

Imagery provenance: none generated. Album art and emoji come from the OS and the user's data; icons are Lucide line SVGs, or one of three Phosphor styles picked in Settings › Look. Import them from `src/ui/icons`, never straight from Lucide; `scripts/icons.mjs` adds a new one.

**Key Characteristics:**
- Matte black housing, three stepped charcoal panels, hairline 1px rules.
- Amber means live now or chosen, nothing else.
- Hand-made 5x7 dot-matrix LED canvas for readouts; Segoe UI Variable for all other text.
- Flat surfaces; depth comes from tonal steps and rules, with shadow only where the housing floats over other apps.
- Small radii (6/10/14px), compact 30px control height.

## Colors

A near-black neutral ladder with one amber voice for live readings and one quiet status hue.

### Primary
- **Platform Amber** (amber): the LED-on colour and the only accent, kept for what is live right now. Lit readouts, meter segments, unread counts and dots, the calendar now-line and today, the live event outline, today's heatmap cell, the pill lamp, alert icons.
- **Amber Wash** (amber-wash): the tint behind a calendar event that is happening now. Controls never use it.
- **Amber Ink** (amber-ink): text on amber (the live tag).

### Neutral
- **Matte Housing** (housing): window and notch shell ground; also the inset ground of fields, segmented controls and switches.
- **Charcoal Panel** (panel), **Panel 2** (panel-2), **Panel 3** (panel-3): three tonal steps. Panel is a bay or card at rest; Panel 2 is hover and the selected row; Panel 3 is button hover, the lit segmented option, meter tracks.
- **Hairline** (rule) and **Hairline Strong** (rule-2): 1px separators and control borders.
- **Ink** (ink), **Ink 2** (ink-2), **Ink 3** (ink-3): primary text, secondary text, labels and resting icons, tertiary text (placeholders, dates, guide words, unknown readings shown as grey "--"). Chosen state in controls is Ink: the primary button ground, the selected tab, segment and dock icon, the switch thumb, links.
- **Dark Lamp** (led-off): the unlit dots of every LED sign and unlit meter segments, so the matrix is always visible.

### Status
- **Signal Red** (danger): errors, destructive buttons, meter segments past the hot threshold. **Danger Wash** grounds error notices.
- **Focus** (focus): the 2px focus-visible outline, a paler amber so it reads against lit amber.

### Named Rules
**The Live Only Rule.** Amber marks what is live now (readings, unread, now, today). Chosen state, headings, controls and resting icons are Ink, never amber. Money in and out is told apart by arrows and signs, not colour.

**The Lamp Stays In Rule.** An LED sign always draws its unlit dots in Dark Lamp; a reading that is off or unknown shows grey or "--", never an empty canvas.

## Typography

**Display Font:** Segoe UI Variable Display (with Segoe UI, system-ui)
**Body Font:** Segoe UI Variable Text (with Segoe UI, system-ui)
**Readout Face:** the hand-made 5x7 LED dot-matrix (canvas, `src/lib/ledfont.ts`)
**Mono:** Cascadia Mono (with Consolas), only for raw text: OAuth client fields, snippet shortcuts, code.

**Character:** one native grotesque throughout, set small and tight, beside a mechanical dot-matrix that carries every number worth glancing at.

### Hierarchy
- **Figure** (600, 28px, 1.1, -0.02em, tabular): large money figures in the main window.
- **Headline** (600, 20px, 1, -0.01em): the main window view title. Message subjects step up to 22px/1.25.
- **Title** (600, 14px, 1.3): board header panel name, empty-state titles, card titles (13-18px range).
- **Body** (400, 13px, 1.4): default text; tabular numerals globally.
- **Small** (400, 12px): the workhorse secondary size: guide words, dates, snippets, small buttons, segmented options.
- **Label** (600, 12px, sentence case, Ink 2; 13px for main-window section heads): a bay or column heading that stands on its own. Never uppercase, never stacked above a title as a kicker.
- **Code** (Cascadia Mono 400, 12px): raw strings people type exactly.
- **LED readouts**: 7 dots tall; dot pitch sets the size (2-2.4px in the pill and wordmark, 2.6-3px in compact bays, 4-5px for primary readings, 7px for the weather temperature).

### Named Rules
**The Readout Rule.** Live numbers (percentages, timers, counts, money in the notch, the ticker) render on the LED canvas. Prose, names and controls never do.

**The One Family Rule.** One UI face at a time: Segoe UI Variable, or the one picked in Settings › Look (Geist, Figtree, Atkinson Hyperlegible Next). Each of those is scaled to Segoe UI's width (`src/styles/fonts.css`), so layouts are still drawn for Segoe UI. Display and text optical sizes are the only split.

## Layout

The notch is a fixed-size housing centered (or offset beside Numa) at the top edge; its size animates between states over 320ms on the expo-out ease, never via scale. The open board is a three-row grid (44px head, scrolling body padded 14px 16px, 44px icon row) separated by hairlines. Board content sits in bays on grids with 8-10px gaps (Home: four columns, two rows).

The main window is a two-column grid (196px rail, fluid view) under a 36px title bar. Views open with a 60px head padded 0 24px, then hairline-separated regions; Inbox is three panes (200px accounts, 326-380px list, fluid reader). Settings is a 176px list of its groups beside one 760px column. Under 1120px the rail keeps only its icons (56px). Lists sorted by date (mail, transactions) sit under Ink 3 day headings; mail's stay in view while their rows scroll by. Spacing steps are 2, 6, 8, 10, 14, 16 and 24px; 2px is the gap between list rows and rail items. Long text caps at 44ch in empty states.

## Elevation & Depth

Flat by default. Depth is tonal: housing, then panel, panel-2 and panel-3, with 1px rules between regions. Shadow exists in three places only: the floating notch shell, overlays (the event card over a 50% black scrim), and lit lamps.

### Shadow Vocabulary
- **Housing float** (`0 10px 30px rgba(0,0,0,0.45), inset 0 -1px 0 rgba(255,255,255,0.03)`): the notch shell over other apps.
- **Overlay** (`0 24px 60px rgba(0,0,0,0.5)`): modal cards in the main window; `0 12px 40px rgba(0,0,0,0.5)` under large album art.
- **Lamp glow** (`0 0 5-6px` amber or red at 0.35-0.4 alpha): lit meter segments, live dots, the pill lamp.
- **Live outline** (`0 0 0 1px` amber): the calendar event happening now.

### Named Rules
**The Lit Glow Rule.** Glow belongs to light sources (LED dots, lamps, lit segments). Panels and buttons never glow.

## Shapes

Small, consistent corners: 6px on controls, rows and dock buttons; 10px on bays, tiles and album art; 14px on the board housing's bottom corners and modal cards. The notch is squared at the top where it meets the screen edge and rounded only at the bottom (12px pill, 18px peek, 14px board). 4px for tags, segmented options and the battery chip; circles for lamps, dots and the switch thumb. Borders are always 1px solid hairlines; the only dashed border is the file dropzone.

## Components

### Buttons
- **Shape:** gently squared (6px), 30px tall, 0 12px padding, 500 weight; small variant 26px, 12px text.
- **Default:** Panel 2 ground, Hairline Strong border, Ink text. Hover steps to Panel 3; press nudges down 1px; disabled at 45% opacity.
- **Primary:** Ink ground and border, Housing text at 600; hover lifts to Ink High (ink-hi, white). One per view at most, for the committing action.
- **Ghost:** transparent, Ink 2 text, Panel 2 on hover.
- **Danger:** Signal Red text; hover adds Danger Wash and a red border.
- **Icon button:** 30px square (38px large), transparent, Ink 2; `on` state sits on Panel 3 with an Ink icon.

### Segmented control and switch
- **Segmented:** Housing inset with Hairline border and 2px padding; options 24px, 12px text; the chosen option sits on Panel 3 with Ink text.
- **Switch:** 34x20 inset track; on fills with Panel 3, Ink 3 border, Ink thumb slid 14px on the expo-out ease.

### Bays (cards)
- **Corner Style:** 10px.
- **Background:** Charcoal Panel; clickable bays step to Panel 2 with a Hairline Strong border on hover.
- **Shadow Strategy:** none (see Elevation).
- **Border:** 1px Hairline.
- **Internal Padding:** 12px 14px, with an optional Label heading 6px above the content.
- **Home board:** the notch Home groups its bays as one ruled board: 1px Hairline gaps on a single rounded frame, bays square-cornered inside it.

### Inputs / Fields
- **Style:** 30px, Housing ground (inset darker than the panel), 1px Hairline Strong, 6px radius, Ink 3 placeholder, Ink caret.
- **Focus:** border shifts to Ink 3; keyboard focus everywhere else draws the 2px Focus outline at 2px offset.
- **Error:** shown as a Notice (Danger Wash ground, pale red text), not a red field.

### Navigation
- **Bottom row (notch):** a centered row of 44x36px buttons with 20px icons, Ink 3 at rest, Panel 2 on hover; the current panel's icon is Ink with a 12x2px Ink bar under it. It holds 13 panels unless the user pins others; past 18 the buttons shrink and icons drop to 17px. **More** ends the row: pointing at it (or a tap, click or Enter) lifts the other panels over the body as a second line, eight across, icon above name, so every panel is one click away. Icons are draggable along the row and in and out of More: past 5px of travel the icon lifts onto a 44px raised tile under the pointer, a Panel 2 slot marks where it lands, neighbours glide to their new places in 250ms, and the tile settles into the slot in the same time. A new panel starts behind More, never in the row. A 5px amber lamp sits on an icon whose panel has something live (an agent waiting, a timer running, a sound playing), and on More when that panel is behind it. An apps button opens an eight-column tile grid; the chosen tile gets an Ink 3 border and Ink icon.
- **Rail (main window):** 34px rows with 17px icons, Ink 2; hover on Panel, current on Panel 2 with Ink text and icon and a 2px Ink bar at its left; unread counts in amber 12px/700 (live).

### Colour wave (opt-in exception)
The one place colour beyond amber and red is allowed, because people asked for it and switch it on themselves (`notch.wave`, off by default). Rivers of amber, coral, pink, violet, blue and cyan flow round the inside of the housing's rim, like water along a bank. The layer sits under every face, so readings, bays and controls always paint over it and keep every rule above; it shows only in the dark margins. Two conic layers turn against each other on the compositor: smoothly while the notch is in use, in slow steps (2 frames a second) at rest; reduced motion holds them still, and they fade out while the housing grows or folds.

### LED sign (signature)
A canvas dot-matrix sign, 7 dots tall, every dot drawn (lit dots amber with a soft halo, unlit in Dark Lamp). Text that overflows crawls left one column at a time with a 1.2s pause per pass; with reduced motion it holds still. Effects beyond static and scroll (bounce, wave, sparkle, pulse, rainbow) belong to the user's own message sign in the Write panel, not to system readouts.

### Meter
A row of short LED segments (8px tall, 2px gaps, default 20 segments): lit segments amber with a lamp glow, red past the hot threshold (90 by default), unlit in Dark Lamp.

## Do's and Don'ts

### Do:
- **Do** render live numbers on the LED canvas with its unlit dots showing.
- **Do** keep amber for live state only: readings, unread, now, today.
- **Do** separate regions with 1px Hairline rules and tonal panel steps instead of shadows.
- **Do** keep controls at 30px (26px small) with 6px corners.
- **Do** hang the notch from the top edge: square top, rounded bottom, size changes animated on the 320ms expo-out ease.
- **Do** honour reduced motion: LED signs stop crawling and transitions collapse.

### Don't:
- **Don't** use dark glass, blur, or a purple or blue accent; the board is matte and amber.
- **Don't** add a second accent hue; Signal Red is status only. (The opt-in Colour wave is the one exception, and only in the housing's margins.)
- **Don't** colour static headings, decoration or resting icons amber.
- **Don't** put prose, names or controls on the LED canvas.
- **Don't** put a small uppercase label above a heading as a kicker; the Label role is the heading for its bay.
- **Don't** give panels, bays or buttons a glow or drop shadow; only overlays and the floating housing cast shadow.
