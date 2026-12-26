# HomeCraft performance on Windows

These historical results cover the December 17, 2026 x64 Rust build
(`ab34877`). Performance may differ in newer releases. The executable
includes 1,875 catalog items and their credits. It loads compressed
stock meshes on demand.

## Editing and rendering

The table shows medians from eight runs after one warm-up on Windows 11
Pro (build 26300), a Ryzen 9 9950X3D and a GeForce RTX 5090 (driver
32.0.16.2147). Each run used a fresh temporary profile on a private
desktop and the same two-story plan with 30 stock objects.

| Task | Median time |
| --- | ---: |
| Launch through first plan paint | 569.58 ms |
| Reopen 12 times | 334.12 ms |
| Six edit and undo cycles | 329.16 ms |
| 48 plan zooms | 351.24 ms |
| First 3D view | 434.19 ms |
| 72 orbit commands | 1152.86 ms |
| Full timed sequence | 3323.34 ms |

Each cycle selects all objects, deletes, undoes, redoes and undoes again.
The harness waits for painting after commands. Timings include UI and
driver work and exclude idle waits, saves and PNG export. These are elapsed
times for this workflow. GPU frame rates were not measured. HomeCraft loaded
`nvoglv64.dll` and `opengl32.dll`. The separate offscreen regression tests
used GDI Generic. Plan and 3D canvases measured 776 x 664 and 776 x 632 pixels.

The harness calculates the total for each run before taking the median.
The eight totals in milliseconds were 2828.92, 3840.37, 2565.67, 2946.42,
3617.68, 3222.62, 3573.23 and 3424.07.

## Executable size and memory

| Metric | Size |
| --- | ---: |
| EXE bytes | 41,371,136 |
| Idle working set | 97.48 MiB |
| Peak working set through orbit | 252.97 MiB |
| Peak working set including exports | 297.86 MiB |
| Idle private commit | 68.75 MiB |
| Peak private commit through orbit | 286.38 MiB |
| Peak private commit including exports | 288.22 MiB |

The working set measures resident memory. Private commit includes memory
that can be paged out. The harness reads Windows process counters 500 ms
after the initial paint, after 3D navigation and after both exports. Peaks
are the process high-water marks at each stage. GPU video memory is excluded.

## Clean builds

Three clean Cargo builds took 20.48, 22.94 and 19.49 seconds, with a
median of 20.48 seconds. The builds used Rust 1.99.1 for the MSVC target,
the static runtime, the checked-in release profile and 32 available jobs.
Timings include resource packing and linking. They exclude configuration,
cleaning, tests and copying the finished file.

## Run the benchmark

From the repository root, use PowerShell 7, 64-bit Python and pywin32.

```powershell
.\build.ps1
python tools/benchmark.py .\HomeCraft.exe --runs 8
```

The harness checks that undo restores the original drawing and compares
SHA-256 hashes of the saved plan, 3200 x 2400 plan PNG and 2048 x 1668
3D PNG. All eight runs matched. The same build passed 184,986 house checks,
22,745 shell checks and two unit tests. These tests do not cover physical
VR or printer hardware.

The hashes below identify this input and these outputs on the test machine.
Graphics drivers, display settings and fonts can affect the images.

| File | SHA-256 |
| --- | --- |
| Input | `e82060666095cd0195f97704ee73d64f371f57c14c62ea13693535115af78dc6` |
| Saved plan | `78199ea5697083fb383839a6b4341298f7d4a8b9a9b860c7b864f4061a6de6ba` |
| 2D PNG | `bd71c76fe14b32eb8d7a9ffa4957573b482f15b0d200afb13e20af6caecc5e32` |
| 3D PNG | `6aed3448c5d47b88ab6f2a257f8d7702f0188ababd66cdd4693e9bcc2cd918ec` |
