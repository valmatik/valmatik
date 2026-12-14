# ValMatik Brand Identity & Vector Logo Specification (`v1.2`)

**Enterprise B2B Financial Infrastructure & High-Performance Rust / WebAssembly Systems Engineering**

## 1. Monogram Geometry (`VM`)

The **ValMatik** emblem is a flat 2D Swiss-grid geometric monogram uniting **`V`** and **`M`** along a shared horizontal baseline and parallel stroke angles:

- **Left `V` Validation Checkmark (`#00D58A` Dark / `#10B981` Light):** Represents **ValMatik**, deterministic regulatory pass verification (`✓`), and the `ValMatik X-Ray` inspection beam.
- **Precision X-Ray Separation Cut:** A single parallel diagonal gap separates the ascending `V` arm from the left peak of `M`, preserving crisp legibility down to `16×16 px` favicons and VS Code activity-bar icons.
- **Right `M` Architecture (`#E2E8F0` Dark / `#0F172A` Light):** Represents the **16-Byte Bytecode Virtual Machine (`VM`)** and institutional financial engineering stability.

## 2. Official Color System

| Token Name | Hex | RGB | Primary Role |
| :--- | :--- | :--- | :--- |
| **Obsidian Core** | `#0B0F14` | `11, 15, 20` | Primary dark canvas, app icon tile, X-Ray source code editor |
| **Midnight Slate** | `#0F172A` | `15, 23, 42` | Light-mode `M` & wordmark, elevated dark cards & headers |
| **ValMatik Mint** | `#00D58A` | `0, 213, 138` | Dark-mode `V` checkmark, high-performance primary accent |
| **Validation Emerald** | `#10B981` | `16, 185, 129` | Light-mode `V` checkmark and semantic `PASS / Verified` UI states |
| **Arctic Ice** | `#E2E8F0` | `226, 232, 240` | Dark-mode `M` architecture and primary dark-theme typography |
| **System Slate** | `#64748B` | `100, 116, 139` | Secondary technical subtitles, borders, and muted metadata |
| **Violation Crimson** | `#E11D48` | `225, 29, 72` | Reserved exclusively for semantic `FAIL / Fatal` diagnostics |

## 3. Asset Inventory (`assets/brand/`)

- `logo-dark.svg` & `logo-light.svg` - Responsive horizontal GitHub README hero lockups (`<picture>` `prefers-color-scheme`).
- `icon-dark.svg`, `icon-dark-square.svg`, `icon-light.svg` - `1024×1024` standalone vector emblems.
- `icon-transparent-dark.svg` & `icon-transparent-light.svg` - Transparent-canvas vector marks for UI headers and documentation navbars.
- `social-preview-1280x640.png` - Official `1280×640` GitHub OpenGraph social preview card (`Settings → General → Social preview`).
- `icons/` - Pre-rendered `16×16`, `32×32`, `64×64`, `128×128` (VS Code Marketplace), `256×256`, `512×512` (GitHub Organization avatar), and `1024×1024` PNG icons.
- `variants/` - Clean C2PA-stripped vector geometry studies (`variant-1-common-base.svg`, `variant-2-steep-primary.svg`, `variant-3-continuous.svg`).
