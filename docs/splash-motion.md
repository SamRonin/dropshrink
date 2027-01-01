# Launch Splash Motion Architecture (v0.9.0)

DropShrink's launch splash uses a **Precision Compression** motion system built
around the immutable canonical DropShrink brand mark. Every layer is driven by
a single physical metaphor: **converge → lock → dissipate shockwave → serene hold**.

## Co-Design Workflow (OpenPencil + Popkorn)

The splash choreography is authored and maintained across two complementary
tools before landing as lightweight inline SVG + CSS inside the app:

| Tool | Responsibility | Output |
| --- | --- | --- |
| **OpenPencil** | Artboards, desktop hero lockup (`1280×720`), 5-keyframe storyboard, mobile portrait frames (`390×844` dark/light/reduced-motion), palette & timing token sheets | Design reference, SVG/PNG review frames |
| **Popkorn** | Pure vector kinetic mark on a **transparent `512×512` stage** (no background, no text captions, zero font warnings) | Exportable Lottie JSON, vector frames (`render_frames`) |
| **App Runtime** | `src/components/LaunchSplash.tsx` + `@keyframes` in `src/index.css` + zero-flash entry in `index.html` | Inline SVG + GPU-only CSS animations, zero extra npm deps |

### Keyframe Inspection Points

The 5 canonical storyboard/review timestamps (passed to `popkorn.render_frames`)
are:

`[0.0, 0.38, 0.82, 1.22, 1.9]` (seconds)

1. **`0.00s` — Ignition:** Squircle poised (`scale(0.90)`, `opacity: 0.22`), chevrons staged outward (`opacity: 0.22`), core seed & reticle lit so frame 0 is never blank.
2. **`0.38s` — Aperture Gather:** Rim trace & reticle arcs draw in; chevrons glide inward symmetrically at speed.
3. **`0.82s` — Compression Lock:** Chevrons seat at canonical coordinates (`>99.98%` travel); primary & echo shockwaves expand; core peaks `#9EFFEA` over inner halo; rim glint sweeps the squircle edge.
4. **`1.22s` — Brand Reveal:** All auxiliary rings/traces dissipate cleanly; canonical mark is razor-sharp; wordmark & localized tagline settle.
5. **`1.90s` — App Handoff:** Popkorn Lottie holds the pure canonical mark still (`1.28s–2.20s`). In-app splash overlay is mid-exit (`scale(1.018)`, `opacity: ~0.48`), revealing the already-mounted workspace underneath.

## Canonical Mark Preservation

The mark geometry is copied **verbatim** from `assets/logo-mark.svg` and
`src/components/BrandMark.tsx` (`viewBox="0 0 1024 1024"`):

- **Squircle tile:** `<rect x="0" y="0" width="1024" height="1024" rx="236" fill="#151A20" />`
- **4 chamfered inward chevrons (`#3DF9CA`):** Exact original `<path d="...">` coordinates around center `(512, 512)`.
- **Center rounded-square core:** `<rect x="446" y="446" width="132" height="132" rx="30" fill="#3DF9CA" />`

Clearance math guarantees zero clipping without a `<clipPath>`:
- Chevron approach offset: `±80` units in `1024`-space (`±25px` X/Y on the `512×512` Popkorn stage, `35.36px` diagonal glide), leaving `+9.82px` clearance inside the squircle rim at `t = 0`.
- Popkorn `1024 → 512` transform (`scale = 0.3125`, centered at `(256, 256)`) preserves round-trip coordinate error `≤ 0.00016` units.
- Reticle arcs (`r = 216px`), primary shockwave (`r = 140 → 234px`), echo ring (`r = 120 → 208px`), and radial aura (`r = 224px`) all fit cleanly inside `[0, 512]`.

## Beat Timing & Easing Summary

Three easing tokens govern the entire sequence (zero overshoot, zero idle float):

- **Arrival:** `cubic-bezier(0.22, 1, 0.36, 1)`
- **Lock:** `cubic-bezier(0.16, 1, 0.3, 1)`
- **Exit:** `cubic-bezier(0.4, 0, 0.2, 1)`

| Beat | Window | Summary | Easing |
| --- | --- | --- | --- |
| **1. Aperture Ignition** | `0.00s–0.44s` | Squircle `scale(0.90 → 1.00)`, rim trace `trim-end 0 → 100%`, 4 diagonal reticle arcs draw in + `scale(1.04 → 1.00)`, ambient aura wakes | `arrival` / `lock` |
| **2. Convergent Compression** | `0.18s–0.91s` | Pair A (`TL`+`BR`, `0.30s–0.88s`) & Pair B (`TR`+`BL`, `0.33s–0.91s`, `+0.03s` stagger) glide inward `±80u` (`±25px`); core condenses `scale(1.12 → 1.00)` with `#9EFFEA` lock flash & inner halo | `arrival` |
| **3. Impact Ring & Lock** | `0.74s–1.26s` | Primary shockwave (`0.78s–1.24s`), echo ring (`0.83s–1.26s`), and 20%-arc rim glint (`0.74s–1.24s`) trigger right as chevrons hit `>99%` lock | `lock` |
| **4. Brand Reveal & Hold** | `0.78s–1.70s` *(App)* / `1.28s–2.20s` *(Popkorn)* | Wordmark (`0.78s–1.22s`), tagline (`0.90s–1.28s`), progress hairline (`0.12s–1.70s`, `scaleX`), then calm static hold (`0.42s` app / `0.92s` Lottie) | `arrival` |
| **5. App Handoff** | `1.70s–2.08s` *(App only)* | Splash overlay exits `scale(1.00 → 1.035)` + `opacity: 1 → 0` (`380ms`), then unmounts cleanly | `exit` |

- **Total duration:** `2.08s` in app, `2.20s` in Popkorn Lottie export.
- **Skip duration:** `220ms` (`scale(1.00 → 1.028)` + `opacity: 1 → 0`, `exit` easing).

## Performance & GPU-Only Guardrails

- **Composited properties only:** `transform`, `opacity`, and SVG `stroke-dashoffset`. No layout-thrashing properties, no JavaScript `requestAnimationFrame` physics loop, no non-uniform scale or skew on brand geometry.
- **No `backdrop-blur` on the splash overlay:** Uses a solid `bg-ink-950` canvas plus a soft CSS `radial-gradient` aura to avoid mobile GPU stalls on Android WebView.
- **Zero extra runtime dependencies:** Implemented with inline SVG + CSS `@keyframes`; `package.json` is unchanged.
- **No persistent `transform` on `App`'s root container:** Keeps `position: fixed` dialogs, modals, and bottom sheets in the root viewport stacking context.
- **Parallel startup:** The real workspace remains mounted underneath the splash overlay (with `pointer-events-none` until dismissal) so `useTheme`, Tauri event listeners, and Android bridge hooks initialize during playback with zero added cold-start latency.

## Zero-Flash Entry & CSP Compliance

`src-tauri/tauri.conf.json` enforces:

```
script-src 'self';
style-src 'self' 'unsafe-inline';
```

- **No inline `<script>`** is used in `index.html` (`script-src 'self'` blocks inline scripts).
- A minimal inline `<style>` block in `index.html` (permitted by `style-src 'self' 'unsafe-inline'`) paints the initial surface color before JS/CSS bundles evaluate, preventing a white flash in Dark mode or dark flash in Light mode:
  - Default / Dark: `#09090b` (matches `--ink-950: 9 9 11`)
  - Light (`prefers-color-scheme: light` when not overridden with `data-theme="dark"`, or `data-theme="light"`): `#f3f4f6` (matches light `--ink-950: 243 244 246`)
- Rules are wrapped in `:where(...)` (specificity `0,0,0`) so `src/index.css` (`body { @apply bg-ink-950; }`, specificity `0,0,1`) and `useTheme.ts` (`data-theme` on `<html>`) always win cleanly after stylesheets load.
- **Zero external URLs or CDNs:** All fonts (`@fontsource/inter`, `@fontsource/vazirmatn`), icons, and animations are bundled offline.

## Theme & RTL/LTR Handling

Color tokens match `src/index.css`:

| Token Role | Dark (default) | Light (`data-theme="light"`) |
| --- | --- | --- |
| Splash canvas (`--ink-950`) | `#09090B` | `#F3F4F6` |
| Squircle / Chevrons / Core | `#151A20` / `#3DF9CA` | `#151A20` / `#3DF9CA` |
| Peak glint / core highlight | `#9EFFEA` | `#9EFFEA` |
| Reticle & shockwave stroke | `#3DF9CA` | `#0D9488` |
| Wordmark `Drop` / `Shrink` | `#F4F4F5` / `#3DF9CA` | `#13181D` / `#0D9488` |
| Tagline | `#A1A1AA` | `#3F3F46` |
| Progress track / fill | `rgba(255,255,255,0.08)` / `#3DF9CA` | `rgba(0,0,0,0.08)` / `#0D9488` |

- **RTL/LTR parity (`fa`, `en`, `ar`):** The `DropShrink` wordmark explicitly sets `dir="ltr"` so it reads cleanly in Persian and Arabic. The localized tagline reuses existing `t('app.tagline')` across all three locale files — zero extra i18n keys required.
- All mark motion is radially symmetric and isotropic, balancing identically in RTL and LTR.
- Compatible with `html.theme-switching` so instant theme flips never stutter.

## Accessibility, Reduced Motion & Skip Controls

- **`prefers-reduced-motion: reduce`:** Because `src/index.css` sets `animation-duration: 0.01ms !important` and `transition-duration: 0.01ms !important` globally under reduced motion, `LaunchSplash.tsx` drives the calm **`400ms`** lifecycle (`220ms` static mark display + `180ms` fade-out) with JS timers rather than CSS durations alone. Chevrons, core, and squircle stay statically seated at canonical coordinates with no shockwaves, reticle sweep, or scale motion.
- **Skip anytime:** Clicking/tapping anywhere on the overlay or pressing `Escape`, `Enter`, or `Space` immediately triggers the smooth `220ms` exit.
- **Plays once per mount:** A ref guard ensures `onComplete()` fires exactly once (never re-triggered by theme, language, or job updates). All timers and listeners are cleared on unmount for React 18 `StrictMode` safety.

## Re-Exporting Assets (Popkorn & OpenPencil)

### Popkorn (Lottie JSON / Verification Frames)
1. Open the DropShrink Popkorn workspace (`512×512`, **transparent** stage — no `:root` background, no caption text, no `//` comments, leading zero decimals like `0.5`).
2. Push the canonical scene (`popkorn-scene.css`) via `rewrite_scene` and run `render_frames` at `[0.0, 0.38, 0.82, 1.22, 1.9]` to verify zero clipping, canonical seated lock at `1.22s–2.20s`, and crisp stroke trims.
3. If the Lottie exporter warns on `radial-gradient` stops in `#aura-glow` or `#core-halo`, replace them with solid `fill: #3DF9CA` plus `filter: blur(36px)` / `blur(14px)` (both supported by Lottie).
4. Export the final transparent Lottie JSON for external/marketing use. The desktop/mobile app itself continues to render pure inline SVG + CSS to keep bundle size and CSP surface minimal.

### OpenPencil (Hero, Storyboard, Mobile & Token Sheets)
1. Open the DropShrink v0.9.0 splash page containing the three top-level frames:
   - `Splash Hero — Desktop Dark` (`1280×720`)
   - `Launch Motion Storyboard — 5 Keyframes` (horizontal 5-card sheet)
   - `Mobile Splash & Motion Tokens` (`3×` `390×844` mobile frames + palette/timing/easing card)
2. Keep the exact canonical paths from `assets/logo-mark.svg` intact on any edits and export review PNGs or SVGs directly from OpenPencil.
3. Never place external font CDNs or alter the canonical logo coordinates inside `assets/logo-mark.svg` or `src/components/BrandMark.tsx`.
