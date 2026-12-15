# ValMatik Brand Identity & Vector Logo Specification (`v1.3`)

**Official Slogan:** `A new era in e-invoice validation.`  
**Positioning:** Open-Source Financial Infrastructure & High-Performance Rust / WebAssembly Systems Engineering

## 1. Monogram Geometry (`VM`)

The **ValMatik** emblem is a flat 2D Swiss-grid geometric monogram uniting **`V`** and **`M`** along a shared horizontal baseline and parallel stroke angles:

- **Left `V` Validation Checkmark (`#00D58A` Dark / `#10B981` Light):** Represents **ValMatik**, deterministic regulatory pass verification (`✓`), and the `ValMatik X-Ray` inspection beam.
- **Precision X-Ray Separation Cut:** A single parallel diagonal gap separates the ascending `V` arm from the left peak of `M`, preserving crisp legibility across desktop and retina displays.
- **Right `M` Architecture (`#E2E8F0` Dark / `#0F172A` Light):** Represents the **16-Byte Bytecode Virtual Machine (`VM`)** and institutional financial engineering stability.

## 2. Mark Usage & Scaling Rules (Mandatory — Immutable Geometry)

**Never alter, thicken, or redraw the official `VM` polygon vertices.** Small-size sharpness is achieved through proper framing, balanced proportions, and browser layer isolation — not by distorting the mark:

| Context | Required Asset | Dimensions & Rules |
| :--- | :--- | :--- |
| **Web Navbars, Docs Headers & Admin Sidebar** | High-Res Lossless WebP (`mark-dark.webp` / `mark-light.webp`, `990×660 px`, `~7 KB`) rendered at 4× supersampling (`3960×2640`) from `mark-dark.svg` / `mark-light.svg` | Compact frameless lockup (`33×22 px` desktop, `30×20 px` compact sidebar / mobile) beside real HTML **Geist** (`700`, `19 px`, `-0.03em`) `ValMatik` wordmark (`~1.4×` cap-height balance). Guarantees smooth diagonal anti-aliasing on 1× Windows Chrome (bypassing GPU 4× MSAA) and ultra-sharp HD clarity at any zoom or retina DPI, cached `immutable`. Keep `backdrop-filter` isolated on `header::before`. |
| **App Icons, Favicons & Social Avatars** | `icon-dark.svg` / `icon-light.svg` / `icons/*.png` | `1024×1024` rounded-square tile for GitHub Org avatar (`512px`), LinkedIn profile, VS Code Marketplace (`128px`), `favicon.ico`, and `apple-touch-icon.png`. |
| **GitHub README / Light-Dark Lockups** | `logo-dark.svg` / `logo-light.svg` | Horizontal README hero lockups (`<picture>` `prefers-color-scheme`). |

## 3. Typography & Anti-Slop UI Discipline

- **Primary UI & Display Font:** Self-hosted **Geist** Variable (`font-weight: 100–900`, tight display tracking `-0.03em` to `-0.038em`).
- **Technical / Numeric Font:** Self-hosted **JetBrains Mono** with `font-variant-numeric: tabular-nums` for metrics, timestamps, XPath spans, and currency figures.
- **Default Theme:** **Dark-First** (`#0B0F14` Obsidian Core) with an instant 1-click Light Mode toggle (`#FFFFFF`).
- **No Decorative Chips or AI-Slop Pills:**
  - **Never** place rounded tinted version/status pills (`v1.0`, `BETA`, `NEW`, `ADMIN`) beside the `ValMatik` wordmark in navbars or sidebars. Use clean typography only (e.g., `ValMatik` or `ValMatik` + muted `Admin`).
  - **Never** use pulsing-dot green announcement pills in hero headers or decorative rounded pill badges for plain metadata. Use understated monospace eyebrow lines (`font-family: var(--mono); color: var(--muted)`).
  - Reserve semantic badges/chips strictly for functional validation states (`PASS`, `FAIL`, `WARNING`, `INFO`, CI status, and live data filters).
- **Zero Purple / Violet:** Strictly prohibited across marketing surfaces, syntax highlighters, charts, and Admin UI.

## 4. Official Color System

| Token Name | Hex | RGB | Primary Role |
| :--- | :--- | :--- | :--- |
| **Obsidian Core** | `#0B0F14` | `11, 15, 20` | Primary dark canvas, app icon tile, X-Ray source code editor |
| **Midnight Slate** | `#0F172A` | `15, 23, 42` | Light-mode `M` & wordmark, elevated dark cards & headers |
| **ValMatik Mint** | `#00D58A` | `0, 213, 138` | Dark-mode `V` checkmark, high-performance primary accent |
| **Validation Emerald** | `#10B981` | `16, 185, 129` | Light-mode `V` checkmark and semantic `PASS / Verified` UI states |
| **Arctic Ice** | `#E2E8F0` | `226, 232, 240` | Dark-mode `M` architecture and primary dark-theme typography |
| **System Slate** | `#64748B` | `100, 116, 139` | Secondary technical subtitles, borders, and muted metadata |
| **Violation Crimson** | `#E11D48` | `225, 29, 72` | Reserved exclusively for semantic `FAIL / Fatal` diagnostics |

## 5. Motion Signature (`ValMatik` First-Tab Intro)

- **Choreography (`~3.80s`, GSAP `3.15+` `CustomEase` + `SplitText` on a 2-pass 4× SSAA HTML5 `<canvas>`):**
  1. **`ValMatik`** (Geist `800`) and **`A new era in e-invoice validation.`** (JetBrains Mono) write in cleanly first from masked baselines (`0.16s–1.10s`).
  2. Right Arctic **`M`** (16-Byte VM) draws smoothly above the lockup (`1.08s–1.92s`, `source-in` composited against the exact unmodified `M` polygon at `4×` resolution and 2-pass downsampled `4× → 2× → 1×` onto a `1:1` device-pixel canvas at `clamp(180px, 24vw, 234px)` for 256-level smooth diagonals on Windows 1× displays).
  3. Left emerald **`V`** draws **last** as the final validation checkmark (`✓`) stamp (`1.86s–2.48s`, exact unmodified `V` polygon), followed by a `0.60s` stillness hold and a smooth upward curtain lift (`expo.inOut`) into the live hero.
- **Frequency & Accessibility:** Plays once per fresh browser tab (`sessionStorage`), never replays on in-tab navigation, pauses cleanly when the tab is backgrounded (`visibilitychange`), supports click/`Escape` instant skip and `?intro=1` replay, and disables automatically under `prefers-reduced-motion: reduce` and search/audit crawlers.
- **Open-Core License Boundary:** GSAP lives strictly in private `valmatik-web` — public `valmatik/valmatik` remains `100%` OSI `Apache-2.0 OR MIT`.

## 6. Asset Inventory (`assets/brand/`)

- `mark-dark.svg` & `mark-light.svg` — Tightly-cropped frameless vector marks (`652×436`) for crisp UI navbars, docs headers, and Admin lockups.
- `icon-dark.svg`, `icon-dark-square.svg`, `icon-light.svg` — `1024×1024` standalone square tile emblems for avatars and app launchers.
- `icon-transparent-dark.svg` & `icon-transparent-light.svg` — `1024×1024` transparent-canvas vector marks for slide decks and video overlays.
- `logo-dark.svg` & `logo-light.svg` — Responsive horizontal GitHub README hero lockups (`<picture>` `prefers-color-scheme`).
- `social-preview-1280x640.png` — Official `1280×640` GitHub OpenGraph social preview card (`Settings → General → Social preview`).
- `icons/` — Pre-rendered `16×16`, `32×32`, `64×64`, `128×128` (VS Code Marketplace), `256×256`, `512×512` (GitHub Organization avatar), and `1024×1024` PNG icons.
- `variants/` — Clean C2PA-stripped vector geometry studies (`variant-1-common-base.svg`, `variant-2-steep-primary.svg`, `variant-3-continuous.svg`).
