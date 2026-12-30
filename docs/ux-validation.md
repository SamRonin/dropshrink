# UX Validation & Usability Test Plan

Automated unit and integration tests prove internal correctness, not ease of use.
Use this plan before major releases to validate DropShrink's Simple/Advanced flows,
RTL/LTR clarity, and mobile ergonomics with real users.

## Participant Matrix (minimum 6 participants per cycle)

- **Casual users (3):** little or no knowledge of CRF, codecs, or bitrates.
- **Power users (3):** familiar with FFmpeg / video formats / target file sizes.
- Coverage across **Persian (RTL)** and **English (LTR)**, and both **Android** and **Desktop**.

## Core Task Scenarios

1. **First-time Compress:** Pick a video from Gallery/Downloads and compress it with defaults.
2. **Smaller vs Higher Quality choice:** Choose between *Balanced*, *Smaller file*, and *Higher quality* and explain the expected outcome before starting.
3. **Convert format:** Switch to *Convert format* and convert a video to `GIF` or `MP3`.
4. **Target size (Advanced Mode):** Enable *Advanced mode*, set target size to `10 MB`, and start encoding.
5. **Android Open-With / Share:** Open a video via system *Share / Open with → DropShrink*, confirm instant arrival (zero-copy when supported), background the app, and locate the saved file in `Download/DropShrink`.
6. **Recovery & Cancel:** Cancel an in-progress job, retry it, and verify error/status messages are understandable without reading logs.

## Target KPIs

| Metric | Target |
| --- | --- |
| Task completion rate (Tasks 1–3) | ≥ 95% without assistance |
| Median time from launch to compression start (Task 1) | ≤ 10 seconds |
| Users correctly identifying where outputs save | ≥ 90% |
| Users switching away/abandoning due to confusing settings | ≤ 5% |
| Error recovery success rate (Task 6) | ≥ 90% |

## Feedback & Iteration Loop

1. Record completion time, hesitation points, mis-taps (especially one-handed mobile reach), and misunderstood labels.
2. Group friction findings into *blocking*, *high*, and *polish* tiers.
3. Land targeted copy, layout, or default-flow improvements and re-run the affected tasks on at least 3 fresh participants before shipping.
